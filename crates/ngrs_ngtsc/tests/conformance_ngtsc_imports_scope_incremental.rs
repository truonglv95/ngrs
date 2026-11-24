//! 1:1 Conformance test suite for Angular `ngtsc` imports, metadata, scope & incremental specs:
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/imports/test/default_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/imports/test/emitter_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/metadata/test/dts_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/scope/test/dependency_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/scope/test/local_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/incremental/test/incremental_spec.ts`

#[path = "conformance_ngtsc_foundation/util.rs"]
mod util;

#[path = "conformance_ngtsc_foundation/default_spec.rs"]
mod default_spec;

#[path = "conformance_ngtsc_foundation/emitter_spec.rs"]
mod emitter_spec;

#[path = "conformance_ngtsc_foundation/dts_spec.rs"]
mod dts_spec;

#[path = "conformance_ngtsc_foundation/dependency_spec.rs"]
mod dependency_spec;

#[path = "conformance_ngtsc_foundation/local_spec.rs"]
mod local_spec;

#[path = "conformance_ngtsc_foundation/incremental_spec.rs"]
mod incremental_spec;
