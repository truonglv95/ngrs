//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/test/adapter_spec.ts`.

use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::file_system::testing::{TestFile, run_in_each_file_system};
use ngrs_ngtsc::shims::{ShimAdapter, ShimGenerationResult};
use pretty_assertions::assert_eq;

use crate::test_utils::{TestShimGenerator, make_program};

#[test]
fn should_recognize_a_basic_shim_name() {
    run_in_each_file_system(|_os| {
        let (_program, host, _opts) = make_program(&[TestFile::new(
            absolute_from("/test.ts"),
            "export class A {}",
        )]);

        let mut adapter = ShimAdapter::new(
            &host,
            &[],
            Vec::new(),
            vec![Box::new(TestShimGenerator)],
            None,
        );
        let shim_sf = adapter
            .maybe_generate(&absolute_from("/test.testshim.ts"))
            .as_source_file()
            .expect("expected generated shim SourceFile");
        assert_eq!(shim_sf.file_name(), absolute_from("/test.testshim.ts").as_str());
        assert!(shim_sf.text().contains("SHIM_FOR_FILE"));
    });
}

#[test]
fn should_not_recognize_a_normal_file_in_the_program() {
    run_in_each_file_system(|_os| {
        let (_program, host, _opts) = make_program(&[TestFile::new(
            absolute_from("/test.ts"),
            "export class A {}",
        )]);

        let mut adapter = ShimAdapter::new(
            &host,
            &[],
            Vec::new(),
            vec![Box::new(TestShimGenerator)],
            None,
        );
        let shim_sf = adapter.maybe_generate(&absolute_from("/test.ts"));
        assert_eq!(shim_sf, ShimGenerationResult::NotShim);
    });
}

#[test]
fn should_not_recognize_a_shim_named_file_without_a_source_file() {
    run_in_each_file_system(|_os| {
        let (_program, host, _opts) = make_program(&[TestFile::new(
            absolute_from("/test.ts"),
            "export class A {}",
        )]);

        let mut adapter = ShimAdapter::new(
            &host,
            &[],
            Vec::new(),
            vec![Box::new(TestShimGenerator)],
            None,
        );
        let shim_sf = adapter.maybe_generate(&absolute_from("/other.testshim.ts"));

        // Expect `MissingBaseFile` (`undefined` in TS), not `NotShim` (`null`), since that
        // indicates a valid shim path but an invalid/missing underlying source file.
        assert_eq!(shim_sf, ShimGenerationResult::MissingBaseFile);
    });
}

#[test]
fn should_detect_a_prior_shim_if_one_is_available() {
    run_in_each_file_system(|_os| {
        let (program, host, _opts) = make_program(&[TestFile::new(
            absolute_from("/test.ts"),
            "export class A {}",
        )]);
        let mut adapter = ShimAdapter::new(
            &host,
            &[],
            Vec::new(),
            vec![Box::new(TestShimGenerator)],
            None,
        );
        let original_shim = adapter
            .maybe_generate(&absolute_from("/test.testshim.ts"))
            .as_source_file()
            .expect("original shim");

        let mut old_program_source_files = program.get_source_files().to_vec();
        old_program_source_files.push(original_shim);

        let mut adapter2 = ShimAdapter::with_prior_source_files(
            &host,
            &[],
            Vec::new(),
            vec![Box::new(TestShimGenerator)],
            &old_program_source_files,
        );

        let cached_shim = adapter
            .maybe_generate(&absolute_from("/test.testshim.ts"))
            .as_source_file();
        assert_eq!(cached_shim, Some(original_shim));

        let incremental_shim = adapter2
            .maybe_generate(&absolute_from("/test.testshim.ts"))
            .as_source_file();
        assert_eq!(incremental_shim, Some(original_shim));
    });
}
