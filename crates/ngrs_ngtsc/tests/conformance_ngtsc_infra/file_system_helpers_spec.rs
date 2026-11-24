//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/file_system/test/helpers_spec.ts`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use ngrs_ngtsc::file_system::testing::MockFileSystemWindows;
use ngrs_ngtsc::file_system::{
    FileSystem, NodeJSFileSystem, absolute_from, relative_from, with_file_system,
};
use pretty_assertions::assert_eq;

fn with_node_fs<R>(f: impl FnOnce() -> R) -> R {
    let fs: Arc<dyn FileSystem> = Arc::new(NodeJSFileSystem::new());
    with_file_system(fs, f)
}

fn with_win32_fs<R>(f: impl FnOnce() -> R) -> R {
    let fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemWindows::new(false));
    with_file_system(fs, f)
}

#[test]
fn absolute_from_should_not_throw_when_creating_one_from_an_absolute_path() {
    with_node_fs(|| {
        let result = catch_unwind(|| absolute_from("/test.txt"));
        assert!(result.is_ok());
    });
}

#[test]
fn absolute_from_should_not_throw_when_creating_one_from_a_windows_absolute_path() {
    with_win32_fs(|| {
        assert_eq!(absolute_from("C:\\test.txt").as_str(), "C:/test.txt");
    });
    if cfg!(windows) {
        with_node_fs(|| {
            assert_eq!(absolute_from("C:\\test.txt").as_str(), "C:/test.txt");
        });
    }
}

#[test]
fn absolute_from_should_not_throw_when_creating_one_from_a_windows_absolute_path_with_posix_separators()
 {
    with_win32_fs(|| {
        assert_eq!(absolute_from("C:/test.txt").as_str(), "C:/test.txt");
    });
    if cfg!(windows) {
        with_node_fs(|| {
            assert_eq!(absolute_from("C:/test.txt").as_str(), "C:/test.txt");
        });
    }
}

#[test]
fn absolute_from_should_support_windows_drive_letters() {
    with_win32_fs(|| {
        assert_eq!(
            absolute_from("D:\\foo\\test.txt").as_str(),
            "D:/foo/test.txt"
        );
    });
    if cfg!(windows) {
        with_node_fs(|| {
            assert_eq!(
                absolute_from("D:\\foo\\test.txt").as_str(),
                "D:/foo/test.txt"
            );
        });
    }
}

#[test]
fn absolute_from_should_convert_windows_path_separators_to_posix_separators() {
    with_win32_fs(|| {
        assert_eq!(
            absolute_from("C:\\foo\\test.txt").as_str(),
            "C:/foo/test.txt"
        );
    });
    if cfg!(windows) {
        with_node_fs(|| {
            assert_eq!(
                absolute_from("C:\\foo\\test.txt").as_str(),
                "C:/foo/test.txt"
            );
        });
    }
}

#[test]
fn absolute_from_should_throw_when_creating_one_from_a_non_absolute_path() {
    with_node_fs(|| {
        let result = catch_unwind(AssertUnwindSafe(|| absolute_from("test.txt")));
        assert!(result.is_err());
    });
}

#[test]
fn relative_from_should_not_throw_when_creating_one_from_a_relative_path() {
    with_node_fs(|| {
        let result = catch_unwind(|| relative_from("a/b/c.txt"));
        assert!(result.is_ok());
    });
}

#[test]
fn relative_from_should_throw_when_creating_one_from_an_absolute_path() {
    with_node_fs(|| {
        let result = catch_unwind(AssertUnwindSafe(|| relative_from("/a/b/c.txt")));
        assert!(result.is_err());
    });
}

#[test]
fn relative_from_should_throw_when_creating_one_from_a_windows_absolute_path() {
    with_win32_fs(|| {
        let result = catch_unwind(AssertUnwindSafe(|| relative_from("C:/a/b/c.txt")));
        assert!(result.is_err());
    });
    if cfg!(windows) {
        with_node_fs(|| {
            let result = catch_unwind(AssertUnwindSafe(|| relative_from("C:/a/b/c.txt")));
            assert!(result.is_err());
        });
    }
}
