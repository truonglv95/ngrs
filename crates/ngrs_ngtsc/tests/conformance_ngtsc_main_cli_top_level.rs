//! 1:1 Conformance test suite — Shard 1 (Top-Level CLI, Version Helpers, TypeScript Support,
//! `perform_compile`, `perform_watch`, `extract_i18n`, and `ngtsc/xi18n`):
//! - `_submodules/angular/packages/compiler-cli/test/version_helpers_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/test/typescript_support_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/test/perform_compile_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/test/perform_watch_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/test/extract_i18n_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/test/ngtsc/xi18n_spec.ts`

#![allow(clippy::needless_raw_string_hashes)]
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
