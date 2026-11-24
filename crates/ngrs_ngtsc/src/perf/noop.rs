//! Zero-overhead no-op [`PerfRecorder`] implementation.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/perf/src/noop.ts`.

use std::sync::{Arc, LazyLock};

use super::api::{PerfCheckpoint, PerfEvent, PerfPhase, PerfRecorder};

/// A [`PerfRecorder`] that discards all events, phase transitions, and memory checkpoints.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopPerfRecorder;

impl PerfRecorder for NoopPerfRecorder {
    #[inline]
    fn is_active(&self) -> bool {
        false
    }

    #[inline]
    fn phase(&self, _phase: PerfPhase) -> PerfPhase {
        PerfPhase::Unaccounted
    }

    #[inline]
    fn memory(&self, _after: PerfCheckpoint) {}

    #[inline]
    fn event_count_by(&self, _event: PerfEvent, _increment_by: u64) {}

    #[inline]
    fn reset(&self) {}
}

/// Shared static no-op [`PerfRecorder`] instance (`NOOP_PERF_RECORDER` in Angular).
pub static NOOP_PERF_RECORDER: NoopPerfRecorder = NoopPerfRecorder;

static NOOP_PERF_RECORDER_ARC: LazyLock<Arc<dyn PerfRecorder>> =
    LazyLock::new(|| Arc::new(NoopPerfRecorder));

/// Returns a shared `Arc<dyn PerfRecorder>` backed by [`NoopPerfRecorder`].
pub fn noop_perf_recorder() -> Arc<dyn PerfRecorder> {
    Arc::clone(&NOOP_PERF_RECORDER_ARC)
}
