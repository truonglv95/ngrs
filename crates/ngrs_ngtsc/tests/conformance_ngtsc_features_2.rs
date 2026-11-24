//! 1:1 Conformance test suite (Shard 2 of Angular `test/ngtsc/` feature specs):
//! - `authoring_diagnostics_spec.ts` (20 tests)
//! - `authoring_outputs_spec.ts` (14 tests)

#[path = "conformance_ngtsc_features/test_env.rs"]
mod test_env;

#[path = "conformance_ngtsc_features/authoring_diagnostics_spec.rs"]
mod authoring_diagnostics_spec;

#[path = "conformance_ngtsc_features/authoring_outputs_spec.rs"]
mod authoring_outputs_spec;
