//! Native OS [`FileSystem`] implementation backed by `std::fs` and `tsrs_vfs::osvfs`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/file_system/src/node_js_file_system.ts`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{OnceLock, RwLock};
use std::time::SystemTime;

use tsrs_vfs::{Entries, FS, FileInfo};

use super::api::{FileSystem, PathManipulation, ReadonlyFileSystem};
use super::types::{
    AbsoluteFsPath, FileStats, FileSystemError, FsResult, PathSegment, PathStyle, RelativePath,
    extname, normalize_separators,
};

/// Native OS file system wrapping `std::fs` and `tsrs_vfs::osvfs`.
///
/// Mirrors Angular's `NodeJSFileSystem`.
pub struct OsFileSystem {
    cwd: RwLock<AbsoluteFsPath>,
    style: PathStyle,
}

/// Alias matching Angular's `NodeJSPathManipulation`.
pub type NodeJSPathManipulation = OsFileSystem;

/// Alias matching Angular's `NodeJSReadonlyFileSystem`.
pub type NodeJSReadonlyFileSystem = OsFileSystem;

/// Alias matching Angular's `NodeJSFileSystem`.
pub type NodeJSFileSystem = OsFileSystem;

fn toggle_ascii_case(s: &str) -> String {
    s.chars()
        .map(|ch| {
            if ch.is_ascii_uppercase() {
                ch.to_ascii_lowercase()
            } else if ch.is_ascii_lowercase() {
                ch.to_ascii_uppercase()
            } else {
                ch
            }
        })
        .collect()
}

/// Detects whether the host OS file system is case-sensitive, matching Angular's
/// `NodeJSReadonlyFileSystem.isCaseSensitive()` (`!fs.existsSync(toggleCase(currentFileName))`).
pub(crate) fn host_fs_is_case_sensitive() -> bool {
    static CASE_SENSITIVE: OnceLock<bool> = OnceLock::new();
    *CASE_SENSITIVE.get_or_init(|| {
        if let Ok(exe) = std::env::current_exe()
            && exe.exists()
        {
            let raw = normalize_separators(&exe.to_string_lossy());
            let toggled = toggle_ascii_case(&raw);
            if toggled != raw {
                return !Path::new(&toggled).exists();
            }
        }
        tsrs_vfs::osvfs::fs().use_case_sensitive_file_names()
    })
}

impl OsFileSystem {
    pub fn new() -> Self {
        let style = PathStyle::native();
        let initial_cwd = std::env::current_dir().map_or_else(
            |_| {
                if style == PathStyle::Windows {
                    "C:/".to_string()
                } else {
                    "/".to_string()
                }
            },
            |p| style.normalize(&p.to_string_lossy()),
        );
        Self {
            cwd: RwLock::new(AbsoluteFsPath::new_unchecked(initial_cwd)),
            style,
        }
    }

    pub fn with_cwd(cwd: &AbsoluteFsPath) -> Self {
        let style = PathStyle::native();
        let norm = style.normalize(cwd.as_str());
        Self {
            cwd: RwLock::new(AbsoluteFsPath::new_unchecked(norm)),
            style,
        }
    }

    /// Reads raw file text directly from `std::fs` / embedded libs without `.d.ts` skeleton compaction.
    pub fn read_file_raw(&self, path: &AbsoluteFsPath) -> FsResult<String> {
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(path.as_str()) {
            return Ok(embedded.to_string());
        }
        fs::read_to_string(path.as_str())
            .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
    }

    /// Returns the underlying `tsrs_vfs::osvfs::fs()` singleton.
    pub fn os_vfs(&self) -> &'static dyn FS {
        tsrs_vfs::osvfs::fs()
    }
}

impl Default for OsFileSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl PathManipulation for OsFileSystem {
    fn extname(&self, path: &str) -> String {
        extname(path)
    }

    fn is_root(&self, path: &AbsoluteFsPath) -> bool {
        self.dirname_str(path.as_str()) == self.normalize_str(path.as_str())
    }

    fn is_rooted(&self, path: &str) -> bool {
        self.style.is_rooted(path)
    }

    fn dirname_str(&self, file: &str) -> String {
        self.style.dirname(file)
    }

    fn join_str(&self, base_path: &str, paths: &[&str]) -> String {
        self.style.join(base_path, paths)
    }

    fn relative_str(&self, from: &str, to: &str) -> RelativePath {
        self.style.relative(from, to, self.is_case_sensitive())
    }

    fn basename(&self, file_path: &str, extension: Option<&str>) -> PathSegment {
        self.style.basename(file_path, extension)
    }

    fn normalize_str(&self, path: &str) -> String {
        normalize_separators(path)
    }

    fn resolve(&self, paths: &[&str]) -> AbsoluteFsPath {
        if let [single] = paths
            && self.style == PathStyle::Posix
            && single.starts_with('/')
            && !single.contains('\\')
            && !single.contains("/.")
            && !single.contains("//")
            && (single.len() == 1 || !single.ends_with('/'))
        {
            return AbsoluteFsPath::new_unchecked(*single);
        }
        if paths.iter().any(|p| self.style.is_rooted(p)) {
            let dummy_root = if self.style == PathStyle::Windows {
                "C:/"
            } else {
                "/"
            };
            return self.style.resolve(dummy_root, paths);
        }
        let cwd = self.pwd();
        self.style.resolve(cwd.as_str(), paths)
    }

    fn pwd(&self) -> AbsoluteFsPath {
        self.cwd
            .read()
            .expect("OsFileSystem cwd lock poisoned")
            .clone()
    }

    fn chdir(&self, path: &AbsoluteFsPath) {
        let normalized = AbsoluteFsPath::new_unchecked(self.normalize_str(path.as_str()));
        *self.cwd.write().expect("OsFileSystem cwd lock poisoned") = normalized;
    }
}

impl ReadonlyFileSystem for OsFileSystem {
    fn is_case_sensitive(&self) -> bool {
        host_fs_is_case_sensitive()
    }

    fn exists(&self, path: &AbsoluteFsPath) -> bool {
        if let Some(rest) = path.as_str().strip_prefix("bundled:///") {
            return rest == "libs" || tsrs_vfs::bundled::embedded_file(path.as_str()).is_some();
        }
        Path::new(path.as_str()).exists()
    }

    fn read_file(&self, path: &AbsoluteFsPath) -> FsResult<String> {
        if super::dts_skeleton::is_cacheable_node_modules_dts(path.as_str()) {
            return super::dts_skeleton::read_cached_node_modules_dts_mem(self, path);
        }
        self.read_file_raw(path)
    }

    fn read_file_buffer(&self, path: &AbsoluteFsPath) -> FsResult<Vec<u8>> {
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(path.as_str()) {
            return Ok(embedded.as_bytes().to_vec());
        }
        fs::read(path.as_str()).map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
    }

    fn readdir(&self, path: &AbsoluteFsPath) -> FsResult<Vec<PathSegment>> {
        let dir = fs::read_dir(path.as_str())
            .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))?;
        let mut entries = Vec::new();
        for entry in dir {
            let entry = entry.map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))?;
            entries.push(PathSegment::new_unchecked(
                entry.file_name().to_string_lossy().into_owned(),
            ));
        }
        entries.sort();
        Ok(entries)
    }

    fn lstat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
        let meta = fs::symlink_metadata(path.as_str())
            .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))?;
        let ft = meta.file_type();
        Ok(FileStats::new(ft.is_file(), ft.is_dir(), ft.is_symlink()))
    }

    fn stat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
        if let Some(rest) = path.as_str().strip_prefix("bundled:///") {
            if rest.is_empty() || rest == "libs" {
                return Ok(FileStats::directory());
            }
            if tsrs_vfs::bundled::embedded_file(path.as_str()).is_some() {
                return Ok(FileStats::file());
            }
            return Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: "Bundled file not found".to_string(),
            });
        }
        let meta = fs::metadata(path.as_str())
            .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))?;
        let ft = meta.file_type();
        Ok(FileStats::new(ft.is_file(), ft.is_dir(), ft.is_symlink()))
    }

    fn realpath(&self, file_path: &AbsoluteFsPath) -> FsResult<AbsoluteFsPath> {
        if file_path.as_str().starts_with("bundled:///") {
            return Ok(file_path.clone());
        }
        // Verify existence first (tsrs_vfs::osvfs::realpath returns input unchanged on error).
        let _ = fs::metadata(file_path.as_str())
            .map_err(|err| FileSystemError::from_io_error(file_path.as_str(), &err))?;
        let real = tsrs_vfs::osvfs::fs().realpath(file_path.as_str());
        Ok(self.resolve(&[&real]))
    }

    fn get_default_lib_location(&self) -> AbsoluteFsPath {
        AbsoluteFsPath::new_unchecked(tsrs_vfs::bundled::default_lib_path())
    }

    fn get_accessible_entries_fast(&self, path: &AbsoluteFsPath) -> Option<Entries> {
        Some(tsrs_vfs::osvfs::fs().get_accessible_entries(path.as_str()))
    }
}

impl FileSystem for OsFileSystem {
    fn write_file(&self, path: &AbsoluteFsPath, data: &[u8], exclusive: bool) -> FsResult<()> {
        if exclusive {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path.as_str())
                .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))?;
            file.write_all(data)
                .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
        } else {
            fs::write(path.as_str(), data)
                .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
        }
    }

    #[inline]
    fn write_file_str_fast(&self, path: &str, data: &[u8]) -> FsResult<()> {
        if self.style == PathStyle::Posix
            && path.starts_with('/')
            && !path.contains('\\')
            && !path.contains("/.")
            && !path.contains("//")
        {
            return fs::write(path, data)
                .map_err(|err| FileSystemError::from_io_error(path, &err));
        }
        let abs = self.resolve(&[path]);
        FileSystem::write_file(self, &abs, data, false)
    }

    fn remove_file(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        fs::remove_file(path.as_str())
            .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
    }

    fn symlink(&self, target: &AbsoluteFsPath, path: &AbsoluteFsPath) -> FsResult<()> {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target.as_str(), path.as_str())
                .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
        }
        #[cfg(windows)]
        {
            let is_dir = fs::metadata(target.as_str()).is_ok_and(|m| m.is_dir());
            let res = if is_dir {
                std::os::windows::fs::symlink_dir(target.as_str(), path.as_str())
            } else {
                std::os::windows::fs::symlink_file(target.as_str(), path.as_str())
            };
            res.map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = target;
            Err(FileSystemError::from_io_error(
                path.as_str(),
                &std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "symlinks are unsupported on this platform",
                ),
            ))
        }
    }

    fn copy_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()> {
        fs::copy(from.as_str(), to.as_str())
            .map(|_| ())
            .map_err(|err| FileSystemError::from_io_error(from.as_str(), &err))
    }

    fn move_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()> {
        fs::rename(from.as_str(), to.as_str())
            .map_err(|err| FileSystemError::from_io_error(from.as_str(), &err))
    }

    fn ensure_dir(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        fs::create_dir_all(path.as_str())
            .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
    }

    fn remove_deep(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        let meta = fs::symlink_metadata(path.as_str())
            .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))?;
        if meta.is_dir() {
            fs::remove_dir_all(path.as_str())
                .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
        } else {
            fs::remove_file(path.as_str())
                .map_err(|err| FileSystemError::from_io_error(path.as_str(), &err))
        }
    }
}

impl FS for OsFileSystem {
    fn use_case_sensitive_file_names(&self) -> bool {
        tsrs_vfs::osvfs::fs().use_case_sensitive_file_names()
    }

    fn file_exists(&self, path: &str) -> bool {
        if tsrs_vfs::bundled::embedded_file(path).is_some() {
            return true;
        }
        tsrs_vfs::osvfs::fs().file_exists(path)
    }

    fn read_file(&self, path: &str) -> Option<String> {
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(path) {
            return Some(embedded.to_string());
        }
        tsrs_vfs::osvfs::fs().read_file(path)
    }

    fn write_file(&self, path: &str, data: &str) -> Result<(), String> {
        tsrs_vfs::osvfs::fs().write_file(path, data)
    }

    fn append_file(&self, path: &str, data: &str) -> Result<(), String> {
        tsrs_vfs::osvfs::fs().append_file(path, data)
    }

    fn remove(&self, path: &str) -> Result<(), String> {
        tsrs_vfs::osvfs::fs().remove(path)
    }

    fn chtimes(&self, path: &str, a_time: SystemTime, m_time: SystemTime) -> Result<(), String> {
        tsrs_vfs::osvfs::fs().chtimes(path, a_time, m_time)
    }

    fn directory_exists(&self, path: &str) -> bool {
        if path == "bundled:///libs" {
            return true;
        }
        tsrs_vfs::osvfs::fs().directory_exists(path)
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        tsrs_vfs::osvfs::fs().get_accessible_entries(path)
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        tsrs_vfs::osvfs::fs().stat(path)
    }

    fn realpath(&self, path: &str) -> String {
        if path.starts_with("bundled:///") {
            return path.to_string();
        }
        tsrs_vfs::osvfs::fs().realpath(path)
    }
}
