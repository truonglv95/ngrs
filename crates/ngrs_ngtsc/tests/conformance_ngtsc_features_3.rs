//! 1:1 Conformance test suite (Shard 3 of Angular `test/ngtsc/` feature specs):
//! - `authoring_inputs_spec.ts` (22 tests)
//! - `authoring_queries_spec.ts` (23 tests)

#[path = "conformance_ngtsc_features/test_env.rs"]
mod test_env;

#[path = "conformance_ngtsc_features/authoring_inputs_spec.rs"]
mod authoring_inputs_spec;

#[path = "conformance_ngtsc_features/authoring_queries_spec.rs"]
mod authoring_queries_spec;
