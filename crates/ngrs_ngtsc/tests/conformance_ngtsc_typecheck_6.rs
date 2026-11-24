// 1:1 Rust conformance tests for Angular `ngtsc/typecheck` (Shard 6):
// - `type_checker__get_symbol_of_template_node_spec.ts` (Part 2: 40 tests)
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_typecheck/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_typecheck/type_checker_get_symbol_part2_spec.rs"]
mod type_checker_get_symbol_part2_spec;
