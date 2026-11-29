//! Core `PathManipulation`, `ReadonlyFileSystem`, `FileSystem` traits and `InvalidFileSystem`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/file_system/src/types.ts` and `invalid_file_system.ts`.

use super::types::{
    AbsoluteFsPath, FileStats, FileSystemError, FsResult, PathSegment, RelativePath,
};

const UNCONFIGURED_MSG: &str =
    "FileSystem has not been configured. Please call `set_file_system()` before calling this method.";

/// Abstraction over the path manipulation aspects of a file system.
///
/// Designed to be dyn-compatible (`dyn FileSystem`) so file systems can be stored in
/// `Arc<dyn FileSystem>` and thread-local/global registries.
pub trait PathManipulation: Send + Sync {
    fn extname(&self, path: &str) -> String;
    fn is_root(&self, path: &AbsoluteFsPath) -> bool;
    fn is_rooted(&self, path: &str) -> bool;
    fn dirname_str(&self, file: &str) -> String;
    fn join_str(&self, base_path: &str, paths: &[&str]) -> String;
    fn relative_str(&self, from: &str, to: &str) -> RelativePath;
    fn basename(&self, file_path: &str, extension: Option<&str>) -> PathSegment;
    fn normalize_str(&self, path: &str) -> String;
    fn resolve(&self, paths: &[&str]) -> AbsoluteFsPath;
    fn pwd(&self) -> AbsoluteFsPath;
    fn chdir(&self, path: &AbsoluteFsPath);
}

/// Abstraction over the read-only aspects of a file system.
pub trait ReadonlyFileSystem: PathManipulation {
    fn is_case_sensitive(&self) -> bool;
    fn exists(&self, path: &AbsoluteFsPath) -> bool;
    fn read_file(&self, path: &AbsoluteFsPath) -> FsResult<String>;
    fn read_file_buffer(&self, path: &AbsoluteFsPath) -> FsResult<Vec<u8>>;
    fn readdir(&self, path: &AbsoluteFsPath) -> FsResult<Vec<PathSegment>>;
    fn lstat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats>;
    fn stat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats>;
    fn realpath(&self, file_path: &AbsoluteFsPath) -> FsResult<AbsoluteFsPath>;
    fn get_default_lib_location(&self) -> AbsoluteFsPath;

    /// Optional fast-path returning `tsrs_vfs::Entries` directly (e.g. via OS `DirEntry::file_type()`)
    /// without issuing per-child `lstat` + `stat` syscalls.
    fn get_accessible_entries_fast(&self, _path: &AbsoluteFsPath) -> Option<tsrs_vfs::Entries> {
        None
    }
}

/// Mutable file-system abstraction used throughout `ngrs_ngtsc`.
pub trait FileSystem: ReadonlyFileSystem {
    fn write_file(&self, path: &AbsoluteFsPath, data: &[u8], exclusive: bool) -> FsResult<()>;

    fn write_file_str(&self, path: &AbsoluteFsPath, data: &str) -> FsResult<()> {
        self.write_file(path, data.as_bytes(), false)
    }

    fn write_file_str_fast(&self, path: &str, data: &[u8]) -> FsResult<()> {
        let abs = self.resolve(&[path]);
        self.write_file(&abs, data, false)
    }

    fn remove_file(&self, path: &AbsoluteFsPath) -> FsResult<()>;
    fn symlink(&self, target: &AbsoluteFsPath, path: &AbsoluteFsPath) -> FsResult<()>;
    fn copy_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()>;
    fn move_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()>;
    fn ensure_dir(&self, path: &AbsoluteFsPath) -> FsResult<()>;
    fn remove_deep(&self, path: &AbsoluteFsPath) -> FsResult<()>;
}

/// The default [`FileSystem`] used before `set_file_system` is called.
///
/// Mirrors Angular's `InvalidFileSystem`, failing whenever any method is invoked so unconfigured
/// usage is immediately surfaced.
#[derive(Clone, Copy, Debug, Default)]
pub struct InvalidFileSystem;

impl PathManipulation for InvalidFileSystem {
    fn extname(&self, _path: &str) -> String {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn is_root(&self, _path: &AbsoluteFsPath) -> bool {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn is_rooted(&self, _path: &str) -> bool {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn dirname_str(&self, _file: &str) -> String {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn join_str(&self, _base_path: &str, _paths: &[&str]) -> String {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn relative_str(&self, _from: &str, _to: &str) -> RelativePath {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn basename(&self, _file_path: &str, _extension: Option<&str>) -> PathSegment {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn normalize_str(&self, _path: &str) -> String {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn resolve(&self, _paths: &[&str]) -> AbsoluteFsPath {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn pwd(&self) -> AbsoluteFsPath {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn chdir(&self, _path: &AbsoluteFsPath) {
        panic!("{UNCONFIGURED_MSG}");
    }
}

impl ReadonlyFileSystem for InvalidFileSystem {
    fn is_case_sensitive(&self) -> bool {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn exists(&self, _path: &AbsoluteFsPath) -> bool {
        panic!("{UNCONFIGURED_MSG}");
    }

    fn read_file(&self, _path: &AbsoluteFsPath) -> FsResult<String> {
        Err(FileSystemError::Unconfigured)
    }

    fn read_file_buffer(&self, _path: &AbsoluteFsPath) -> FsResult<Vec<u8>> {
        Err(FileSystemError::Unconfigured)
    }

    fn readdir(&self, _path: &AbsoluteFsPath) -> FsResult<Vec<PathSegment>> {
        Err(FileSystemError::Unconfigured)
    }

    fn lstat(&self, _path: &AbsoluteFsPath) -> FsResult<FileStats> {
        Err(FileSystemError::Unconfigured)
    }

    fn stat(&self, _path: &AbsoluteFsPath) -> FsResult<FileStats> {
        Err(FileSystemError::Unconfigured)
    }

    fn realpath(&self, _file_path: &AbsoluteFsPath) -> FsResult<AbsoluteFsPath> {
        Err(FileSystemError::Unconfigured)
    }

    fn get_default_lib_location(&self) -> AbsoluteFsPath {
        panic!("{UNCONFIGURED_MSG}");
    }
}

impl FileSystem for InvalidFileSystem {
    fn write_file(&self, _path: &AbsoluteFsPath, _data: &[u8], _exclusive: bool) -> FsResult<()> {
        Err(FileSystemError::Unconfigured)
    }

    fn remove_file(&self, _path: &AbsoluteFsPath) -> FsResult<()> {
        Err(FileSystemError::Unconfigured)
    }

    fn symlink(&self, _target: &AbsoluteFsPath, _path: &AbsoluteFsPath) -> FsResult<()> {
        Err(FileSystemError::Unconfigured)
    }

    fn copy_file(&self, _from: &AbsoluteFsPath, _to: &AbsoluteFsPath) -> FsResult<()> {
        Err(FileSystemError::Unconfigured)
    }

    fn move_file(&self, _from: &AbsoluteFsPath, _to: &AbsoluteFsPath) -> FsResult<()> {
        Err(FileSystemError::Unconfigured)
    }

    fn ensure_dir(&self, _path: &AbsoluteFsPath) -> FsResult<()> {
        Err(FileSystemError::Unconfigured)
    }

    fn remove_deep(&self, _path: &AbsoluteFsPath) -> FsResult<()> {
        Err(FileSystemError::Unconfigured)
    }
}
