//! 1:1 Conformance test suite for `@angular/compiler-cli/test/` top-level CLI, i18n,
//! incremental compilation, and main `ngtsc_spec.ts` suites:
//! - `version_helpers_spec.ts`
//! - `typescript_support_spec.ts`
//! - `perform_compile_spec.ts`
//! - `perform_watch_spec.ts`
//! - `extract_i18n_spec.ts`
//! - `ngtsc/xi18n_spec.ts`
//! - `ngtsc/incremental_spec.ts`
//! - `ngtsc/incremental_error_spec.ts`
//! - `ngtsc/incremental_typecheck_spec.ts`
//! - `ngtsc/incremental_semantic_changes_spec.ts`
//! - `ngtsc/ngtsc_spec.ts`
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/version_helpers_spec.rs"]
mod version_helpers_spec;

#[path = "conformance_ngtsc_main_cli/typescript_support_spec.rs"]
mod typescript_support_spec;

#[path = "conformance_ngtsc_main_cli/perform_compile_spec.rs"]
mod perform_compile_spec;

#[path = "conformance_ngtsc_main_cli/perform_watch_spec.rs"]
mod perform_watch_spec;

#[path = "conformance_ngtsc_main_cli/extract_i18n_spec.rs"]
mod extract_i18n_spec;

#[path = "conformance_ngtsc_main_cli/xi18n_spec.rs"]
mod xi18n_spec;

#[path = "conformance_ngtsc_main_cli/incremental_spec.rs"]
mod incremental_spec;

#[path = "conformance_ngtsc_main_cli/incremental_error_spec.rs"]
mod incremental_error_spec;

#[path = "conformance_ngtsc_main_cli/incremental_typecheck_spec.rs"]
mod incremental_typecheck_spec;

#[path = "conformance_ngtsc_main_cli/incremental_semantic_changes_spec.rs"]
mod incremental_semantic_changes_spec;

#[path = "conformance_ngtsc_main_cli/ngtsc_spec.rs"]
mod ngtsc_spec;
