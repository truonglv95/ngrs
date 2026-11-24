//! 1:1 Conformance test suite for `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/**`.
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

#[path = "conformance_ngtsc_extended_checks/interpolated_signal_not_invoked_spec.rs"]
mod interpolated_signal_not_invoked_spec;

#[path = "conformance_ngtsc_extended_checks/invalid_banana_in_box_spec.rs"]
mod invalid_banana_in_box_spec;

#[path = "conformance_ngtsc_extended_checks/missing_control_flow_directive_spec.rs"]
mod missing_control_flow_directive_spec;

#[path = "conformance_ngtsc_extended_checks/missing_ngforof_let_spec.rs"]
mod missing_ngforof_let_spec;

#[path = "conformance_ngtsc_extended_checks/missing_structural_directive_spec.rs"]
mod missing_structural_directive_spec;

#[path = "conformance_ngtsc_extended_checks/numeric_css_property_requires_unit_spec.rs"]
mod numeric_css_property_requires_unit_spec;

#[path = "conformance_ngtsc_extended_checks/skip_hydration_not_static_spec.rs"]
mod skip_hydration_not_static_spec;

#[path = "conformance_ngtsc_extended_checks/suffix_not_supported_spec.rs"]
mod suffix_not_supported_spec;

#[path = "conformance_ngtsc_extended_checks/text_attribute_not_binding_spec.rs"]
mod text_attribute_not_binding_spec;

#[path = "conformance_ngtsc_extended_checks/uninvoked_function_in_event_binding_spec.rs"]
mod uninvoked_function_in_event_binding_spec;

#[path = "conformance_ngtsc_extended_checks/unparenthesized_nullish_coalescing_spec.rs"]
mod unparenthesized_nullish_coalescing_spec;

#[path = "conformance_ngtsc_extended_checks/unused_let_declaration_spec.rs"]
mod unused_let_declaration_spec;
