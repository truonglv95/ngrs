//! 1:1 Conformance test suite for 18 Angular `ngtsc` infrastructure subsystem spec files:
//!
//! 1. `file_system/test/compiler_host_spec.ts`
//! 2. `file_system/test/helpers_spec.ts`
//! 3. `file_system/test/logical_spec.ts`
//! 4. `file_system/test/node_js_file_system_spec.ts`
//! 5. `file_system/testing/test/mock_file_system_spec.ts`
//! 6. `logging/test/console_logger_spec.ts`
//! 7. `diagnostics/test/format_compiler_error_spec.ts`
//! 8. `util/test/typescript_spec.ts`
//! 9. `util/test/visitor_spec.ts`
//! 10. `cycles/test/analyzer_spec.ts`
//! 11. `cycles/test/imports_spec.ts`
//! 12. `entry_point/test/entry_point_spec.ts`
//! 13. `entry_point/test/reference_graph_spec.ts`
//! 14. `shims/test/adapter_spec.ts`
//! 15. `shims/test/reference_tagger_spec.ts`
//! 16. `sourcemaps/test/segment_marker_spec.ts`
//! 17. `sourcemaps/test/source_file_spec.ts`
//! 18. `sourcemaps/test/source_file_loader_spec.ts`

#[path = "conformance_ngtsc_infra/test_utils.rs"]
mod test_utils;

#[path = "conformance_ngtsc_infra/file_system_compiler_host_spec.rs"]
mod file_system_compiler_host_spec;

#[path = "conformance_ngtsc_infra/file_system_helpers_spec.rs"]
mod file_system_helpers_spec;

#[path = "conformance_ngtsc_infra/file_system_logical_spec.rs"]
mod file_system_logical_spec;

#[path = "conformance_ngtsc_infra/file_system_node_js_spec.rs"]
mod file_system_node_js_spec;

#[path = "conformance_ngtsc_infra/file_system_mock_spec.rs"]
mod file_system_mock_spec;

#[path = "conformance_ngtsc_infra/logging_console_logger_spec.rs"]
mod logging_console_logger_spec;

#[path = "conformance_ngtsc_infra/diagnostics_format_compiler_error_spec.rs"]
mod diagnostics_format_compiler_error_spec;

#[path = "conformance_ngtsc_infra/util_typescript_spec.rs"]
mod util_typescript_spec;

#[path = "conformance_ngtsc_infra/util_visitor_spec.rs"]
mod util_visitor_spec;

#[path = "conformance_ngtsc_infra/cycles_analyzer_spec.rs"]
mod cycles_analyzer_spec;

#[path = "conformance_ngtsc_infra/cycles_imports_spec.rs"]
mod cycles_imports_spec;

#[path = "conformance_ngtsc_infra/entry_point_spec.rs"]
mod entry_point_spec;

#[path = "conformance_ngtsc_infra/entry_point_reference_graph_spec.rs"]
mod entry_point_reference_graph_spec;

#[path = "conformance_ngtsc_infra/shims_adapter_spec.rs"]
mod shims_adapter_spec;

#[path = "conformance_ngtsc_infra/shims_reference_tagger_spec.rs"]
mod shims_reference_tagger_spec;

#[path = "conformance_ngtsc_infra/sourcemaps_segment_marker_spec.rs"]
mod sourcemaps_segment_marker_spec;

#[path = "conformance_ngtsc_infra/sourcemaps_source_file_spec.rs"]
mod sourcemaps_source_file_spec;

#[path = "conformance_ngtsc_infra/sourcemaps_source_file_loader_spec.rs"]
mod sourcemaps_source_file_loader_spec;
