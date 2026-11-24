//! 1:1 Conformance test suite for Angular `ngtsc` foundation modules:
//! - `reflection/test/ts_host_spec.ts`
//! - `partial_evaluator/test/evaluator_spec.ts`
//! - `partial_evaluator/test/diagnostics_spec.ts`
//! - `imports/test/default_spec.ts`
//! - `imports/test/emitter_spec.ts`
//! - `metadata/test/dts_spec.ts`
//! - `scope/test/dependency_spec.ts`
//! - `scope/test/local_spec.ts`
//! - `incremental/test/incremental_spec.ts`

#[path = "conformance_ngtsc_foundation/util.rs"]
mod util;

#[path = "conformance_ngtsc_foundation/ts_host_spec.rs"]
mod ts_host_spec;

#[path = "conformance_ngtsc_foundation/evaluator_spec.rs"]
mod evaluator_spec;

#[path = "conformance_ngtsc_foundation/diagnostics_spec.rs"]
mod diagnostics_spec;

#[path = "conformance_ngtsc_foundation/default_spec.rs"]
mod default_spec;

#[path = "conformance_ngtsc_foundation/emitter_spec.rs"]
mod emitter_spec;

#[path = "conformance_ngtsc_foundation/dts_spec.rs"]
mod dts_spec;

#[path = "conformance_ngtsc_foundation/dependency_spec.rs"]
mod dependency_spec;

#[path = "conformance_ngtsc_foundation/local_spec.rs"]
mod local_spec;

#[path = "conformance_ngtsc_foundation/incremental_spec.rs"]
mod incremental_spec;
