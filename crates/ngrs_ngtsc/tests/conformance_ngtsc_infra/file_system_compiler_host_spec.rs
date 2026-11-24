//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/file_system/test/compiler_host_spec.ts`.

use std::sync::Arc;

use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{NgtscCompilerHost, absolute_from, get_file_system};
use pretty_assertions::assert_eq;
use tsrs_core::ScriptTarget;

#[test]
fn file_exists_should_return_false_for_an_existing_directory() {
    run_in_each_file_system(|_os| {
        let directory = absolute_from("/a/b/c");
        let fs = get_file_system();
        fs.ensure_dir(&directory).unwrap();
        let host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));
        assert!(!host.file_exists(&directory));
    });
}

#[test]
fn read_file_should_return_undefined_for_an_existing_directory() {
    run_in_each_file_system(|_os| {
        let directory = absolute_from("/a/b/c");
        let fs = get_file_system();
        fs.ensure_dir(&directory).unwrap();
        let host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));
        assert_eq!(host.read_file(&directory), None);
    });
}

#[test]
fn get_source_file_should_return_undefined_for_an_existing_directory() {
    run_in_each_file_system(|_os| {
        let directory = absolute_from("/a/b/c");
        let fs = get_file_system();
        fs.ensure_dir(&directory).unwrap();
        let host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));
        assert!(
            host.get_source_file(&directory, ScriptTarget::ES2015)
                .is_none()
        );
    });
}

#[test]
fn use_case_sensitive_file_names_should_return_same_as_file_system_is_case_sensitive() {
    run_in_each_file_system(|_os| {
        let directory = absolute_from("/a/b/c");
        let fs = get_file_system();
        fs.ensure_dir(&directory).unwrap();
        let host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));
        assert_eq!(host.use_case_sensitive_file_names(), fs.is_case_sensitive());
    });
}

#[test]
fn get_canonical_file_name_should_return_original_if_case_sensitive_or_lower_case_otherwise() {
    run_in_each_file_system(|_os| {
        let directory = absolute_from("/a/b/c");
        let fs = get_file_system();
        fs.ensure_dir(&directory).unwrap();
        let host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));
        assert_eq!(
            host.get_canonical_file_name("AbCd.ts"),
            if fs.is_case_sensitive() {
                "AbCd.ts"
            } else {
                "abcd.ts"
            }
        );
    });
}
