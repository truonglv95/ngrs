// 1:1 Rust conformance tests for Angular `ngtsc/typecheck` (Shard 8):
// - `input_signal_diagnostics_spec.ts` (strict mode: 30 tests)
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

macro_rules! invoke_input_signal_shard {
    () => {
        register_input_signal_tests!(strict);
    };
}

#[path = "conformance_ngtsc_typecheck/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_typecheck/test_case_helper.rs"]
mod test_case_helper;

#[path = "conformance_ngtsc_typecheck/input_signal_diagnostics_spec.rs"]
mod input_signal_diagnostics_spec;
