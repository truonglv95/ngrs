//! 1:1 port of `@angular/compiler-cli/test/compliance/codegen/codegen_compile_spec.ts`
//! (Shard 17/17: cases 560..=560 of 561).

#![allow(clippy::needless_raw_string_hashes)]
#[path = "conformance_ngtsc_main_cli/env.rs"]
mod env;

#[path = "conformance_ngtsc_main_cli/compliance_harness.rs"]
mod compliance_harness;

use compliance_harness::{ComplianceSuiteMode, run_compliance_test_by_index};

#[test]
fn case_560_signal_queries_should_handle_a_mix_of_decorator_based_and_signal_based_queries() {
    run_compliance_test_by_index(ComplianceSuiteMode::InstructionCompile, 560);
}
