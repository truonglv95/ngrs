//! 1:1 Conformance test suite for `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/**` (Shard 5: 54 tests).
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_extended_checks/test_support.rs"]
mod test_support;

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
