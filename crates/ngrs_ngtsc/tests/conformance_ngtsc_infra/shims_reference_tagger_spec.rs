//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/test/reference_tagger_spec.ts`.

use ngrs_ngtsc::file_system::testing::{TestFile, run_in_each_file_system};
use ngrs_ngtsc::file_system::{AbsoluteFsPath, absolute_from};
use ngrs_ngtsc::shims::{ShimAdapter, ShimReferenceTagger, retag_ts_file, untag_ts_file};
use pretty_assertions::assert_eq;
use tsrs_ast::{FileReference, SourceFile};
use tsrs_core::{P, ResolutionMode, TextRange, alloc_vec};

use crate::test_utils::{TestShimGenerator, make_program, make_sf};

fn make_arbitrary_sf(file_name: &AbsoluteFsPath) -> P<SourceFile> {
    let declare = if file_name.as_str().ends_with(".d.ts") {
        "declare "
    } else {
        ""
    };
    make_sf(
        file_name,
        &format!("export {declare}const UNIMPORTANT = true;"),
    )
}

fn expect_referenced_files(sf: P<SourceFile>, files: &[&str]) {
    let mut actual: Vec<AbsoluteFsPath> = sf
        .referenced_files()
        .iter()
        .map(|f| absolute_from(&f.file_name))
        .collect();
    actual.sort();

    let mut expected: Vec<AbsoluteFsPath> = files.iter().map(|f| absolute_from(f)).collect();
    expected.sort();

    assert_eq!(actual, expected);
}

#[test]
fn should_tag_a_source_file_with_its_appropriate_shims() {
    run_in_each_file_system(|_os| {
        let mut tagger = ShimReferenceTagger::new(["test1", "test2"]);

        let file_name = absolute_from("/file.ts");
        let sf = make_arbitrary_sf(&file_name);
        assert!(sf.referenced_files().is_empty());

        tagger.tag(sf);
        expect_referenced_files(sf, &["/file.test1.ts", "/file.test2.ts"]);
    });
}

#[test]
fn should_not_tag_d_ts_files() {
    run_in_each_file_system(|_os| {
        let mut tagger = ShimReferenceTagger::new(["test1", "test2"]);

        let file_name = absolute_from("/file.d.ts");
        let sf = make_arbitrary_sf(&file_name);

        expect_referenced_files(sf, &[]);
        tagger.tag(sf);
        expect_referenced_files(sf, &[]);
    });
}

#[test]
fn should_not_tag_js_files() {
    run_in_each_file_system(|_os| {
        let mut tagger = ShimReferenceTagger::new(["test1", "test2"]);

        let file_name = absolute_from("/file.js");
        let sf = make_arbitrary_sf(&file_name);

        expect_referenced_files(sf, &[]);
        tagger.tag(sf);
        expect_referenced_files(sf, &[]);
    });
}

#[test]
fn should_not_tag_shim_files() {
    run_in_each_file_system(|_os| {
        let mut tagger = ShimReferenceTagger::new(["test1", "test2"]);
        let file_name = absolute_from("/file.ts");
        let (_program, host, _opts) = make_program(&[TestFile::new(
            file_name,
            "export declare const UNIMPORTANT = true;",
        )]);
        let mut shim_adapter = ShimAdapter::new(
            &host,
            &[],
            Vec::new(),
            vec![Box::new(TestShimGenerator)],
            None,
        );

        let shim_sf = shim_adapter
            .maybe_generate(&absolute_from("/file.testshim.ts"))
            .as_source_file()
            .expect("shim sf");
        assert!(shim_sf.referenced_files().is_empty());

        tagger.tag(shim_sf);
        assert!(shim_sf.referenced_files().is_empty());
    });
}

#[test]
fn should_not_tag_shims_after_finalization() {
    run_in_each_file_system(|_os| {
        let mut tagger = ShimReferenceTagger::new(["test1", "test2"]);
        tagger.finalize();

        let file_name = absolute_from("/file.ts");
        let sf = make_arbitrary_sf(&file_name);

        tagger.tag(sf);
        expect_referenced_files(sf, &[]);
    });
}

#[test]
fn should_not_overwrite_original_referenced_files() {
    run_in_each_file_system(|_os| {
        let mut tagger = ShimReferenceTagger::new(["test"]);

        let file_name = absolute_from("/file.ts");
        let sf = make_arbitrary_sf(&file_name);
        sf.referenced_files
            .set(alloc_vec(vec![P::new(FileReference {
                text_range: TextRange::new(0, 0),
                file_name: absolute_from("/other.ts").into_string(),
                resolution_mode: ResolutionMode::default(),
                preserve: false,
            })]));

        tagger.tag(sf);
        expect_referenced_files(sf, &["/other.ts", "/file.test.ts"]);
    });
}

#[test]
fn should_always_tag_against_the_original_referenced_files() {
    run_in_each_file_system(|_os| {
        let mut tagger1 = ShimReferenceTagger::new(["test1"]);
        let mut tagger2 = ShimReferenceTagger::new(["test2"]);

        let file_name = absolute_from("/file.ts");
        let sf = make_arbitrary_sf(&file_name);

        tagger1.tag(sf);
        tagger2.tag(sf);
        expect_referenced_files(sf, &["/file.test2.ts"]);
    });
}

#[test]
fn tagging_and_untagging_should_be_able_to_untag_references_and_retag_them_later() {
    run_in_each_file_system(|_os| {
        let mut tagger = ShimReferenceTagger::new(["test"]);

        let file_name = absolute_from("/file.ts");
        let sf = make_arbitrary_sf(&file_name);
        sf.referenced_files
            .set(alloc_vec(vec![P::new(FileReference {
                text_range: TextRange::new(0, 0),
                file_name: absolute_from("/other.ts").into_string(),
                resolution_mode: ResolutionMode::default(),
                preserve: false,
            })]));

        tagger.tag(sf);
        expect_referenced_files(sf, &["/other.ts", "/file.test.ts"]);

        untag_ts_file(sf);
        expect_referenced_files(sf, &["/other.ts"]);

        retag_ts_file(sf);
        expect_referenced_files(sf, &["/other.ts", "/file.test.ts"]);
    });
}
