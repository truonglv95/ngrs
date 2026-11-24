// 1:1 Rust conformance tests for Angular `ngtsc/typecheck` (Shard 1 of 4):
// - `program_spec.ts`
// - `type_check_block_spec.ts`
// - `type_checker__completion_spec.ts`
// - `type_constructor_spec.ts`
// - `type_parameter_emitter_spec.ts`
// - `type_checker_spec.ts`
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_typecheck/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_typecheck/program_spec.rs"]
mod program_spec;

#[path = "conformance_ngtsc_typecheck/type_check_block_spec.rs"]
mod type_check_block_spec;

#[path = "conformance_ngtsc_typecheck/type_checker_completion_spec.rs"]
mod type_checker_completion_spec;

#[path = "conformance_ngtsc_typecheck/type_constructor_spec.rs"]
mod type_constructor_spec;

#[path = "conformance_ngtsc_typecheck/type_parameter_emitter_spec.rs"]
mod type_parameter_emitter_spec;

#[path = "conformance_ngtsc_typecheck/type_checker_spec.rs"]
mod type_checker_spec;
