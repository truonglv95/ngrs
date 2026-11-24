//! 1:1 Conformance test suite for `@angular/compiler/test/typecheck/*_spec.ts`.
//!
//! Mirrors:
//! - `_submodules/angular/packages/compiler/test/typecheck/util.ts`
//! - `_submodules/angular/packages/compiler/test/typecheck/span_comments_spec.ts`
//! - `_submodules/angular/packages/compiler/test/typecheck/type_check_block_spec.ts`

#[path = "conformance_typecheck_tcb/util.rs"]
mod util;

#[path = "conformance_typecheck_tcb/span_comments_spec.rs"]
mod span_comments_spec;

#[path = "conformance_typecheck_tcb/type_check_block_spec_1.rs"]
mod type_check_block_spec_1;

#[path = "conformance_typecheck_tcb/type_check_block_spec_2.rs"]
mod type_check_block_spec_2;
