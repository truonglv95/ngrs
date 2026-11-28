//! Trait state machine (`TraitState` and `TraitRecord`) tracking compilation progress per
//! matched `DecoratorHandler` on a class.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/transform/src/trait.ts`.

use crate::diagnostics::NgDiagnostic;
use crate::incremental::semantic_graph::SemanticSymbolRef;

use super::api::{DetectResult, HandlerPrecedence, TraitData};

/// Lifecycle state of a [`TraitRecord`] across `TraitCompiler` phases.
///
/// Mirrors `TraitState` in `@angular/compiler-cli/src/ngtsc/transform/src/trait.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TraitState {
    /// Freshly detected trait that has not yet been analyzed.
    Pending,
    /// Successfully analyzed trait awaiting whole-program resolution.
    Analyzed,
    /// Successfully analyzed and resolved trait ready for Ivy compilation.
    Resolved,
    /// Skipped trait excluded from further compilation.
    Skipped,
}

impl TraitState {
    /// Returns the human-readable state name matching TypeScript's `TraitState[state]`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Analyzed => "Analyzed",
            Self::Resolved => "Resolved",
            Self::Skipped => "Skipped",
        }
    }
}

/// An Ivy aspect matched by a [`super::api::DecoratorHandler`] on a class, transitioning safely
/// from [`TraitState::Pending`] -> [`TraitState::Analyzed`] -> [`TraitState::Resolved`] (or
/// [`TraitState::Skipped`]).
///
/// Mirrors `TraitImpl` / `Trait<D, A, S, R>` in
/// `@angular/compiler-cli/src/ngtsc/transform/src/trait.ts`.
#[derive(Debug, Clone)]
pub struct TraitRecord {
    /// Current lifecycle state of this trait.
    pub state: TraitState,
    /// Name of the [`super::api::DecoratorHandler`] that matched this trait.
    pub handler_name: String,
    /// Precedence of the matching [`super::api::DecoratorHandler`].
    pub precedence: HandlerPrecedence,
    /// Cached detection output from `handler.detect(...)`.
    pub detected: DetectResult<TraitData>,
    /// Analysis payload produced by `handler.analyze(...)`, or `None` if analysis failed or was skipped.
    pub analysis: Option<TraitData>,
    /// Whether the analyzed declaration is standalone.
    pub is_standalone: bool,
    /// Optional semantic symbol registered for incremental builds.
    pub symbol: Option<SemanticSymbolRef>,
    /// Resolution payload produced by `handler.resolve(...)`, if any.
    pub resolution: Option<TraitData>,
    /// Optional prior semantic symbol preserved during `TraitCompiler::adopt` for incremental resolution reuse.
    pub prior_symbol: Option<SemanticSymbolRef>,
    /// Optional prior resolution payload preserved during `TraitCompiler::adopt` for incremental resolution reuse.
    pub prior_resolution: Option<TraitData>,
    /// Diagnostics produced during the `analyze` phase, if any.
    pub analysis_diagnostics: Option<Vec<NgDiagnostic>>,
    /// Diagnostics produced during the `resolve` phase, if any.
    pub resolve_diagnostics: Option<Vec<NgDiagnostic>>,
    /// Diagnostics produced during template type-checking, if any.
    pub type_check_diagnostics: Option<Vec<NgDiagnostic>>,
}

impl TraitRecord {
    /// Creates a new [`TraitRecord`] in [`TraitState::Pending`].
    pub fn pending(
        handler_name: impl Into<String>,
        precedence: HandlerPrecedence,
        detected: DetectResult<TraitData>,
    ) -> Self {
        Self {
            state: TraitState::Pending,
            handler_name: handler_name.into(),
            precedence,
            detected,
            analysis: None,
            is_standalone: false,
            symbol: None,
            resolution: None,
            prior_symbol: None,
            prior_resolution: None,
            analysis_diagnostics: None,
            resolve_diagnostics: None,
            type_check_diagnostics: None,
        }
    }

    /// Updates the owning thread token on all [`TraitData`] fields in this record.
    ///
    /// # Safety
    /// Caller must hold exclusive ownership of the enclosing compiler state.
    pub(crate) unsafe fn adopt_current_thread(&self) {
        unsafe {
            self.detected.metadata.adopt_current_thread();
            if let Some(ref a) = self.analysis {
                a.adopt_current_thread();
            }
            if let Some(ref r) = self.resolution {
                r.adopt_current_thread();
            }
            if let Some(ref pr) = self.prior_resolution {
                pr.adopt_current_thread();
            }
        }
    }

    /// Transitions a [`TraitState::Pending`] trait to [`TraitState::Analyzed`].
    pub fn to_analyzed(
        &mut self,
        analysis: Option<TraitData>,
        diagnostics: Option<Vec<NgDiagnostic>>,
        symbol: Option<SemanticSymbolRef>,
    ) {
        self.assert_transition_legal(TraitState::Pending, TraitState::Analyzed);
        self.analysis = analysis;
        self.analysis_diagnostics = diagnostics;
        self.symbol = symbol;
        self.state = TraitState::Analyzed;
    }

    /// Transitions an [`TraitState::Analyzed`] trait (with non-`None` `analysis`) to
    /// [`TraitState::Resolved`].
    pub fn to_resolved(
        &mut self,
        resolution: Option<TraitData>,
        diagnostics: Option<Vec<NgDiagnostic>>,
    ) {
        self.assert_transition_legal(TraitState::Analyzed, TraitState::Resolved);
        assert!(
            self.analysis.is_some(),
            "Cannot transition an Analyzed trait with a null analysis to Resolved"
        );
        self.resolution = resolution;
        self.prior_symbol = None;
        self.prior_resolution = None;
        self.resolve_diagnostics = diagnostics;
        self.type_check_diagnostics = None;
        self.state = TraitState::Resolved;
    }

    /// Transitions a [`TraitState::Pending`] trait to [`TraitState::Skipped`].
    pub fn to_skipped(&mut self) {
        self.assert_transition_legal(TraitState::Pending, TraitState::Skipped);
        self.state = TraitState::Skipped;
    }

    /// Downcasts `detected.metadata` to `&M`.
    #[inline]
    pub fn metadata_as<M: 'static>(&self) -> Option<&M> {
        self.detected.metadata.downcast_ref::<M>()
    }

    /// Downcasts `analysis` to `&A`.
    #[inline]
    pub fn analysis_as<A: 'static>(&self) -> Option<&A> {
        self.analysis.as_ref()?.downcast_ref::<A>()
    }

    /// Downcasts `resolution` to `&R`.
    #[inline]
    pub fn resolution_as<R: 'static>(&self) -> Option<&R> {
        self.resolution.as_ref()?.downcast_ref::<R>()
    }

    fn assert_transition_legal(&self, allowed_state: TraitState, transition_to: TraitState) {
        assert!(
            self.state == allowed_state,
            "Assertion failure: cannot transition from {} to {}.",
            self.state.as_str(),
            transition_to.as_str()
        );
    }
}
