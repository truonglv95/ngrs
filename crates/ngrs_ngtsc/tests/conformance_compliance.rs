//! 1:1 Conformance test suite for `@angular/compiler-cli/test/compliance/`:
//! - `codegen/codegen_compile_spec.ts`
//! - `declaration-only/declaration_only_emit_spec.ts`
//! - `full/full_compile_spec.ts`
//! - `linked/linked_compile_spec.ts`
//! - `local/local_compile_spec.ts`
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_compliance/compliance_harness.rs"]
mod compliance_harness;

#[path = "conformance_compliance/codegen_compile_spec.rs"]
mod codegen_compile_spec;

#[path = "conformance_compliance/declaration_only_emit_spec.rs"]
mod declaration_only_emit_spec;

#[path = "conformance_compliance/full_compile_spec.rs"]
mod full_compile_spec;

#[path = "conformance_compliance/partial_compile_spec.rs"]
mod partial_compile_spec;

#[path = "conformance_compliance/linked_compile_spec.rs"]
mod linked_compile_spec;

#[path = "conformance_compliance/local_compile_spec.rs"]
mod local_compile_spec;
