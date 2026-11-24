//! Performance tracking phases, events, memory checkpoints, and `PerfRecorder` trait.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/perf/src/api.ts`.

use std::sync::Arc;

/// A phase of compilation for which elapsed time is tracked in a distinct bucket.
///
/// Mirrors Angular's `PerfPhase`.
#[repr(usize)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PerfPhase {
    #[default]
    Unaccounted = 0,
    Setup,
    TypeScriptProgramCreate,
    Reconciliation,
    ResourceUpdate,
    TypeScriptDiagnostics,
    Analysis,
    Resolve,
    CycleDetection,
    TcbGeneration,
    TcbUpdateProgram,
    TypeScriptEmit,
    Compile,
    TtcAutocompletion,
    TtcDiagnostics,
    TtcSuggestionDiagnostics,
    TtcSymbol,
    LsReferencesAndRenames,
    LsQuickInfo,
    LsDefinition,
    LsCompletions,
    LsTcb,
    LsDiagnostics,
    LsSuggestionDiagnostics,
    LsComponentLocations,
    LsSignatureHelp,
    OutliningSpans,
    LsCodeFixes,
    LsCodeFixesAll,
    LSComputeApplicableRefactorings,
    LSApplyRefactoring,
    LSSemanticClassification,
    LsSmartSelection,
}

impl PerfPhase {
    /// Total number of `PerfPhase` buckets (`PerfPhase.LAST` in Angular).
    pub const COUNT: usize = 33;

    pub const ALL: [Self; Self::COUNT] = [
        Self::Unaccounted,
        Self::Setup,
        Self::TypeScriptProgramCreate,
        Self::Reconciliation,
        Self::ResourceUpdate,
        Self::TypeScriptDiagnostics,
        Self::Analysis,
        Self::Resolve,
        Self::CycleDetection,
        Self::TcbGeneration,
        Self::TcbUpdateProgram,
        Self::TypeScriptEmit,
        Self::Compile,
        Self::TtcAutocompletion,
        Self::TtcDiagnostics,
        Self::TtcSuggestionDiagnostics,
        Self::TtcSymbol,
        Self::LsReferencesAndRenames,
        Self::LsQuickInfo,
        Self::LsDefinition,
        Self::LsCompletions,
        Self::LsTcb,
        Self::LsDiagnostics,
        Self::LsSuggestionDiagnostics,
        Self::LsComponentLocations,
        Self::LsSignatureHelp,
        Self::OutliningSpans,
        Self::LsCodeFixes,
        Self::LsCodeFixesAll,
        Self::LSComputeApplicableRefactorings,
        Self::LSApplyRefactoring,
        Self::LSSemanticClassification,
        Self::LsSmartSelection,
    ];

    #[inline]
    pub const fn as_usize(self) -> usize {
        self as usize
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Unaccounted => "Unaccounted",
            Self::Setup => "Setup",
            Self::TypeScriptProgramCreate => "TypeScriptProgramCreate",
            Self::Reconciliation => "Reconciliation",
            Self::ResourceUpdate => "ResourceUpdate",
            Self::TypeScriptDiagnostics => "TypeScriptDiagnostics",
            Self::Analysis => "Analysis",
            Self::Resolve => "Resolve",
            Self::CycleDetection => "CycleDetection",
            Self::TcbGeneration => "TcbGeneration",
            Self::TcbUpdateProgram => "TcbUpdateProgram",
            Self::TypeScriptEmit => "TypeScriptEmit",
            Self::Compile => "Compile",
            Self::TtcAutocompletion => "TtcAutocompletion",
            Self::TtcDiagnostics => "TtcDiagnostics",
            Self::TtcSuggestionDiagnostics => "TtcSuggestionDiagnostics",
            Self::TtcSymbol => "TtcSymbol",
            Self::LsReferencesAndRenames => "LsReferencesAndRenames",
            Self::LsQuickInfo => "LsQuickInfo",
            Self::LsDefinition => "LsDefinition",
            Self::LsCompletions => "LsCompletions",
            Self::LsTcb => "LsTcb",
            Self::LsDiagnostics => "LsDiagnostics",
            Self::LsSuggestionDiagnostics => "LsSuggestionDiagnostics",
            Self::LsComponentLocations => "LsComponentLocations",
            Self::LsSignatureHelp => "LsSignatureHelp",
            Self::OutliningSpans => "OutliningSpans",
            Self::LsCodeFixes => "LsCodeFixes",
            Self::LsCodeFixesAll => "LsCodeFixesAll",
            Self::LSComputeApplicableRefactorings => "LSComputeApplicableRefactorings",
            Self::LSApplyRefactoring => "LSApplyRefactoring",
            Self::LSSemanticClassification => "LSSemanticClassification",
            Self::LsSmartSelection => "LsSmartSelection",
        }
    }
}

/// An occurrence during compilation tracked with a counter.
///
/// Mirrors Angular's `PerfEvent`.
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PerfEvent {
    InputDtsFile = 0,
    InputTsFile,
    AnalyzeComponent,
    AnalyzeDirective,
    AnalyzeInjectable,
    AnalyzeNgModule,
    AnalyzePipe,
    AnalyzeService,
    TraitAnalyze,
    TraitReuseAnalysis,
    SourceFilePhysicalChange,
    SourceFileLogicalChange,
    SourceFileReuseAnalysis,
    GenerateTcb,
    SkipGenerateTcbNoInline,
    ReuseTypeCheckFile,
    UpdateTypeCheckProgram,
    EmitSkipSourceFile,
    EmitSourceFile,
}

impl PerfEvent {
    /// Total number of `PerfEvent` counters (`PerfEvent.LAST` in Angular).
    pub const COUNT: usize = 19;

    pub const ALL: [Self; Self::COUNT] = [
        Self::InputDtsFile,
        Self::InputTsFile,
        Self::AnalyzeComponent,
        Self::AnalyzeDirective,
        Self::AnalyzeInjectable,
        Self::AnalyzeNgModule,
        Self::AnalyzePipe,
        Self::AnalyzeService,
        Self::TraitAnalyze,
        Self::TraitReuseAnalysis,
        Self::SourceFilePhysicalChange,
        Self::SourceFileLogicalChange,
        Self::SourceFileReuseAnalysis,
        Self::GenerateTcb,
        Self::SkipGenerateTcbNoInline,
        Self::ReuseTypeCheckFile,
        Self::UpdateTypeCheckProgram,
        Self::EmitSkipSourceFile,
        Self::EmitSourceFile,
    ];

    #[inline]
    pub const fn as_usize(self) -> usize {
        self as usize
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::InputDtsFile => "InputDtsFile",
            Self::InputTsFile => "InputTsFile",
            Self::AnalyzeComponent => "AnalyzeComponent",
            Self::AnalyzeDirective => "AnalyzeDirective",
            Self::AnalyzeInjectable => "AnalyzeInjectable",
            Self::AnalyzeNgModule => "AnalyzeNgModule",
            Self::AnalyzePipe => "AnalyzePipe",
            Self::AnalyzeService => "AnalyzeService",
            Self::TraitAnalyze => "TraitAnalyze",
            Self::TraitReuseAnalysis => "TraitReuseAnalysis",
            Self::SourceFilePhysicalChange => "SourceFilePhysicalChange",
            Self::SourceFileLogicalChange => "SourceFileLogicalChange",
            Self::SourceFileReuseAnalysis => "SourceFileReuseAnalysis",
            Self::GenerateTcb => "GenerateTcb",
            Self::SkipGenerateTcbNoInline => "SkipGenerateTcbNoInline",
            Self::ReuseTypeCheckFile => "ReuseTypeCheckFile",
            Self::UpdateTypeCheckProgram => "UpdateTypeCheckProgram",
            Self::EmitSkipSourceFile => "EmitSkipSourceFile",
            Self::EmitSourceFile => "EmitSourceFile",
        }
    }
}

/// A compilation checkpoint at which memory usage is recorded.
///
/// Mirrors Angular's `PerfCheckpoint`.
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PerfCheckpoint {
    Initial = 0,
    TypeScriptProgramCreate,
    PreAnalysis,
    Analysis,
    Resolve,
    TtcGeneration,
    TtcUpdateProgram,
    PreEmit,
    Emit,
}

impl PerfCheckpoint {
    /// Total number of `PerfCheckpoint`s (`PerfCheckpoint.LAST` in Angular).
    pub const COUNT: usize = 9;

    pub const ALL: [Self; Self::COUNT] = [
        Self::Initial,
        Self::TypeScriptProgramCreate,
        Self::PreAnalysis,
        Self::Analysis,
        Self::Resolve,
        Self::TtcGeneration,
        Self::TtcUpdateProgram,
        Self::PreEmit,
        Self::Emit,
    ];

    #[inline]
    pub const fn as_usize(self) -> usize {
        self as usize
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Initial => "Initial",
            Self::TypeScriptProgramCreate => "TypeScriptProgramCreate",
            Self::PreAnalysis => "PreAnalysis",
            Self::Analysis => "Analysis",
            Self::Resolve => "Resolve",
            Self::TtcGeneration => "TtcGeneration",
            Self::TtcUpdateProgram => "TtcUpdateProgram",
            Self::PreEmit => "PreEmit",
            Self::Emit => "Emit",
        }
    }
}

/// Records timing, memory checkpoints, and event counters across compiler phases.
///
/// Mirrors Angular's `PerfRecorder` interface while remaining dyn-compatible (`dyn PerfRecorder`).
pub trait PerfRecorder: Send + Sync {
    /// Returns false for no-op recorders so `in_phase` can bypass guard overhead completely.
    fn is_active(&self) -> bool {
        true
    }

    /// Enters `phase`, accounting elapsed time since the previous transition to the prior phase,
    /// and returns the previous [`PerfPhase`].
    fn phase(&self, phase: PerfPhase) -> PerfPhase;

    /// Runs `f` within `phase`, automatically restoring the previous phase on return or unwind.
    fn in_phase<T, F: FnOnce() -> T>(&self, phase: PerfPhase, f: F) -> T
    where
        Self: Sized,
    {
        struct PhaseGuard<'a, R: PerfRecorder> {
            recorder: &'a R,
            previous: PerfPhase,
        }
        impl<R: PerfRecorder> Drop for PhaseGuard<'_, R> {
            fn drop(&mut self) {
                self.recorder.phase(self.previous);
            }
        }

        if !self.is_active() {
            return f();
        }
        let previous = self.phase(phase);
        let _guard = PhaseGuard {
            recorder: self,
            previous,
        };
        f()
    }

    /// Records memory usage at `after`.
    fn memory(&self, after: PerfCheckpoint);

    /// Increments `event` by 1.
    fn event_count(&self, event: PerfEvent) {
        self.event_count_by(event, 1);
    }

    /// Increments `event` by `increment_by`.
    fn event_count_by(&self, event: PerfEvent, increment_by: u64);

    /// Clears all tracked metrics and resets the zero point to the current instant.
    fn reset(&self);
}

impl<R: PerfRecorder + ?Sized> PerfRecorder for &R {
    fn is_active(&self) -> bool {
        (**self).is_active()
    }

    fn phase(&self, phase: PerfPhase) -> PerfPhase {
        (**self).phase(phase)
    }

    fn memory(&self, after: PerfCheckpoint) {
        (**self).memory(after);
    }

    fn event_count_by(&self, event: PerfEvent, increment_by: u64) {
        (**self).event_count_by(event, increment_by);
    }

    fn reset(&self) {
        (**self).reset();
    }
}

impl<R: PerfRecorder + ?Sized> PerfRecorder for Box<R> {
    fn is_active(&self) -> bool {
        (**self).is_active()
    }

    fn phase(&self, phase: PerfPhase) -> PerfPhase {
        (**self).phase(phase)
    }

    fn memory(&self, after: PerfCheckpoint) {
        (**self).memory(after);
    }

    fn event_count_by(&self, event: PerfEvent, increment_by: u64) {
        (**self).event_count_by(event, increment_by);
    }

    fn reset(&self) {
        (**self).reset();
    }
}

impl<R: PerfRecorder + ?Sized> PerfRecorder for Arc<R> {
    fn is_active(&self) -> bool {
        (**self).is_active()
    }

    fn phase(&self, phase: PerfPhase) -> PerfPhase {
        (**self).phase(phase)
    }

    fn memory(&self, after: PerfCheckpoint) {
        (**self).memory(after);
    }

    fn event_count_by(&self, event: PerfEvent, increment_by: u64) {
        (**self).event_count_by(event, increment_by);
    }

    fn reset(&self) {
        (**self).reset();
    }
}
