//! 1:1 Conformance test suite (Shard 1 of 2: 58 tests) for Angular `doc_extraction`:
//! 1. `class_doc_extraction_spec.ts` (23 tests)
//! 2. `common_doc_extraction_spec.ts` (1 test)
//! 3. `constant_doc_extraction_spec.ts` (5 tests)
//! 4. `decorator_doc_extraction_spec.ts` (5 tests)
//! 5. `directive_doc_extraction_spec.ts` (15 tests)
//! 6. `doc_extraction_filtering_spec.ts` (2 tests)
//! 7. `docs_private_spec.ts` (5 tests)
//! 8. `enum_doc_extraction_spec.ts` (2 tests)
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
