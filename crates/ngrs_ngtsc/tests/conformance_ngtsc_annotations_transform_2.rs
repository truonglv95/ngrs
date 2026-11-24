//! 1:1 port of Angular `ngtsc` annotations and core compiler conformance specs (Part 2 of 2:
//! Specs 7–15, 87 tests, keeping per-binary `tsrs` `Program` count well below 120):
//! - `annotations/common/test/diagnostics_spec.ts`
//! - `annotations/common/test/metadata_spec.ts`
//! - `annotations/common/test/util_spec.ts`
//! - `annotations/component/test/component_spec.ts`
//! - `annotations/directive/test/directive_spec.ts`
//! - `annotations/directive/test/initializer_functions_spec.ts`
//! - `annotations/ng_module/test/ng_module_spec.ts`
//! - `annotations/test/injectable_spec.ts`
//! - `core/test/compiler_spec.ts`

#[path = "conformance_ngtsc_annotations_transform/test_helpers_2.rs"]
mod test_helpers_2;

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
