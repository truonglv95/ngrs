//! 1:1 Conformance test suite (Shard 2 of 2: 59 tests) for Angular `doc_extraction`:
//! 9. `function_doc_extraction_spec.ts` (8 tests)
//! 10. `import_extractor_spec.ts` (4 tests)
//! 11. `initializer_api_extraction_spec.ts` (11 tests)
//! 12. `interface_doc_extraction_spec.ts` (11 tests)
//! 13. `jsdoc_extraction_spec.ts` (15 tests)
//! 14. `ng_module_doc_extraction_spec.ts` (1 test)
//! 15. `pipe_doc_extraction_spec.ts` (2 tests)
//! 16. `reexport_docs_extraction_spec.ts` (4 tests)
//! 17. `type_alias_doc_extraction_spec.ts` (3 tests)
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_doc_extraction/test_support.rs"]
mod test_support;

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
