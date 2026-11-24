//! 1:1 Conformance test suite (Part 1: `translator` & `transform`) for `@angular/compiler-cli/src/ngtsc/`.
//!
//! Mirrors:
//! 1. `translator/test/import_manager_spec.ts` (41 tests)
//! 2. `translator/test/typescript_ast_factory_spec.ts` (64 tests)
//! 3. `transform/test/compilation_spec.ts` (9 tests)
//! 4. `transform/jit/test/downlevel_decorators_transform_spec.ts` (29 tests)
//! 5. `transform/jit/test/initializer_api_transforms_spec.ts` (20 tests)
//! 6. `transform/jit/test/signal_queries_metadata_transform_spec.ts` (8 tests)

#[path = "conformance_ngtsc_annotations_transform/test_helpers_1.rs"]
mod test_helpers_1;

#[path = "conformance_ngtsc_annotations_transform/import_manager_spec.rs"]
mod import_manager_spec;

#[path = "conformance_ngtsc_annotations_transform/typescript_ast_factory_spec.rs"]
mod typescript_ast_factory_spec;

#[path = "conformance_ngtsc_annotations_transform/compilation_spec.rs"]
mod compilation_spec;

#[path = "conformance_ngtsc_annotations_transform/downlevel_decorators_transform_spec.rs"]
mod downlevel_decorators_transform_spec;

#[path = "conformance_ngtsc_annotations_transform/initializer_api_transforms_spec.rs"]
mod initializer_api_transforms_spec;

#[path = "conformance_ngtsc_annotations_transform/signal_queries_metadata_transform_spec.rs"]
mod signal_queries_metadata_transform_spec;
