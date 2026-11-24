//! Build strategies associating a `tsrs_compiler::Program` with [`IncrementalState`].
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/src/strategy.ts`.

use std::any::Any;
use std::marker::PhantomData;
use std::sync::{LazyLock, RwLock};

use rustc_hash::FxHashMap;
use tsrs_compiler::Program;

use super::state::IncrementalState;

/// Strategy managing the association between a `tsrs_compiler::Program` and the
/// [`IncrementalState`] representing the reusable Angular part of its compilation.
///
/// Mirrors `IncrementalBuildStrategy` in
/// `@angular/compiler-cli/src/ngtsc/incremental/src/strategy.ts`.
pub trait IncrementalBuildStrategy<AnalysisT = (), FileTypeCheckDataT = ()>: Send + Sync {
    /// Determines the Angular [`IncrementalState`] for `program`, if available.
    fn get_incremental_state(
        &self,
        program: &Program,
    ) -> Option<IncrementalState<AnalysisT, FileTypeCheckDataT>>;

    /// Associates `state` with `program` so future incremental builds can reuse it.
    fn set_incremental_state(
        &self,
        state: IncrementalState<AnalysisT, FileTypeCheckDataT>,
        program: &Program,
    );

    /// Converts this strategy into an instance suitable for the next incremental compilation.
    fn to_next_build_strategy(
        &self,
    ) -> Box<dyn IncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>>;
}

/// No-op implementation of [`IncrementalBuildStrategy`] that neither stores nor returns state.
///
/// Mirrors `NoopIncrementalBuildStrategy` in
/// `@angular/compiler-cli/src/ngtsc/incremental/src/strategy.ts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoopIncrementalBuildStrategy;

impl NoopIncrementalBuildStrategy {
    pub const fn new() -> Self {
        Self
    }
}

impl<AnalysisT: Send + Sync + 'static, FileTypeCheckDataT: Send + Sync + 'static>
    IncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT> for NoopIncrementalBuildStrategy
{
    fn get_incremental_state(
        &self,
        _program: &Program,
    ) -> Option<IncrementalState<AnalysisT, FileTypeCheckDataT>> {
        None
    }

    fn set_incremental_state(
        &self,
        _state: IncrementalState<AnalysisT, FileTypeCheckDataT>,
        _program: &Program,
    ) {
    }

    fn to_next_build_strategy(
        &self,
    ) -> Box<dyn IncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>> {
        Box::new(*self)
    }
}

#[derive(Debug, Clone)]
struct TrackedInner<AnalysisT, FileTypeCheckDataT> {
    state: Option<IncrementalState<AnalysisT, FileTypeCheckDataT>>,
    is_set: bool,
}

impl<AnalysisT, FileTypeCheckDataT> Default for TrackedInner<AnalysisT, FileTypeCheckDataT> {
    fn default() -> Self {
        Self {
            state: None,
            is_set: false,
        }
    }
}

/// Tracks an [`IncrementalState`] directly inside the strategy instance itself.
///
/// Mirrors `TrackedIncrementalBuildStrategy` in
/// `@angular/compiler-cli/src/ngtsc/incremental/src/strategy.ts`.
#[derive(Debug)]
pub struct TrackedIncrementalBuildStrategy<AnalysisT = (), FileTypeCheckDataT = ()> {
    inner: RwLock<TrackedInner<AnalysisT, FileTypeCheckDataT>>,
}

impl<AnalysisT, FileTypeCheckDataT> Default
    for TrackedIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<AnalysisT, FileTypeCheckDataT> TrackedIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT> {
    /// Creates an empty [`TrackedIncrementalBuildStrategy`].
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(TrackedInner::default()),
        }
    }
}

impl<AnalysisT: Clone, FileTypeCheckDataT: Clone>
    TrackedIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
{
    /// Reads the tracked state without requiring a `Program` reference.
    pub fn state(&self) -> Option<IncrementalState<AnalysisT, FileTypeCheckDataT>> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .state
            .clone()
    }

    /// Explicitly sets the tracked state without requiring a `Program` reference.
    pub fn set_state(&self, state: IncrementalState<AnalysisT, FileTypeCheckDataT>) {
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.state = Some(state);
        guard.is_set = true;
    }

    /// Produces the next [`TrackedIncrementalBuildStrategy`], carrying over state only if
    /// `set_incremental_state` / `set_state` was explicitly called on this instance.
    #[must_use]
    pub fn next_tracked_strategy(&self) -> Self {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let carried = if guard.is_set {
            guard.state.clone()
        } else {
            None
        };
        Self {
            inner: RwLock::new(TrackedInner {
                state: carried,
                is_set: false,
            }),
        }
    }
}

impl<
    AnalysisT: Clone + Send + Sync + 'static,
    FileTypeCheckDataT: Clone + Send + Sync + 'static,
> IncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
    for TrackedIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
{
    fn get_incremental_state(
        &self,
        _program: &Program,
    ) -> Option<IncrementalState<AnalysisT, FileTypeCheckDataT>> {
        self.state()
    }

    fn set_incremental_state(
        &self,
        state: IncrementalState<AnalysisT, FileTypeCheckDataT>,
        _program: &Program,
    ) {
        self.set_state(state);
    }

    fn to_next_build_strategy(
        &self,
    ) -> Box<dyn IncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>> {
        Box::new(self.next_tracked_strategy())
    }
}

static PATCHED_PROGRAM_STATES: LazyLock<RwLock<FxHashMap<usize, Box<dyn Any + Send + Sync>>>> =
    LazyLock::new(|| RwLock::new(FxHashMap::default()));

/// Associates [`IncrementalState`] with a `tsrs_compiler::Program` by pointer identity, mirroring
/// `PatchedProgramIncrementalBuildStrategy` (`SYM_INCREMENTAL_STATE`) in Angular.
#[derive(Debug)]
pub struct PatchedProgramIncrementalBuildStrategy<AnalysisT = (), FileTypeCheckDataT = ()> {
    _marker: PhantomData<fn() -> (AnalysisT, FileTypeCheckDataT)>,
}

impl<AnalysisT, FileTypeCheckDataT> Default
    for PatchedProgramIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<AnalysisT, FileTypeCheckDataT> Clone
    for PatchedProgramIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
{
    fn clone(&self) -> Self {
        *self
    }
}

impl<AnalysisT, FileTypeCheckDataT> Copy
    for PatchedProgramIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
{
}

impl<AnalysisT, FileTypeCheckDataT>
    PatchedProgramIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
{
    pub const fn new() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}

impl<
    AnalysisT: Clone + Send + Sync + 'static,
    FileTypeCheckDataT: Clone + Send + Sync + 'static,
> IncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
    for PatchedProgramIncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>
{
    fn get_incremental_state(
        &self,
        program: &Program,
    ) -> Option<IncrementalState<AnalysisT, FileTypeCheckDataT>> {
        let key = std::ptr::from_ref(program) as usize;
        let map = PATCHED_PROGRAM_STATES
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.get(&key)?
            .downcast_ref::<IncrementalState<AnalysisT, FileTypeCheckDataT>>()
            .cloned()
    }

    fn set_incremental_state(
        &self,
        state: IncrementalState<AnalysisT, FileTypeCheckDataT>,
        program: &Program,
    ) {
        let key = std::ptr::from_ref(program) as usize;
        let mut map = PATCHED_PROGRAM_STATES
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.insert(key, Box::new(state));
    }

    fn to_next_build_strategy(
        &self,
    ) -> Box<dyn IncrementalBuildStrategy<AnalysisT, FileTypeCheckDataT>> {
        Box::new(*self)
    }
}
