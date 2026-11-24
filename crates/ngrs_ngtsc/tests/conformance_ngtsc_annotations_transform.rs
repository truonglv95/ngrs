//! 1:1 Conformance test suite for `@angular/compiler-cli/src/ngtsc/` (`translator`, `transform`,
//! `annotations`, and `core`):
//! - `translator/test/import_manager_spec.ts`
//! - `translator/test/typescript_ast_factory_spec.ts`
//! - `transform/test/compilation_spec.ts`
//! - `transform/jit/test/downlevel_decorators_transform_spec.ts`
//! - `transform/jit/test/initializer_api_transforms_spec.ts`
//! - `transform/jit/test/signal_queries_metadata_transform_spec.ts`
//! - `annotations/common/test/diagnostics_spec.ts`
//! - `annotations/common/test/metadata_spec.ts`
//! - `annotations/common/test/util_spec.ts`
//! - `annotations/component/test/component_spec.ts`
//! - `annotations/directive/test/directive_spec.ts`
//! - `annotations/directive/test/initializer_functions_spec.ts`
//! - `annotations/ng_module/test/ng_module_spec.ts`
//! - `annotations/test/injectable_spec.ts`
//! - `core/test/compiler_spec.ts`

#[path = "conformance_ngtsc_annotations_transform/test_helpers.rs"]
mod test_helpers;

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

#[path = "conformance_ngtsc_annotations_transform/diagnostics_spec.rs"]
mod diagnostics_spec;

#[path = "conformance_ngtsc_annotations_transform/metadata_spec.rs"]
mod metadata_spec;

#[path = "conformance_ngtsc_annotations_transform/util_spec.rs"]
mod util_spec;

#[path = "conformance_ngtsc_annotations_transform/component_spec.rs"]
mod component_spec;

#[path = "conformance_ngtsc_annotations_transform/directive_spec.rs"]
mod directive_spec;

#[path = "conformance_ngtsc_annotations_transform/initializer_functions_spec.rs"]
mod initializer_functions_spec;

#[path = "conformance_ngtsc_annotations_transform/ng_module_spec.rs"]
mod ng_module_spec;

#[path = "conformance_ngtsc_annotations_transform/injectable_spec.rs"]
mod injectable_spec;

#[path = "conformance_ngtsc_annotations_transform/compiler_spec.rs"]
mod compiler_spec;
