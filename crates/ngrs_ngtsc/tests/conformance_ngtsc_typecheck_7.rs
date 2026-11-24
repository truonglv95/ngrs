// 1:1 Rust conformance tests for Angular `ngtsc/typecheck` (Shard 7):
// - `diagnostics_spec.ts` (Part 2: 35 tests)
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

macro_rules! select_diagnostics_shard {
    ({ $($p1:tt)* }, { $($p2:tt)* }) => {
        $($p2)*
    };
}

#[path = "conformance_ngtsc_typecheck/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_typecheck/diagnostics_spec.rs"]
mod diagnostics_spec;
