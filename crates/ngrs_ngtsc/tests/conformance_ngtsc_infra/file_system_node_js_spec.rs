//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/file_system/test/node_js_file_system_spec.ts`
//! using real-tempdir equivalents against [`OsFileSystem`](ngrs_ngtsc::file_system::OsFileSystem).

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileSystem, FileSystemError, NodeJSFileSystem, NodeJSPathManipulation,
    NodeJSReadonlyFileSystem, PathManipulation, PathSegment, ReadonlyFileSystem, RelativePath,
    normalize_separators, win32_relative, win32_resolve,
};
use pretty_assertions::assert_eq;

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDirFixture {
    fs: NodeJSFileSystem,
    root: AbsoluteFsPath,
}

impl TempDirFixture {
    fn new(label: &str) -> Self {
        let fs = NodeJSFileSystem::new();
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir();
        let root = fs.resolve(&[
            &base.to_string_lossy(),
            &format!("ngrs_node_fs_spec_{}_{label}_{id}", std::process::id()),
        ]);
        let _ = fs.remove_deep(&root);
        fs.ensure_dir(&root).expect("create tempdir root");
        Self { fs, root }
    }

    fn path(&self, rel: &str) -> AbsoluteFsPath {
        self.fs.resolve(&[self.root.as_str(), rel])
    }
}

impl Drop for TempDirFixture {
    fn drop(&mut self) {
        let _ = self.fs.remove_deep(&self.root);
    }
}

// ============================================================================
// describe('NodeJSPathManipulation')
// ============================================================================

#[test]
fn node_js_path_manipulation_pwd_should_delegate_to_process_cwd() {
    let fs = NodeJSPathManipulation::new();
    let expected_cwd = normalize_separators(
        &std::env::current_dir()
            .expect("process cwd")
            .to_string_lossy(),
    );
    assert_eq!(fs.pwd().as_str(), expected_cwd);

    let abc_path = fs.resolve(&["/a/b/c"]);
    let scoped_fs = NodeJSPathManipulation::with_cwd(&abc_path);
    assert_eq!(scoped_fs.pwd(), abc_path);
}

#[test]
fn node_js_path_manipulation_relative_should_handle_windows_paths_on_different_drives() {
    assert_eq!(
        win32_relative("C:\\a\\b\\c", "D:\\a\\b\\d"),
        RelativePath::Absolute(win32_resolve("C:/", &["D:\\a\\b\\d"]))
    );
    if cfg!(windows) {
        let fs = NodeJSPathManipulation::new();
        assert_eq!(
            fs.relative_str("C:\\a\\b\\c", "D:\\a\\b\\d"),
            RelativePath::Absolute(fs.resolve(&["D:\\a\\b\\d"]))
        );
    }
}

// ============================================================================
// describe('NodeJSReadonlyFileSystem')
// ============================================================================

#[test]
fn node_js_readonly_fs_is_case_sensitive_should_return_true_if_the_fs_is_case_sensitive() {
    let fixture = TempDirFixture::new("case_sensitive");
    let fs = NodeJSReadonlyFileSystem::new();
    let probe = fixture.path("CaseProbeFile.txt");
    fixture
        .fs
        .write_file_str(&probe, "probe")
        .expect("write probe");
    let upper_probe = fixture.path("CASEPROBEFILE.TXT");
    let real_is_case_sensitive = !Path::new(upper_probe.as_str()).exists();
    assert_eq!(fs.is_case_sensitive(), real_is_case_sensitive);
}

#[test]
fn node_js_readonly_fs_exists_should_delegate_to_fs_exists_sync() {
    let fixture = TempDirFixture::new("exists");
    let fs = NodeJSReadonlyFileSystem::new();
    let abc_path = fixture.path("a/b/c");
    let xyz_path = fixture.path("x/y/z");
    fixture.fs.ensure_dir(&abc_path.dirname()).unwrap();
    fixture.fs.write_file_str(&abc_path, "present").unwrap();

    assert!(fs.exists(&abc_path));
    assert!(!fs.exists(&xyz_path));
}

#[test]
fn node_js_readonly_fs_read_file_should_delegate_to_fs_read_file_sync() {
    let fixture = TempDirFixture::new("read_file");
    let fs = NodeJSReadonlyFileSystem::new();
    let abc_path = fixture.path("a/b/c");
    fixture.fs.ensure_dir(&abc_path.dirname()).unwrap();
    fixture
        .fs
        .write_file_str(&abc_path, "Some contents")
        .unwrap();

    let result = fs.read_file(&abc_path).unwrap();
    assert_eq!(result, "Some contents");
}

#[test]
fn node_js_readonly_fs_read_file_buffer_should_delegate_to_fs_read_file_sync() {
    let fixture = TempDirFixture::new("read_file_buf");
    let fs = NodeJSReadonlyFileSystem::new();
    let abc_path = fixture.path("a/b/c");
    fixture.fs.ensure_dir(&abc_path.dirname()).unwrap();
    let buffer = b"Some contents";
    fixture.fs.write_file(&abc_path, buffer, false).unwrap();

    let result = fs.read_file_buffer(&abc_path).unwrap();
    assert_eq!(result, buffer);
}

#[test]
fn node_js_readonly_fs_readdir_should_delegate_to_fs_readdir_sync() {
    let fixture = TempDirFixture::new("readdir");
    let fs = NodeJSReadonlyFileSystem::new();
    let abc_path = fixture.path("a/b/c");
    fixture.fs.ensure_dir(&abc_path).unwrap();
    fixture
        .fs
        .write_file_str(&fixture.fs.resolve(&[abc_path.as_str(), "x"]), "")
        .unwrap();
    fixture
        .fs
        .ensure_dir(&fixture.fs.resolve(&[abc_path.as_str(), "y"]))
        .unwrap();

    let result = fs.readdir(&abc_path).unwrap();
    assert_eq!(
        result,
        vec![
            PathSegment::new_unchecked("x"),
            PathSegment::new_unchecked("y"),
        ]
    );
}

#[test]
fn node_js_readonly_fs_lstat_should_delegate_to_fs_lstat_sync() {
    let fixture = TempDirFixture::new("lstat");
    let fs = NodeJSReadonlyFileSystem::new();
    let target = fixture.path("target.txt");
    let link = fixture.path("link.txt");
    fixture.fs.write_file_str(&target, "hello").unwrap();
    fixture.fs.symlink(&target, &link).unwrap();

    let file_stats = fs.lstat(&target).unwrap();
    assert!(file_stats.is_file());
    assert!(!file_stats.is_symbolic_link());

    let link_stats = fs.lstat(&link).unwrap();
    assert!(link_stats.is_symbolic_link());
    assert!(!link_stats.is_file());
}

#[test]
fn node_js_readonly_fs_stat_should_delegate_to_fs_stat_sync() {
    let fixture = TempDirFixture::new("stat");
    let fs = NodeJSReadonlyFileSystem::new();
    let target = fixture.path("target.txt");
    let link = fixture.path("link.txt");
    fixture.fs.write_file_str(&target, "hello").unwrap();
    fixture.fs.symlink(&target, &link).unwrap();

    let stats = fs.stat(&link).unwrap();
    assert!(stats.is_file());
    assert!(!stats.is_symbolic_link());
}

// ============================================================================
// describe('NodeJSFileSystem')
// ============================================================================

#[test]
fn node_js_fs_write_file_should_delegate_to_fs_write_file_sync() {
    let fixture = TempDirFixture::new("write_file");
    let abc_path = fixture.path("a/b/c");
    let exclusive_new_path = fixture.path("a/b/exclusive_new");
    fixture.fs.ensure_dir(&abc_path.dirname()).unwrap();

    // Non-exclusive write & overwrite
    fixture
        .fs
        .write_file(&abc_path, b"Some contents", false)
        .unwrap();
    assert_eq!(fixture.fs.read_file(&abc_path).unwrap(), "Some contents");

    // Exclusive (`flag: 'wx'`) fails if file already exists, succeeds if new
    let err = fixture
        .fs
        .write_file(&abc_path, b"Some contents", true)
        .expect_err("exclusive write on existing file must fail");
    assert!(matches!(err, FileSystemError::AlreadyExists { .. }));

    fixture
        .fs
        .write_file(&exclusive_new_path, b"Some contents", true)
        .unwrap();
    assert_eq!(
        fixture.fs.read_file(&exclusive_new_path).unwrap(),
        "Some contents"
    );
}

#[test]
fn node_js_fs_remove_file_should_delegate_to_fs_unlink() {
    let fixture = TempDirFixture::new("remove_file");
    let abc_path = fixture.path("a/b/c");
    fixture.fs.ensure_dir(&abc_path.dirname()).unwrap();
    fixture.fs.write_file_str(&abc_path, "temp").unwrap();
    assert!(fixture.fs.exists(&abc_path));

    fixture.fs.remove_file(&abc_path).unwrap();
    assert!(!fixture.fs.exists(&abc_path));
}

#[test]
fn node_js_fs_copy_file_should_delegate_to_fs_copy_file_sync() {
    let fixture = TempDirFixture::new("copy_file");
    let abc_path = fixture.path("a/b/c");
    let xyz_path = fixture.path("x/y/z");
    fixture.fs.ensure_dir(&abc_path.dirname()).unwrap();
    fixture.fs.ensure_dir(&xyz_path.dirname()).unwrap();
    fixture.fs.write_file_str(&abc_path, "copied data").unwrap();

    fixture.fs.copy_file(&abc_path, &xyz_path).unwrap();
    assert!(fixture.fs.exists(&abc_path));
    assert_eq!(fixture.fs.read_file(&xyz_path).unwrap(), "copied data");
}

#[test]
fn node_js_fs_move_file_should_delegate_to_fs_rename_sync() {
    let fixture = TempDirFixture::new("move_file");
    let abc_path = fixture.path("a/b/c");
    let xyz_path = fixture.path("x/y/z");
    fixture.fs.ensure_dir(&abc_path.dirname()).unwrap();
    fixture.fs.ensure_dir(&xyz_path.dirname()).unwrap();
    fixture.fs.write_file_str(&abc_path, "moved data").unwrap();

    fixture.fs.move_file(&abc_path, &xyz_path).unwrap();
    assert!(!fixture.fs.exists(&abc_path));
    assert_eq!(fixture.fs.read_file(&xyz_path).unwrap(), "moved data");
}

#[test]
fn node_js_fs_ensure_dir_should_delegate_to_fs_mkdir_sync() {
    let fixture = TempDirFixture::new("ensure_dir");
    let abc_path = fixture.path("a/b/c");
    assert!(!fixture.fs.exists(&abc_path));

    fixture.fs.ensure_dir(&abc_path).unwrap();
    assert!(fixture.fs.exists(&abc_path));
    assert!(fixture.fs.stat(&abc_path).unwrap().is_directory());
}

#[test]
fn node_js_fs_remove_deep_should_delegate_to_rmdir_sync() {
    let fixture = TempDirFixture::new("remove_deep");
    let abc_path = fixture.path("a/b/c");
    let nested_file = fixture.path("a/b/c/nested.txt");
    fixture.fs.ensure_dir(&abc_path).unwrap();
    fixture.fs.write_file_str(&nested_file, "deep").unwrap();

    let top_a = fixture.path("a");
    fixture.fs.remove_deep(&top_a).unwrap();
    assert!(!fixture.fs.exists(&top_a));
}
