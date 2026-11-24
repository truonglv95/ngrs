//! 1:1 Conformance test suite for `@angular/compiler-cli/test/ngtsc/doc_extraction/*_spec.ts`.
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_doc_extraction/test_support.rs"]
mod test_support;

#[path = "conformance_doc_extraction/class_doc_extraction_spec.rs"]
mod class_doc_extraction_spec;

#[path = "conformance_doc_extraction/common_doc_extraction_spec.rs"]
mod common_doc_extraction_spec;

#[path = "conformance_doc_extraction/constant_doc_extraction_spec.rs"]
mod constant_doc_extraction_spec;

#[path = "conformance_doc_extraction/decorator_doc_extraction_spec.rs"]
mod decorator_doc_extraction_spec;

#[path = "conformance_doc_extraction/directive_doc_extraction_spec.rs"]
mod directive_doc_extraction_spec;

#[path = "conformance_doc_extraction/doc_extraction_filtering_spec.rs"]
mod doc_extraction_filtering_spec;

#[path = "conformance_doc_extraction/docs_private_spec.rs"]
mod docs_private_spec;

#[path = "conformance_doc_extraction/enum_doc_extraction_spec.rs"]
mod enum_doc_extraction_spec;

#[path = "conformance_doc_extraction/function_doc_extraction_spec.rs"]
mod function_doc_extraction_spec;

#[path = "conformance_doc_extraction/import_extractor_spec.rs"]
mod import_extractor_spec;

#[path = "conformance_doc_extraction/initializer_api_extraction_spec.rs"]
mod initializer_api_extraction_spec;

#[path = "conformance_doc_extraction/interface_doc_extraction_spec.rs"]
mod interface_doc_extraction_spec;

#[path = "conformance_doc_extraction/jsdoc_extraction_spec.rs"]
mod jsdoc_extraction_spec;

#[path = "conformance_doc_extraction/ng_module_doc_extraction_spec.rs"]
mod ng_module_doc_extraction_spec;

#[path = "conformance_doc_extraction/pipe_doc_extraction_spec.rs"]
mod pipe_doc_extraction_spec;

#[path = "conformance_doc_extraction/reexport_docs_extraction_spec.rs"]
mod reexport_docs_extraction_spec;

#[path = "conformance_doc_extraction/type_alias_doc_extraction_spec.rs"]
mod type_alias_doc_extraction_spec;
