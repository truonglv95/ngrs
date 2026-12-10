//! `ActivePerfRecorder`, `DelegatingPerfRecorder`, and `PerfResults`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/perf/src/recorder.ts` and `clock.ts`.

use std::sync::{Arc, Mutex, RwLock};

#[cfg(not(target_arch = "wasm32"))]
pub type ClockInstant = std::time::Instant;

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, Debug)]
pub struct ClockInstant;

#[cfg(target_arch = "wasm32")]
impl ClockInstant {
    pub fn now() -> Self {
        Self
    }

    pub fn elapsed(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }

    pub fn duration_since(&self, _earlier: Self) -> std::time::Duration {
        std::time::Duration::ZERO
    }

    pub fn saturating_duration_since(&self, _earlier: Self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

use indexmap::IndexMap;

use super::api::{PerfCheckpoint, PerfEvent, PerfPhase, PerfRecorder};

/// Performance metrics snapshot keyed by human-readable enum names.
///
/// Mirrors Angular's `PerfResults` (`events`, `phases` in microseconds, `memory` in bytes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PerfResults {
    pub events: IndexMap<&'static str, u64>,
    pub phases: IndexMap<&'static str, u64>,
    pub memory: IndexMap<&'static str, u64>,
}

/// Function sampling current process memory usage in bytes.
pub type MemorySampler = Arc<dyn Fn() -> u64 + Send + Sync>;

struct ActivePerfState {
    counters: [u64; PerfEvent::COUNT],
    phase_time_micros: [u64; PerfPhase::COUNT],
    bytes: [u64; PerfCheckpoint::COUNT],
    zero_time: ClockInstant,
    current_phase: PerfPhase,
    current_phase_entered: ClockInstant,
}

impl ActivePerfState {
    fn new(now: ClockInstant, initial_bytes: u64) -> Self {
        let mut bytes = [0u64; PerfCheckpoint::COUNT];
        bytes[PerfCheckpoint::Initial.as_usize()] = initial_bytes;
        Self {
            counters: [0; PerfEvent::COUNT],
            phase_time_micros: [0; PerfPhase::COUNT],
            bytes,
            zero_time: now,
            current_phase: PerfPhase::Unaccounted,
            current_phase_entered: now,
        }
    }
}

/// A [`PerfRecorder`] that actively tracks phase durations (in microseconds), event counts,
/// and memory checkpoints.
///
/// Mirrors Angular's `ActivePerfRecorder`.
pub struct ActivePerfRecorder {
    state: Mutex<ActivePerfState>,
    memory_sampler: MemorySampler,
}

impl ActivePerfRecorder {
    /// Creates an `ActivePerfRecorder` with its zero point set to `Instant::now()` and records
    /// `PerfCheckpoint::Initial`.
    pub fn zeroed_to_now() -> Self {
        Self::with_memory_sampler(Arc::new(sample_process_memory_bytes))
    }

    /// Creates an `ActivePerfRecorder` with a custom memory sampler (useful in deterministic tests).
    pub fn with_memory_sampler(memory_sampler: MemorySampler) -> Self {
        let now = ClockInstant::now();
        let initial_bytes = memory_sampler();
        Self {
            state: Mutex::new(ActivePerfState::new(now, initial_bytes)),
            memory_sampler,
        }
    }

    /// Returns the currently active [`PerfPhase`].
    pub fn current_phase(&self) -> PerfPhase {
        self.state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned")
            .current_phase
    }

    /// Returns the instant to which this recorder was zeroed.
    pub fn zero_time(&self) -> ClockInstant {
        self.state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned")
            .zero_time
    }

    /// Returns the accumulated microseconds recorded so far for `phase`.
    pub fn phase_micros(&self, phase: PerfPhase) -> u64 {
        self.state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned")
            .phase_time_micros[phase.as_usize()]
    }

    /// Returns the current count for `event`.
    pub fn counter(&self, event: PerfEvent) -> u64 {
        self.state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned")
            .counters[event.as_usize()]
    }

    /// Returns the recorded byte count at `checkpoint`.
    pub fn checkpoint_bytes(&self, checkpoint: PerfCheckpoint) -> u64 {
        self.state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned")
            .bytes[checkpoint.as_usize()]
    }

    /// Flushes the remaining elapsed time of the active phase, transitions to
    /// `PerfPhase::Unaccounted`, and returns non-zero metrics as [`PerfResults`].
    pub fn finalize(&self) -> PerfResults {
        self.phase(PerfPhase::Unaccounted);

        let guard = self
            .state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned");
        let mut results = PerfResults::default();

        for phase in PerfPhase::ALL {
            let micros = guard.phase_time_micros[phase.as_usize()];
            if micros > 0 {
                results.phases.insert(phase.name(), micros);
            }
        }

        for event in PerfEvent::ALL {
            let count = guard.counters[event.as_usize()];
            if count > 0 {
                results.events.insert(event.name(), count);
            }
        }

        for checkpoint in PerfCheckpoint::ALL {
            let mem = guard.bytes[checkpoint.as_usize()];
            if mem > 0 {
                results.memory.insert(checkpoint.name(), mem);
            }
        }

        results
    }
}

impl Default for ActivePerfRecorder {
    fn default() -> Self {
        Self::zeroed_to_now()
    }
}

impl PerfRecorder for ActivePerfRecorder {
    fn phase(&self, phase: PerfPhase) -> PerfPhase {
        let now = ClockInstant::now();
        let mut guard = self
            .state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned");
        let previous = guard.current_phase;
        let elapsed_micros = now
            .saturating_duration_since(guard.current_phase_entered)
            .as_micros() as u64;
        guard.phase_time_micros[previous.as_usize()] += elapsed_micros;
        guard.current_phase = phase;
        guard.current_phase_entered = now;
        previous
    }

    fn memory(&self, after: PerfCheckpoint) {
        let sample = (self.memory_sampler)();
        self.state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned")
            .bytes[after.as_usize()] = sample;
    }

    fn event_count_by(&self, event: PerfEvent, increment_by: u64) {
        self.state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned")
            .counters[event.as_usize()] += increment_by;
    }

    fn reset(&self) {
        let now = ClockInstant::now();
        let mut guard = self
            .state
            .lock()
            .expect("ActivePerfRecorder mutex poisoned");
        guard.counters = [0; PerfEvent::COUNT];
        guard.phase_time_micros = [0; PerfPhase::COUNT];
        guard.bytes = [0; PerfCheckpoint::COUNT];
        guard.zero_time = now;
        guard.current_phase = PerfPhase::Unaccounted;
        guard.current_phase_entered = now;
    }
}

/// A [`PerfRecorder`] that delegates to a swappable target [`PerfRecorder`].
///
/// Mirrors Angular's `DelegatingPerfRecorder`, used when long-lived compiler structures outlive a
/// single incremental compilation.
pub struct DelegatingPerfRecorder {
    target: RwLock<Arc<dyn PerfRecorder>>,
}

impl DelegatingPerfRecorder {
    pub fn new(target: Arc<dyn PerfRecorder>) -> Self {
        Self {
            target: RwLock::new(target),
        }
    }

    pub fn target(&self) -> Arc<dyn PerfRecorder> {
        Arc::clone(
            &self
                .target
                .read()
                .expect("DelegatingPerfRecorder lock poisoned"),
        )
    }

    pub fn set_target(&self, target: Arc<dyn PerfRecorder>) {
        *self
            .target
            .write()
            .expect("DelegatingPerfRecorder lock poisoned") = target;
    }
}

impl PerfRecorder for DelegatingPerfRecorder {
    fn is_active(&self) -> bool {
        self.target().is_active()
    }

    fn phase(&self, phase: PerfPhase) -> PerfPhase {
        self.target().phase(phase)
    }

    fn memory(&self, after: PerfCheckpoint) {
        self.target().memory(after);
    }

    fn event_count_by(&self, event: PerfEvent, increment_by: u64) {
        self.target().event_count_by(event, increment_by);
    }

    fn reset(&self) {
        self.target().reset();
    }
}

/// Best-effort cross-platform process memory sampler (RSS on Linux via `/proc/self/statm`, 0 fallback
/// without unsafe FFI).
fn sample_process_memory_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(statm) = std::fs::read_to_string("/proc/self/statm")
            && let Some(rss_pages) = statm.split_whitespace().nth(1)
            && let Ok(pages) = rss_pages.parse::<u64>()
        {
            return pages.saturating_mul(4096);
        }
    }
    0
}
