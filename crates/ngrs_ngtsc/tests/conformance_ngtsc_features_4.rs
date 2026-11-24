//! 1:1 Conformance test suite (Shard 4 of Angular `test/ngtsc/` feature specs):
//! - `authoring_models_spec.ts` (27 active tests)
//! - `scope_spec.ts` (18 tests)

#[path = "conformance_ngtsc_features/test_env.rs"]
mod test_env;

#[path = "conformance_ngtsc_features/authoring_models_spec.rs"]
mod authoring_models_spec;

#[path = "conformance_ngtsc_features/scope_spec.rs"]
mod scope_spec;
