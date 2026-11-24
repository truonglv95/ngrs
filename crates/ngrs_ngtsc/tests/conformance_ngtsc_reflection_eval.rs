//! 1:1 Conformance test suite for Angular `ngtsc` reflection & partial evaluator specs:
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/reflection/test/ts_host_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/partial_evaluator/test/evaluator_spec.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/partial_evaluator/test/diagnostics_spec.ts`

#[path = "conformance_ngtsc_foundation/util.rs"]
mod util;

#[path = "conformance_ngtsc_foundation/ts_host_spec.rs"]
mod ts_host_spec;

#[path = "conformance_ngtsc_foundation/evaluator_spec.rs"]
mod evaluator_spec;

#[path = "conformance_ngtsc_foundation/diagnostics_spec.rs"]
mod diagnostics_spec;
