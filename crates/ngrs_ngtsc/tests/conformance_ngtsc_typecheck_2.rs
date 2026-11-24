// 1:1 Rust conformance tests for Angular `ngtsc/typecheck` (Shard 2):
// - `diagnostics_spec.ts` (Part 1: 36 tests)
// - `output_function_diagnostics.spec.ts` (14 tests)
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

macro_rules! select_diagnostics_shard {
    ({ $($p1:tt)* }, { $($p2:tt)* }) => {
        $($p1)*
    };
}

#[path = "conformance_ngtsc_typecheck/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_typecheck/test_case_helper.rs"]
mod test_case_helper;

#[path = "conformance_ngtsc_typecheck/diagnostics_spec.rs"]
mod diagnostics_spec;

#[path = "conformance_ngtsc_typecheck/output_function_diagnostics_spec.rs"]
mod output_function_diagnostics_spec;
