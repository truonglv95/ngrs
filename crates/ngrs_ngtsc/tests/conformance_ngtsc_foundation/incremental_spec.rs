//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/incremental/test/incremental_spec.ts`.

use indexmap::{IndexMap, IndexSet};
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::incremental::{AnalyzedRecordsProvider, IncrementalCompilation};
use ngrs_ngtsc::perf::NOOP_PERF_RECORDER;
use tsrs_ast::SourceFile;
use tsrs_core::P;

use crate::util::{make_program, source_file_or_error};

struct EmptyTraitCompiler;

impl AnalyzedRecordsProvider<()> for EmptyTraitCompiler {
    fn get_analyzed_records(&self) -> IndexMap<P<SourceFile>, Vec<()>> {
        IndexMap::new()
    }
}

#[test]
fn incremental_reconciliation_should_treat_source_files_with_changed_versions_as_changed() {
    run_in_each_file_system(|_os| {
        let foo_path = absolute_from("/foo.ts");
        let (program, _) = make_program(&[(foo_path.as_str(), "export const FOO = true;")]);
        let foo_sf = source_file_or_error(program, &foo_path);
        let trait_compiler = EmptyTraitCompiler;

        let mut version_map_first = IndexMap::new();
        version_map_first.insert(foo_path.clone(), "version.1".to_owned());
        let first_compilation: IncrementalCompilation<(), ()> =
            IncrementalCompilation::fresh(Some(version_map_first));
        first_compilation.record_successful_analysis(&trait_compiler);
        first_compilation.record_successful_emit(foo_sf);

        let mut version_map_second = IndexMap::new();
        version_map_second.insert(foo_path, "version.2".to_owned());
        let modified_resources = IndexSet::new();
        let second_compilation = IncrementalCompilation::incremental(
            program,
            Some(version_map_second),
            program,
            &first_compilation.state(),
            Some(&modified_resources),
            &NOOP_PERF_RECORDER,
        );

        second_compilation.record_successful_analysis(&trait_compiler);
        assert!(!second_compilation.safe_to_skip_emit(foo_sf));
    });
}
