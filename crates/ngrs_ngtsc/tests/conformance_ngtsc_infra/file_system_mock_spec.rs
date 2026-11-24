//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/file_system/testing/test/mock_file_system_spec.ts`
//! verifying Posix (case-insensitive & case-sensitive), Windows, and Native `MockFileSystem` variants.

use ngrs_ngtsc::file_system::testing::{
    MockFileSystemNative, MockFileSystemPosix, MockFileSystemWindows, run_in_each_file_system,
};
use ngrs_ngtsc::file_system::{FileSystem, get_file_system};
use pretty_assertions::assert_eq;

fn assert_mock_fs_symlinks(fs: &dyn FileSystem) {
    let target_path = fs.resolve(&["/link/target"]);
    let symlink_path = fs.resolve(&["/src/symlink"]);
    let package_json_in_target = fs.resolve(&[target_path.as_str(), "package.json"]);
    let package_json_using_symlink = fs.resolve(&[symlink_path.as_str(), "package.json"]);

    fs.ensure_dir(&target_path).unwrap();
    fs.ensure_dir(&fs.resolve(&["/src"])).unwrap();
    fs.write_file_str(&package_json_in_target, "{}").unwrap();
    fs.symlink(&target_path, &symlink_path).unwrap();

    assert!(fs.exists(&package_json_using_symlink));
    assert!(!fs.exists(&fs.resolve(&[symlink_path.as_str(), "unknown.json"])));
    assert_eq!(fs.read_file(&package_json_in_target).unwrap(), "{}");

    assert_eq!(
        fs.realpath(&package_json_using_symlink).unwrap(),
        package_json_in_target
    );
    assert_eq!(
        fs.realpath(&package_json_in_target).unwrap(),
        package_json_in_target
    );

    assert!(!fs.stat(&symlink_path).unwrap().is_symbolic_link());
    assert!(fs.lstat(&symlink_path).unwrap().is_symbolic_link());

    assert!(!fs.stat(&package_json_using_symlink).unwrap().is_symbolic_link());
    assert!(!fs.lstat(&package_json_using_symlink).unwrap().is_symbolic_link());
}

#[test]
fn mock_file_system_should_support_symlinks_in_each_file_system() {
    run_in_each_file_system(|_os| {
        let fs = get_file_system();
        assert_mock_fs_symlinks(&*fs);
    });
}

#[test]
fn mock_file_system_posix_windows_and_native_explicit_instances_support_symlinks() {
    let posix_cs = MockFileSystemPosix::new(true);
    assert_mock_fs_symlinks(&posix_cs);

    let posix_ci = MockFileSystemPosix::new(false);
    assert_mock_fs_symlinks(&posix_ci);

    let windows = MockFileSystemWindows::new(false);
    assert_mock_fs_symlinks(&windows);

    let native = MockFileSystemNative::new();
    assert_mock_fs_symlinks(&native);
}
