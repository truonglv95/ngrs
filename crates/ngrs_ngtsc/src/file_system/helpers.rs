//! Thread-local and global [`FileSystem`] state plus static path helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/file_system/src/helpers.ts`, `util.ts`,
//! and `ts_read_directory.ts`.

use std::cell::RefCell;
use std::sync::{Arc, LazyLock, RwLock};

use tsrs_ast::SourceFile;
use tsrs_compiler::Program;
use tsrs_core::P;
use tsrs_vfs::vfsmatch::{self, UNLIMITED_DEPTH};

use super::api::{FileSystem, InvalidFileSystem};
use super::compiler_host::NgtscVfsAdapter;
use super::types::{
    AbsoluteFsPath, FileSystemError, FsResult, PathSegment, PathString, RelativePath,
    normalize_separators,
};

// Thread-local filesystem state:
// - `None`: inherit from `GLOBAL_FS` (or `InvalidFileSystem` if unset).
// - `Some((fs, is_configured))`: thread-specific override (used in parallel tests and scoped runs).
thread_local! {
    static THREAD_FS: RefCell<Option<(Arc<dyn FileSystem>, bool)>> = const { RefCell::new(None) };
}

static GLOBAL_FS: LazyLock<RwLock<Option<(Arc<dyn FileSystem>, bool)>>> =
    LazyLock::new(|| RwLock::new(None));

static INVALID_FS: LazyLock<Arc<dyn FileSystem>> = LazyLock::new(|| Arc::new(InvalidFileSystem));

/// Returns the active [`FileSystem`] for the current thread (falling back to the global
/// [`FileSystem`], or [`InvalidFileSystem`] if unconfigured).
pub fn get_file_system() -> Arc<dyn FileSystem> {
    if let Some((fs, _)) = THREAD_FS.with(|cell| cell.borrow().clone()) {
        return fs;
    }
    if let Ok(guard) = GLOBAL_FS.read()
        && let Some((ref fs, _)) = *guard
    {
        return Arc::clone(fs);
    }
    Arc::clone(&INVALID_FS)
}

/// Returns true if a valid (non-`InvalidFileSystem`) [`FileSystem`] is currently active.
pub fn is_file_system_configured() -> bool {
    if let Some((_, configured)) = THREAD_FS.with(|cell| cell.borrow().clone()) {
        return configured;
    }
    if let Ok(guard) = GLOBAL_FS.read()
        && let Some((_, configured)) = *guard
    {
        return configured;
    }
    false
}

/// Configures the [`FileSystem`] for the current thread and sets the global fallback if unset.
///
/// Using thread-local priority ensures parallel `cargo test` threads never race with each other
/// when installing `MockFileSystem` instances, while worker threads spawned from a CLI process
/// still inherit `GLOBAL_FS`.
pub fn set_file_system(fs: Arc<dyn FileSystem>) {
    THREAD_FS.with(|cell| {
        *cell.borrow_mut() = Some((Arc::clone(&fs), true));
    });
    if let Ok(mut guard) = GLOBAL_FS.write()
        && guard.is_none()
    {
        *guard = Some((fs, true));
    }
}

/// Explicitly sets the process-wide global [`FileSystem`] and updates the current thread.
pub fn set_global_file_system(fs: Arc<dyn FileSystem>) {
    THREAD_FS.with(|cell| {
        *cell.borrow_mut() = Some((Arc::clone(&fs), true));
    });
    if let Ok(mut guard) = GLOBAL_FS.write() {
        *guard = Some((fs, true));
    }
}

/// Resets the current thread's [`FileSystem`] back to [`InvalidFileSystem`].
pub fn reset_file_system() {
    THREAD_FS.with(|cell| {
        *cell.borrow_mut() = Some((Arc::clone(&INVALID_FS), false));
    });
}

/// RAII guard that temporarily installs an optional [`FileSystem`] onto the current thread's
/// `THREAD_FS` slot (for example on a Rayon worker thread) and restores the previous thread-local
/// state on drop.
pub struct ScopedThreadFileSystemGuard {
    prev: Option<(Arc<dyn FileSystem>, bool)>,
    installed: bool,
}

impl ScopedThreadFileSystemGuard {
    #[inline]
    pub fn enter_opt(fs: Option<&Arc<dyn FileSystem>>) -> Self {
        let Some(fs) = fs else {
            return Self {
                prev: None,
                installed: false,
            };
        };
        let prev = THREAD_FS.with(|cell| cell.borrow_mut().replace((Arc::clone(fs), true)));
        Self {
            prev,
            installed: true,
        }
    }
}

impl Drop for ScopedThreadFileSystemGuard {
    #[inline]
    fn drop(&mut self) {
        if self.installed {
            let prev = self.prev.take();
            THREAD_FS.with(|cell| {
                *cell.borrow_mut() = prev;
            });
        }
    }
}

/// Returns the currently configured thread-local (or global fallback) [`FileSystem`] so a calling
/// thread can propagate its isolated [`FileSystem`] across Rayon worker threads.
#[inline]
pub fn active_file_system_opt() -> Option<Arc<dyn FileSystem>> {
    if let Some((fs, true)) = THREAD_FS.with(|cell| cell.borrow().clone()) {
        return Some(fs);
    }
    if let Ok(guard) = GLOBAL_FS.read()
        && let Some((ref fs, true)) = *guard
    {
        return Some(Arc::clone(fs));
    }
    None
}

/// Executes `f` with `fs` installed as the thread-local [`FileSystem`], restoring the previous
/// thread-local state even if `f` panics.
pub fn with_file_system<T>(fs: Arc<dyn FileSystem>, f: impl FnOnce() -> T) -> T {
    let _guard = ScopedThreadFileSystemGuard::enter_opt(Some(&fs));
    f()
}

/// Converts `path` to an [`AbsoluteFsPath`], returning an error if `path` is not rooted.
pub fn try_absolute_from(path: &str) -> FsResult<AbsoluteFsPath> {
    let fs = get_file_system();
    if !fs.is_rooted(path) {
        return Err(FileSystemError::InvalidPath(format!(
            "Internal Error: absoluteFrom({path}): path is not absolute"
        )));
    }
    Ok(fs.resolve(&[path]))
}

/// Converts `path` to an [`AbsoluteFsPath`], panicking if `path` is not rooted.
///
/// Mirrors Angular's `absoluteFrom(path)`.
pub fn absolute_from(path: &str) -> AbsoluteFsPath {
    match try_absolute_from(path) {
        Ok(abs) => abs,
        Err(err) => panic!("{err}"),
    }
}

/// Extracts an [`AbsoluteFsPath`] from a `tsrs_ast::SourceFile`.
pub fn absolute_from_source_file(sf: &SourceFile) -> AbsoluteFsPath {
    get_file_system().resolve(&[sf.file_name()])
}

/// Converts `path` to a [`PathSegment`], returning an error if `path` is rooted.
pub fn try_relative_from(path: &str) -> FsResult<PathSegment> {
    let normalized = normalize_separators(path);
    let fs = get_file_system();
    if fs.is_rooted(&normalized) {
        return Err(FileSystemError::InvalidPath(format!(
            "Internal Error: relativeFrom({path}): path is not relative"
        )));
    }
    Ok(PathSegment::new_unchecked(normalized))
}

/// Converts `path` to a [`PathSegment`], panicking if `path` is rooted.
///
/// Mirrors Angular's `relativeFrom(path)`.
pub fn relative_from(path: &str) -> PathSegment {
    match try_relative_from(path) {
        Ok(seg) => seg,
        Err(err) => panic!("{err}"),
    }
}

/// Static access to `FileSystem::dirname_str`, preserving branded path types.
pub fn dirname<T: PathString + ?Sized>(file: &T) -> T::Owned {
    let res = get_file_system().dirname_str(file.as_path_str());
    T::from_owned_string(res)
}

/// Static access to `FileSystem::join_str`, preserving branded path types.
pub fn join<T: PathString + ?Sized>(base_path: &T, paths: &[&str]) -> T::Owned {
    let res = get_file_system().join_str(base_path.as_path_str(), paths);
    T::from_owned_string(res)
}

/// Static access to `FileSystem::resolve`.
pub fn resolve(base_path: &str, paths: &[&str]) -> AbsoluteFsPath {
    let mut all = Vec::with_capacity(1 + paths.len());
    all.push(base_path);
    all.extend_from_slice(paths);
    get_file_system().resolve(&all)
}

/// Static access to `FileSystem::is_root`.
pub fn is_root(path: &AbsoluteFsPath) -> bool {
    get_file_system().is_root(path)
}

/// Static access to `FileSystem::is_rooted`.
pub fn is_rooted(path: &str) -> bool {
    get_file_system().is_rooted(path)
}

/// Static access to `FileSystem::relative_str`.
pub fn relative(from: &str, to: &str) -> RelativePath {
    get_file_system().relative_str(from, to)
}

/// Static access to `FileSystem::basename`.
pub fn basename(file_path: &str, extension: Option<&str>) -> PathSegment {
    get_file_system().basename(file_path, extension)
}

/// Static access to `FileSystem::extname`.
pub fn extname(path: &str) -> String {
    get_file_system().extname(path)
}

/// Returns true if `relative_path` is relative and does not escape the current directory (`..`).
pub fn is_local_relative_path(relative_path: &str) -> bool {
    !is_rooted(relative_path) && !relative_path.starts_with("..")
}

/// Converts a relative path into a valid relative ES module specifier (prepending `./` if needed).
pub fn to_relative_import(relative_path: &RelativePath) -> RelativePath {
    if is_local_relative_path(relative_path.as_str()) {
        RelativePath::Segment(PathSegment::new_unchecked(format!(
            "./{}",
            relative_path.as_str()
        )))
    } else {
        relative_path.clone()
    }
}

/// String-based convenience variant of [`to_relative_import`].
pub fn to_relative_import_str(relative_path: &str) -> String {
    if is_local_relative_path(relative_path) {
        format!("./{relative_path}")
    } else {
        relative_path.to_string()
    }
}

/// Retrieves a `SourceFile` from `program` or returns a descriptive error listing available files.
///
/// Mirrors `getSourceFileOrError` in `util.ts`.
pub fn get_source_file_or_error(
    program: &Program,
    file_name: &AbsoluteFsPath,
) -> Result<P<SourceFile>, String> {
    if let Some(sf) = program.get_source_file(file_name.as_str()) {
        return Ok(sf);
    }
    let available: Vec<&str> = program
        .get_source_files()
        .iter()
        .map(|sf| sf.file_name())
        .collect();
    Err(format!(
        "Program does not contain \"{file_name}\" - available files are {}",
        available.join(", ")
    ))
}

/// Matches files in `root_dir` using `tsrs_vfs::vfsmatch::read_directory` backed by `fs`.
///
/// Mirrors `createFileSystemTsReadDirectoryFn` in `ts_read_directory.ts`.
pub fn read_directory(
    fs: Arc<dyn FileSystem>,
    root_dir: &str,
    extensions: &[&str],
    excludes: &[&str],
    includes: &[&str],
    depth: Option<usize>,
) -> Vec<String> {
    let current_dir = fs.pwd().into_string();
    let adapter = NgtscVfsAdapter::new(fs);
    vfsmatch::read_directory(
        &adapter,
        &current_dir,
        root_dir,
        extensions,
        excludes,
        includes,
        depth.unwrap_or(UNLIMITED_DEPTH),
    )
}
