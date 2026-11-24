//! 1:1 Conformance test suite for Angular template typecheck integration specs:
//! - `ls_typecheck_helpers_spec.ts`
//! - `extended_template_diagnostics_spec.ts`
//! - `template_mapping_spec.ts`
//! - `host_bindings_type_check_spec.ts`
//! - `template_typecheck_spec.ts`
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_template_typecheck/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_template_typecheck/ls_typecheck_helpers_spec.rs"]
mod ls_typecheck_helpers_spec;

#[path = "conformance_ngtsc_template_typecheck/extended_template_diagnostics_spec.rs"]
mod extended_template_diagnostics_spec;

#[path = "conformance_ngtsc_template_typecheck/template_mapping_spec.rs"]
mod template_mapping_spec;

#[path = "conformance_ngtsc_template_typecheck/host_bindings_type_check_spec.rs"]
mod host_bindings_type_check_spec;

#[path = "conformance_ngtsc_template_typecheck/template_typecheck_spec.rs"]
mod template_typecheck_spec;
