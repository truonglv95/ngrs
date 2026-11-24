//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/file_system/test/logical_spec.ts`.

use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{
    LogicalFileSystem, LogicalProjectPath, NgtscCompilerHost, absolute_from, get_file_system,
};
use pretty_assertions::assert_eq;

#[test]
fn logical_file_system_should_determine_logical_paths_in_a_single_root_file_system() {
    run_in_each_file_system(|_os| {
        let host = NgtscCompilerHost::with_defaults(get_file_system());
        let fs = LogicalFileSystem::new(vec![absolute_from("/test")], &host);
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/test/foo/foo.ts")),
            Some(LogicalProjectPath::new_unchecked("/foo/foo"))
        );
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/test/bar/bar.ts")),
            Some(LogicalProjectPath::new_unchecked("/bar/bar"))
        );
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/not-test/bar.ts")),
            None
        );
    });
}

#[test]
fn logical_file_system_should_determine_logical_paths_in_a_multi_root_file_system() {
    run_in_each_file_system(|_os| {
        let host = NgtscCompilerHost::with_defaults(get_file_system());
        let fs = LogicalFileSystem::new(
            vec![absolute_from("/test/foo"), absolute_from("/test/bar")],
            &host,
        );
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/test/foo/foo.ts")),
            Some(LogicalProjectPath::new_unchecked("/foo"))
        );
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/test/bar/bar.ts")),
            Some(LogicalProjectPath::new_unchecked("/bar"))
        );
    });
}

#[test]
fn logical_file_system_should_continue_to_work_when_one_root_is_a_child_of_another() {
    run_in_each_file_system(|_os| {
        let host = NgtscCompilerHost::with_defaults(get_file_system());
        let fs = LogicalFileSystem::new(
            vec![absolute_from("/test"), absolute_from("/test/dist")],
            &host,
        );
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/test/foo.ts")),
            Some(LogicalProjectPath::new_unchecked("/foo"))
        );
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/test/dist/foo.ts")),
            Some(LogicalProjectPath::new_unchecked("/foo"))
        );
    });
}

#[test]
fn logical_file_system_should_always_return_slash_prefixed_logical_paths() {
    run_in_each_file_system(|_os| {
        let host = NgtscCompilerHost::with_defaults(get_file_system());
        let root_fs = LogicalFileSystem::new(vec![absolute_from("/")], &host);
        assert_eq!(
            root_fs.logical_path_of_file(&absolute_from("/foo/foo.ts")),
            Some(LogicalProjectPath::new_unchecked("/foo/foo"))
        );

        let non_root_fs = LogicalFileSystem::new(vec![absolute_from("/test/")], &host);
        assert_eq!(
            non_root_fs.logical_path_of_file(&absolute_from("/test/foo/foo.ts")),
            Some(LogicalProjectPath::new_unchecked("/foo/foo"))
        );
    });
}

#[test]
fn logical_file_system_should_maintain_casing_of_logical_paths() {
    run_in_each_file_system(|_os| {
        let host = NgtscCompilerHost::with_defaults(get_file_system());
        let fs = LogicalFileSystem::new(vec![absolute_from("/Test")], &host);
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/Test/foo/Foo.ts")),
            Some(LogicalProjectPath::new_unchecked("/foo/Foo"))
        );
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/Test/foo/foo.ts")),
            Some(LogicalProjectPath::new_unchecked("/foo/foo"))
        );
        assert_eq!(
            fs.logical_path_of_file(&absolute_from("/Test/bar/bAR.ts")),
            Some(LogicalProjectPath::new_unchecked("/bar/bAR"))
        );
    });
}

#[test]
fn logical_file_system_should_use_case_sensitivity_when_matching_root_dirs() {
    run_in_each_file_system(|_os| {
        let host = NgtscCompilerHost::with_defaults(get_file_system());
        let fs = LogicalFileSystem::new(vec![absolute_from("/Test")], &host);
        if host.use_case_sensitive_file_names() {
            assert_eq!(
                fs.logical_path_of_file(&absolute_from("/test/car/CAR.ts")),
                None
            );
        } else {
            assert_eq!(
                fs.logical_path_of_file(&absolute_from("/test/car/CAR.ts")),
                Some(LogicalProjectPath::new_unchecked("/car/CAR"))
            );
        }
    });
}

#[test]
fn utilities_should_give_a_relative_path_between_two_adjacent_logical_files() {
    run_in_each_file_system(|_os| {
        let res = LogicalProjectPath::relative_path_between(
            &LogicalProjectPath::new_unchecked("/foo"),
            &LogicalProjectPath::new_unchecked("/bar"),
        );
        assert_eq!(res.as_str(), "./bar");
    });
}

#[test]
fn utilities_should_give_a_relative_path_between_two_non_adjacent_logical_files() {
    run_in_each_file_system(|_os| {
        let res = LogicalProjectPath::relative_path_between(
            &LogicalProjectPath::new_unchecked("/foo/index"),
            &LogicalProjectPath::new_unchecked("/bar/index"),
        );
        assert_eq!(res.as_str(), "../bar/index");
    });
}

#[test]
fn utilities_should_maintain_casing_in_relative_path_between_logical_files() {
    run_in_each_file_system(|_os| {
        let res = LogicalProjectPath::relative_path_between(
            &LogicalProjectPath::new_unchecked("/fOO"),
            &LogicalProjectPath::new_unchecked("/bAR"),
        );
        assert_eq!(res.as_str(), "./bAR");
    });
}
