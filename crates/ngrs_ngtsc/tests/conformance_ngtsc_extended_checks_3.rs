//! 1:1 Conformance test suite for `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/**` (Shard 3: 58 tests).
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

macro_rules! select_interpolated_signal_shard {
    ({ $($p1:tt)* }, { $($p2:tt)* }, { $($p3:tt)* }) => {
        $($p3)*
    };
}

#[path = "conformance_ngtsc_extended_checks/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_extended_checks/interpolated_signal_not_invoked_spec.rs"]
mod interpolated_signal_not_invoked_spec;

#[path = "conformance_ngtsc_extended_checks/missing_control_flow_directive_spec.rs"]
mod missing_control_flow_directive_spec;
