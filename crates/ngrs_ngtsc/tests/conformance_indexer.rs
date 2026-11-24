//! 1:1 Conformance test suite for `@angular/compiler-cli/src/ngtsc/indexer/test/*_spec.ts`.
//!
//! Mirrors:
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/test/util.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/test/context_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/test/template_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/test/transform_spec.ts`

#[path = "conformance_indexer/util.rs"]
mod util;

#[path = "conformance_indexer/context_spec.rs"]
mod context_spec;

#[path = "conformance_indexer/template_spec.rs"]
mod template_spec;

#[path = "conformance_indexer/transform_spec.rs"]
mod transform_spec;
