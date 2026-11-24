//! 1:1 Conformance test suite for `@angular/compiler-cli/src/ngtsc/typecheck/test/*_spec.ts`.
#![allow(
    clippy::needless_raw_string_hashes,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::items_after_statements
)]

#[path = "conformance_ngtsc_typecheck/test_support.rs"]
mod test_support;

#[path = "conformance_ngtsc_typecheck/test_case_helper.rs"]
mod test_case_helper;

#[path = "conformance_ngtsc_typecheck/program_spec.rs"]
mod program_spec;

#[path = "conformance_ngtsc_typecheck/type_check_block_spec.rs"]
mod type_check_block_spec;

#[path = "conformance_ngtsc_typecheck/type_checker_completion_spec.rs"]
mod type_checker_completion_spec;

#[path = "conformance_ngtsc_typecheck/type_constructor_spec.rs"]
mod type_constructor_spec;

#[path = "conformance_ngtsc_typecheck/type_parameter_emitter_spec.rs"]
mod type_parameter_emitter_spec;

#[path = "conformance_ngtsc_typecheck/type_checker_spec.rs"]
mod type_checker_spec;

#[path = "conformance_ngtsc_typecheck/type_checker_get_symbol_of_template_node_spec.rs"]
mod type_checker_get_symbol_of_template_node_spec;

#[path = "conformance_ngtsc_typecheck/diagnostics_spec.rs"]
mod diagnostics_spec;

#[path = "conformance_ngtsc_typecheck/output_function_diagnostics_spec.rs"]
mod output_function_diagnostics_spec;

#[path = "conformance_ngtsc_typecheck/input_signal_diagnostics_spec.rs"]
mod input_signal_diagnostics_spec;

#[path = "conformance_ngtsc_typecheck/model_signal_diagnostics_spec.rs"]
mod model_signal_diagnostics_spec;
