//! 1:1 Conformance test suite (Shard 1 of Angular `test/ngtsc/` feature specs):
//! - `attach_source_location_spec.ts` (5 tests)
//! - `boundary_spec.ts` (8 tests)
//! - `component_indexing_spec.ts` (5 tests)
//! - `imports_spec.ts` (3 tests)
//! - `monorepo_spec.ts` (2 tests)
//! - `service_spec.ts` (4 tests)

#[path = "conformance_ngtsc_features/test_env.rs"]
mod test_env;

#[path = "conformance_ngtsc_features/attach_source_location_spec.rs"]
mod attach_source_location_spec;

#[path = "conformance_ngtsc_features/boundary_spec.rs"]
mod boundary_spec;

#[path = "conformance_ngtsc_features/component_indexing_spec.rs"]
mod component_indexing_spec;

#[path = "conformance_ngtsc_features/imports_spec.rs"]
mod imports_spec;

#[path = "conformance_ngtsc_features/monorepo_spec.rs"]
mod monorepo_spec;

#[path = "conformance_ngtsc_features/service_spec.rs"]
mod service_spec;
