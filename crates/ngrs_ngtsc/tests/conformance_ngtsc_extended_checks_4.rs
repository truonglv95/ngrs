//! 1:1 Conformance test suite for `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/**` (Shard 4: 56 tests).
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_extended_checks/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_extended_checks/defer_trigger_misconfiguration_spec.rs"]
mod defer_trigger_misconfiguration_spec;

#[path = "conformance_ngtsc_extended_checks/format_extended_error_spec.rs"]
mod format_extended_error_spec;

#[path = "conformance_ngtsc_extended_checks/invalid_banana_in_box_spec.rs"]
mod invalid_banana_in_box_spec;

#[path = "conformance_ngtsc_extended_checks/missing_ngforof_let_spec.rs"]
mod missing_ngforof_let_spec;

#[path = "conformance_ngtsc_extended_checks/missing_structural_directive_spec.rs"]
mod missing_structural_directive_spec;

#[path = "conformance_ngtsc_extended_checks/unused_let_declaration_spec.rs"]
mod unused_let_declaration_spec;
