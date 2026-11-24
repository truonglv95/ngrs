//! Conformance Test Shard 1:
//! - `ls_typecheck_helpers_spec.ts` (7 tests)
//! - `extended_template_diagnostics_spec.ts` (10 tests)
//! - `template_mapping_spec.ts` (28 tests)

#[path = "conformance_ngtsc_template_typecheck/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_template_typecheck/ls_typecheck_helpers_spec.rs"]
mod ls_typecheck_helpers_spec;

#[path = "conformance_ngtsc_template_typecheck/extended_template_diagnostics_spec.rs"]
mod extended_template_diagnostics_spec;

#[path = "conformance_ngtsc_template_typecheck/template_mapping_spec.rs"]
mod template_mapping_spec;
