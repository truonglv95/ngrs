//! 1:1 Conformance test suite for Angular `test/ngtsc/` feature specs.
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_features/test_env.rs"]
mod test_env;

#[path = "conformance_ngtsc_features/attach_source_location_spec.rs"]
mod attach_source_location_spec;

#[path = "conformance_ngtsc_features/authoring_diagnostics_spec.rs"]
mod authoring_diagnostics_spec;

#[path = "conformance_ngtsc_features/authoring_inputs_spec.rs"]
mod authoring_inputs_spec;

#[path = "conformance_ngtsc_features/authoring_models_spec.rs"]
mod authoring_models_spec;

#[path = "conformance_ngtsc_features/authoring_outputs_spec.rs"]
mod authoring_outputs_spec;

#[path = "conformance_ngtsc_features/authoring_queries_spec.rs"]
mod authoring_queries_spec;

#[path = "conformance_ngtsc_features/boundary_spec.rs"]
mod boundary_spec;

#[path = "conformance_ngtsc_features/component_indexing_spec.rs"]
mod component_indexing_spec;

#[path = "conformance_ngtsc_features/debug_transform_spec.rs"]
mod debug_transform_spec;

#[path = "conformance_ngtsc_features/declaration_only_emission_spec.rs"]
mod declaration_only_emission_spec;

#[path = "conformance_ngtsc_features/defer_spec.rs"]
mod defer_spec;

#[path = "conformance_ngtsc_features/hmr_spec.rs"]
mod hmr_spec;

#[path = "conformance_ngtsc_features/host_directives_spec.rs"]
mod host_directives_spec;

#[path = "conformance_ngtsc_features/imports_spec.rs"]
mod imports_spec;

#[path = "conformance_ngtsc_features/local_compilation_spec.rs"]
mod local_compilation_spec;

#[path = "conformance_ngtsc_features/monorepo_spec.rs"]
mod monorepo_spec;

#[path = "conformance_ngtsc_features/scope_spec.rs"]
mod scope_spec;

#[path = "conformance_ngtsc_features/service_spec.rs"]
mod service_spec;

#[path = "conformance_ngtsc_features/signal_forms_spec.rs"]
mod signal_forms_spec;

#[path = "conformance_ngtsc_features/standalone_spec.rs"]
mod standalone_spec;
