//! Port of `@angular/compiler-cli/src/ngtsc/perf/`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/perf/`

pub mod api;
pub mod noop;
pub mod recorder;

pub use api::{PerfCheckpoint, PerfEvent, PerfPhase, PerfRecorder};
pub use noop::{NOOP_PERF_RECORDER, NoopPerfRecorder, noop_perf_recorder};
pub use recorder::{ActivePerfRecorder, DelegatingPerfRecorder, MemorySampler, PerfResults};

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use super::*;

    #[test]
    fn active_perf_recorder_tracks_events_phases_and_memory() {
        let mem = Arc::new(AtomicU64::new(1024));
        let mem_clone = Arc::clone(&mem);
        let recorder = ActivePerfRecorder::with_memory_sampler(Arc::new(move || {
            mem_clone.load(Ordering::Relaxed)
        }));

        assert_eq!(recorder.checkpoint_bytes(PerfCheckpoint::Initial), 1024);
        assert_eq!(recorder.current_phase(), PerfPhase::Unaccounted);

        let result = recorder.in_phase(PerfPhase::Analysis, || {
            recorder.event_count(PerfEvent::AnalyzeComponent);
            recorder.event_count_by(PerfEvent::InputTsFile, 3);
            std::thread::sleep(Duration::from_millis(2));

            // Nested phase inside in_phase should not deadlock and should restore Analysis
            recorder.in_phase(PerfPhase::Resolve, || {
                recorder.event_count(PerfEvent::TraitAnalyze);
                std::thread::sleep(Duration::from_millis(1));
            });
            assert_eq!(recorder.current_phase(), PerfPhase::Analysis);
            42
        });
        assert_eq!(result, 42);
        assert_eq!(recorder.current_phase(), PerfPhase::Unaccounted);

        mem.store(4096, Ordering::Relaxed);
        recorder.memory(PerfCheckpoint::Analysis);

        let finalized = recorder.finalize();
        assert_eq!(finalized.events.get("AnalyzeComponent"), Some(&1));
        assert_eq!(finalized.events.get("InputTsFile"), Some(&3));
        assert_eq!(finalized.events.get("TraitAnalyze"), Some(&1));
        assert!(finalized.phases.get("Analysis").copied().unwrap_or(0) > 0);
        assert!(finalized.phases.get("Resolve").copied().unwrap_or(0) > 0);
        assert_eq!(finalized.memory.get("Initial"), Some(&1024));
        assert_eq!(finalized.memory.get("Analysis"), Some(&4096));

        recorder.reset();
        assert_eq!(recorder.counter(PerfEvent::AnalyzeComponent), 0);
        assert_eq!(recorder.phase_micros(PerfPhase::Analysis), 0);
        assert_eq!(recorder.checkpoint_bytes(PerfCheckpoint::Initial), 0);
    }

    #[test]
    fn in_phase_restores_previous_phase_on_panic() {
        let recorder = ActivePerfRecorder::zeroed_to_now();
        recorder.phase(PerfPhase::Setup);

        let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            recorder.in_phase(PerfPhase::Compile, || {
                panic!("simulated compile failure");
            });
        }));
        assert!(unwind.is_err());
        assert_eq!(recorder.current_phase(), PerfPhase::Setup);
    }

    #[test]
    fn noop_and_delegating_perf_recorders() {
        assert!(!NOOP_PERF_RECORDER.is_active());
        assert_eq!(
            NOOP_PERF_RECORDER.phase(PerfPhase::Analysis),
            PerfPhase::Unaccounted
        );
        assert_eq!(
            NOOP_PERF_RECORDER.in_phase(PerfPhase::Compile, || "ok"),
            "ok"
        );
        NOOP_PERF_RECORDER.event_count(PerfEvent::EmitSourceFile);
        NOOP_PERF_RECORDER.memory(PerfCheckpoint::Emit);
        NOOP_PERF_RECORDER.reset();

        let delegating = DelegatingPerfRecorder::new(noop_perf_recorder());
        delegating.event_count(PerfEvent::AnalyzePipe);
        assert!(!delegating.is_active());

        let active = Arc::new(ActivePerfRecorder::zeroed_to_now());
        delegating.set_target(Arc::clone(&active) as Arc<dyn PerfRecorder>);
        assert!(delegating.is_active());
        delegating.in_phase(PerfPhase::CycleDetection, || {
            delegating.event_count_by(PerfEvent::AnalyzePipe, 2);
        });
        assert_eq!(active.counter(PerfEvent::AnalyzePipe), 2);
    }
}
