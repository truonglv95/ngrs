//! In-memory mock file systems (`MockFileSystem`, `MockFileSystemPosix`, `MockFileSystemWindows`,
//! `MockFileSystemNative`) and test helpers for unit and integration tests.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/file_system/testing/`.

use std::cell::Cell;
use std::ops::Deref;
use std::sync::{Arc, RwLock};
use std::time::SystemTime;

use indexmap::IndexMap;
use rustc_hash::FxHashSet;
use tsrs_vfs::{Entries, FS, FileInfo, FileMode};

use super::api::{FileSystem, PathManipulation, ReadonlyFileSystem};
use super::compiler_host::into_tsrs_vfs;
use super::helpers::{get_file_system, reset_file_system, set_file_system};
use super::types::{
    AbsoluteFsPath, FileStats, FileSystemError, FsResult, PathSegment, PathStyle, RelativePath,
    extname, normalize_separators, parse_windows_drive,
};

const MAX_SYMLINK_DEPTH: usize = 40;

/// Symbolic link target stored in [`MockFileSystem`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymLink {
    pub path: AbsoluteFsPath,
}

impl SymLink {
    pub fn new(path: AbsoluteFsPath) -> Self {
        Self { path }
    }
}

/// An entry in a [`MockFolder`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MockEntity {
    Folder(MockFolder),
    File(Vec<u8>),
    SymLink(SymLink),
}

impl MockEntity {
    pub fn is_file(&self) -> bool {
        matches!(self, Self::File(_))
    }

    pub fn is_folder(&self) -> bool {
        matches!(self, Self::Folder(_))
    }

    pub fn is_symlink(&self) -> bool {
        matches!(self, Self::SymLink(_))
    }

    pub fn stats(&self) -> FileStats {
        match self {
            Self::File(_) => FileStats::file(),
            Self::Folder(_) => FileStats::directory(),
            Self::SymLink(_) => FileStats::symlink(),
        }
    }
}

/// Ordered map of directory children keyed by canonical segment name, storing `(display_name, entity)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MockFolder {
    entries: IndexMap<String, (String, MockEntity)>,
}

impl MockFolder {
    pub fn new() -> Self {
        Self {
            entries: IndexMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, canonical_key: &str) -> Option<&(String, MockEntity)> {
        self.entries.get(canonical_key)
    }

    pub fn get_mut(&mut self, canonical_key: &str) -> Option<&mut (String, MockEntity)> {
        self.entries.get_mut(canonical_key)
    }

    pub fn insert(&mut self, canonical_key: String, display_name: String, entity: MockEntity) {
        self.entries.insert(canonical_key, (display_name, entity));
    }

    pub fn shift_remove(&mut self, canonical_key: &str) -> Option<(String, MockEntity)> {
        self.entries.shift_remove(canonical_key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &(String, MockEntity))> {
        self.entries.iter()
    }
}

/// Test file descriptor mirroring Angular's `TestFile`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestFile {
    pub name: AbsoluteFsPath,
    pub contents: String,
    pub is_root: Option<bool>,
}

impl TestFile {
    pub fn new(name: AbsoluteFsPath, contents: impl Into<String>) -> Self {
        Self {
            name,
            contents: contents.into(),
            is_root: None,
        }
    }
}

/// Core in-memory [`FileSystem`] supporting files, nested directories, symlinks, case sensitivity,
/// and POSIX/Windows path conventions.
pub struct MockFileSystem {
    style: PathStyle,
    is_case_sensitive: bool,
    cwd: RwLock<AbsoluteFsPath>,
    file_tree: RwLock<MockFolder>,
}

impl MockFileSystem {
    pub fn new(style: PathStyle, is_case_sensitive: bool, cwd: Option<&str>) -> Self {
        let raw_cwd = cwd.unwrap_or("/");
        let normalized_cwd = style.normalize(raw_cwd);
        let fs = Self {
            style,
            is_case_sensitive,
            cwd: RwLock::new(AbsoluteFsPath::new_unchecked(normalized_cwd)),
            file_tree: RwLock::new(MockFolder::new()),
        };
        // Ensure root folder exists in tree so `/` or `C:/` is always a valid directory.
        let root = fs.resolve(&["/"]);
        let _ = fs.ensure_dir(&root);
        fs
    }

    /// Populates the mock file system with `(path, contents)` pairs, automatically creating parent
    /// directories for each file.
    pub fn init_with_files<P, C>(&self, files: impl IntoIterator<Item = (P, C)>) -> FsResult<()>
    where
        P: AsRef<str>,
        C: AsRef<[u8]>,
    {
        for (raw_path, contents) in files {
            let abs_path = self.resolve(&[raw_path.as_ref()]);
            let dir = AbsoluteFsPath::new_unchecked(self.dirname_str(abs_path.as_str()));
            self.ensure_dir(&dir)?;
            FileSystem::write_file(self, &abs_path, contents.as_ref(), false)?;
        }
        Ok(())
    }

    /// Mounts a [`MockFolder`] at root (`/` or `C:/`).
    pub fn init(&self, folder: &MockFolder) -> FsResult<()> {
        let root = self.resolve(&["/"]);
        let mut tree = self.file_tree.write().expect("MockFileSystem lock poisoned");
        let root_key = self.root_key(root.as_str());
        let (_, MockEntity::Folder(root_folder)) = tree
            .entry_or_insert_folder(&root_key, &root_key)
        else {
            return Err(FileSystemError::NotDirectory {
                path: root.into_string(),
                message: "Root is not a folder".to_string(),
            });
        };
        self.copy_into(folder, root_folder);
        Ok(())
    }

    /// Mounts a [`MockFolder`] at `path`, returning an error if `path` already exists.
    pub fn mount(&self, path: &AbsoluteFsPath, folder: &MockFolder) -> FsResult<()> {
        if self.exists(path) {
            return Err(FileSystemError::AlreadyExists {
                path: path.to_string(),
                message: format!("Unable to mount in '{path}' as it already exists."),
            });
        }
        self.ensure_dir(path)?;
        let segments = self.split_segments(path.as_str());
        let mut tree = self.file_tree.write().expect("MockFileSystem lock poisoned");
        let mut current = &mut *tree;
        for (idx, seg) in segments.iter().enumerate() {
            let key = if idx == 0 {
                seg.clone()
            } else {
                self.canonical_segment(seg)
            };
            let (_, MockEntity::Folder(next)) = current.entry_or_insert_folder(&key, seg) else {
                return Err(FileSystemError::NotDirectory {
                    path: path.to_string(),
                    message: "Mount path segment is not a folder".to_string(),
                });
            };
            current = next;
        }
        self.copy_into(folder, current);
        Ok(())
    }

    /// Clones the root folder hierarchy for inspection in tests.
    pub fn dump(&self) -> MockFolder {
        let root = self.resolve(&["/"]);
        match self.find_from_path(&root, false, 0) {
            Some((_, MockEntity::Folder(folder))) => folder,
            _ => MockFolder::new(),
        }
    }

    /// Wraps this mock file system in an `Arc<dyn tsrs_vfs::FS>` (including bundled TypeScript
    /// `lib.*.d.ts` files) ready for `tsrs_compiler::new_compiler_host`.
    pub fn into_vfs(fs: Arc<dyn FileSystem>) -> Arc<dyn FS> {
        into_tsrs_vfs(fs)
    }

    fn copy_into(&self, from: &MockFolder, to: &mut MockFolder) {
        for (_, (display, item)) in from.iter() {
            let key = self.canonical_segment(display);
            let cloned = match item {
                MockEntity::SymLink(link) => MockEntity::SymLink(SymLink::new(link.path.clone())),
                MockEntity::Folder(sub) => {
                    let mut cloned_sub = MockFolder::new();
                    self.copy_into(sub, &mut cloned_sub);
                    MockEntity::Folder(cloned_sub)
                }
                MockEntity::File(bytes) => MockEntity::File(bytes.clone()),
            };
            to.insert(key, display.clone(), cloned);
        }
    }

    fn canonical_segment(&self, segment: &str) -> String {
        if self.is_case_sensitive {
            segment.to_string()
        } else {
            segment.to_lowercase()
        }
    }

    fn root_key(&self, path: &str) -> String {
        if self.style == PathStyle::Windows
            && let Some((drive, _)) = parse_windows_drive(path)
        {
            return format!("{}:", drive.to_ascii_uppercase());
        }
        String::new()
    }

    fn root_prefix(&self, path: &str) -> String {
        if self.style == PathStyle::Windows
            && let Some((drive, _)) = parse_windows_drive(path)
        {
            return format!("{drive}:");
        }
        String::new()
    }

    /// Splits an absolute path into `[root_key, seg1, seg2, ...]`.
    fn split_segments(&self, path: &str) -> Vec<String> {
        let norm = self.style.normalize(path);
        let root = self.root_key(&norm);
        let rest = if self.style == PathStyle::Windows {
            parse_windows_drive(&norm).map_or(norm.as_str(), |(_, r)| r)
        } else {
            norm.as_str()
        };

        let mut segments = Vec::new();
        segments.push(root);
        for part in rest.split('/') {
            if !part.is_empty() && part != "." {
                segments.push(part.to_string());
            }
        }
        segments
    }

    fn split_folder_and_file(&self, path: &AbsoluteFsPath) -> FsResult<(AbsoluteFsPath, String)> {
        let resolved = self.resolve(&[path.as_str()]);
        if self.is_root(&resolved) {
            return Err(FileSystemError::IsDirectory {
                path: path.to_string(),
                message: format!("Path \"{path}\" is root directory."),
            });
        }
        let folder = AbsoluteFsPath::new_unchecked(self.dirname_str(resolved.as_str()));
        let file = self.basename(resolved.as_str(), None).into_string();
        Ok((folder, file))
    }

    fn find_from_path(
        &self,
        path: &AbsoluteFsPath,
        follow_symlinks: bool,
        depth: usize,
    ) -> Option<(AbsoluteFsPath, MockEntity)> {
        enum LookupOutcome {
            Found(AbsoluteFsPath, MockEntity),
            FollowSymlink(AbsoluteFsPath),
            NotFound,
        }

        if depth > MAX_SYMLINK_DEPTH {
            return None;
        }
        let resolved_input = self.resolve(&[path.as_str()]);
        let segments = self.split_segments(resolved_input.as_str());
        let root_prefix = self.root_prefix(resolved_input.as_str());

        // Clone snapshot logic under read lock; recurse outside lock if hitting a symlink.

        let outcome = {
            let tree = self.file_tree.read().expect("MockFileSystem lock poisoned");
            let mut current_folder = &*tree;
            let mut real_segments: Vec<String> = Vec::new();
            let mut outcome = LookupOutcome::NotFound;

            for (idx, seg) in segments.iter().enumerate() {
                let is_last = idx + 1 == segments.len();
                let key = if idx == 0 {
                    seg.clone()
                } else {
                    self.canonical_segment(seg)
                };

                let Some((display_name, entity)) = current_folder.get(&key) else {
                    outcome = LookupOutcome::NotFound;
                    break;
                };

                if idx > 0 {
                    real_segments.push(display_name.clone());
                }

                if !is_last {
                    match entity {
                        MockEntity::Folder(sub) => {
                            current_folder = sub;
                        }
                        MockEntity::File(_) => {
                            outcome = LookupOutcome::NotFound;
                            break;
                        }
                        MockEntity::SymLink(link) => {
                            // Intermediate symlinks are ALWAYS followed regardless of `follow_symlinks`.
                            let remaining: Vec<&str> =
                                segments[idx + 1..].iter().map(String::as_str).collect();
                            let mut resolve_args = Vec::with_capacity(1 + remaining.len());
                            resolve_args.push(link.path.as_str());
                            resolve_args.extend(remaining);
                            let next_path = self.resolve(&resolve_args);
                            outcome = LookupOutcome::FollowSymlink(next_path);
                            break;
                        }
                    }
                } else {
                    match entity {
                        MockEntity::SymLink(link) if follow_symlinks => {
                            let next_path = self.resolve(&[link.path.as_str()]);
                            outcome = LookupOutcome::FollowSymlink(next_path);
                        }
                        other => {
                            let real_path = if real_segments.is_empty() {
                                AbsoluteFsPath::new_unchecked(format!("{root_prefix}/"))
                            } else {
                                AbsoluteFsPath::new_unchecked(format!(
                                    "{root_prefix}/{}",
                                    real_segments.join("/")
                                ))
                            };
                            outcome = LookupOutcome::Found(real_path, other.clone());
                        }
                    }
                }
            }
            outcome
        };

        match outcome {
            LookupOutcome::Found(real_path, entity) => Some((real_path, entity)),
            LookupOutcome::FollowSymlink(target) => {
                self.find_from_path(&target, follow_symlinks, depth + 1)
            }
            LookupOutcome::NotFound => None,
        }
    }
}

impl MockFolder {
    fn entry_or_insert_folder(
        &mut self,
        canonical_key: &str,
        display_name: &str,
    ) -> &mut (String, MockEntity) {
        self.entries
            .entry(canonical_key.to_string())
            .or_insert_with(|| (display_name.to_string(), MockEntity::Folder(MockFolder::new())))
    }
}

impl PathManipulation for MockFileSystem {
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
        self.style.relative(from, to, self.is_case_sensitive)
    }

    fn basename(&self, file_path: &str, extension: Option<&str>) -> PathSegment {
        self.style.basename(file_path, extension)
    }

    fn normalize_str(&self, path: &str) -> String {
        self.style.normalize(path)
    }

    fn resolve(&self, paths: &[&str]) -> AbsoluteFsPath {
        let cwd = self.pwd();
        self.style.resolve(cwd.as_str(), paths)
    }

    fn pwd(&self) -> AbsoluteFsPath {
        self.cwd
            .read()
            .expect("MockFileSystem cwd lock poisoned")
            .clone()
    }

    fn chdir(&self, path: &AbsoluteFsPath) {
        let norm = AbsoluteFsPath::new_unchecked(self.normalize_str(path.as_str()));
        *self.cwd.write().expect("MockFileSystem cwd lock poisoned") = norm;
    }
}

impl ReadonlyFileSystem for MockFileSystem {
    fn is_case_sensitive(&self) -> bool {
        self.is_case_sensitive
    }

    fn exists(&self, path: &AbsoluteFsPath) -> bool {
        // Check follow_symlinks=true so broken symlinks return false and valid symlinks return true,
        // matching Node's fs.existsSync and Angular's MockFileSystem.
        self.find_from_path(path, true, 0).is_some()
    }

    fn read_file(&self, path: &AbsoluteFsPath) -> FsResult<String> {
        let bytes = self.read_file_buffer(path)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn read_file_buffer(&self, path: &AbsoluteFsPath) -> FsResult<Vec<u8>> {
        match self.find_from_path(path, true, 0) {
            Some((_, MockEntity::File(bytes))) => Ok(bytes),
            Some((_, MockEntity::Folder(_))) => Err(FileSystemError::IsDirectory {
                path: path.to_string(),
                message: format!("File \"{path}\" is a directory."),
            }),
            _ => Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: format!("File \"{path}\" does not exist."),
            }),
        }
    }

    fn readdir(&self, path: &AbsoluteFsPath) -> FsResult<Vec<PathSegment>> {
        match self.find_from_path(path, true, 0) {
            Some((_, MockEntity::Folder(folder))) => Ok(folder
                .iter()
                .map(|(_, (display, _))| PathSegment::new_unchecked(display.clone()))
                .collect()),
            Some((_, MockEntity::File(_) | MockEntity::SymLink(_))) => {
                Err(FileSystemError::NotDirectory {
                    path: path.to_string(),
                    message: format!("Unable to read directory \"{path}\". It is a file."),
                })
            }
            None => Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: format!("Unable to read directory \"{path}\". It does not exist."),
            }),
        }
    }

    fn lstat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
        match self.find_from_path(path, false, 0) {
            Some((_, entity)) => Ok(entity.stats()),
            None => Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: format!("File \"{path}\" does not exist."),
            }),
        }
    }

    fn stat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
        match self.find_from_path(path, true, 0) {
            Some((_, entity)) => Ok(entity.stats()),
            None => Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: format!("File \"{path}\" does not exist."),
            }),
        }
    }

    fn realpath(&self, file_path: &AbsoluteFsPath) -> FsResult<AbsoluteFsPath> {
        match self.find_from_path(file_path, true, 0) {
            Some((real_path, _)) => Ok(real_path),
            None => Err(FileSystemError::NotFound {
                path: file_path.to_string(),
                message: format!(
                    "Unable to find the real path of \"{file_path}\". It does not exist."
                ),
            }),
        }
    }

    fn get_default_lib_location(&self) -> AbsoluteFsPath {
        let mut rel = "node_modules/typescript/lib".to_string();
        let mut resolved = self.resolve(&[&rel]);
        let top_level = self.resolve(&["/node_modules/typescript/lib"]);

        while resolved != top_level {
            if self.exists(&resolved) {
                return resolved;
            }
            rel = format!("../{rel}");
            resolved = self.resolve(&[&rel]);
        }
        top_level
    }
}

impl FileSystem for MockFileSystem {
    fn write_file(&self, path: &AbsoluteFsPath, data: &[u8], exclusive: bool) -> FsResult<()> {
        let (folder_path, file_name) = self.split_folder_and_file(path)?;
        let Some((real_folder, MockEntity::Folder(_))) =
            self.find_from_path(&folder_path, true, 0)
        else {
            return Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: format!(
                    "Unable to write file \"{path}\". The containing folder does not exist."
                ),
            });
        };

        let segments = self.split_segments(real_folder.as_str());
        let file_key = self.canonical_segment(&file_name);

        let mut tree = self.file_tree.write().expect("MockFileSystem lock poisoned");
        let mut current = &mut *tree;
        for (idx, seg) in segments.iter().enumerate() {
            let key = if idx == 0 {
                seg.clone()
            } else {
                self.canonical_segment(seg)
            };
            let Some((_, MockEntity::Folder(sub))) = current.get_mut(&key) else {
                return Err(FileSystemError::NotFound {
                    path: path.to_string(),
                    message: format!(
                        "Unable to write file \"{path}\". The containing folder does not exist."
                    ),
                });
            };
            current = sub;
        }

        if exclusive && current.get(&file_key).is_some() {
            return Err(FileSystemError::AlreadyExists {
                path: path.to_string(),
                message: format!(
                    "Unable to exclusively write file \"{path}\". The file already exists."
                ),
            });
        }
        current.insert(file_key, file_name, MockEntity::File(data.to_vec()));
        Ok(())
    }

    fn remove_file(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        let (folder_path, file_name) = self.split_folder_and_file(path)?;
        let Some((real_folder, MockEntity::Folder(_))) =
            self.find_from_path(&folder_path, true, 0)
        else {
            return Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: format!(
                    "Unable to remove file \"{path}\". The containing folder does not exist."
                ),
            });
        };

        let segments = self.split_segments(real_folder.as_str());
        let file_key = self.canonical_segment(&file_name);

        let mut tree = self.file_tree.write().expect("MockFileSystem lock poisoned");
        let mut current = &mut *tree;
        for (idx, seg) in segments.iter().enumerate() {
            let key = if idx == 0 {
                seg.clone()
            } else {
                self.canonical_segment(seg)
            };
            let Some((_, MockEntity::Folder(sub))) = current.get_mut(&key) else {
                return Err(FileSystemError::NotFound {
                    path: path.to_string(),
                    message: format!(
                        "Unable to remove file \"{path}\". The containing folder does not exist."
                    ),
                });
            };
            current = sub;
        }

        if let Some((_, MockEntity::Folder(_))) = current.get(&file_key) {
            return Err(FileSystemError::IsDirectory {
                path: path.to_string(),
                message: format!("Unable to remove file \"{path}\". The path to remove is a folder."),
            });
        }
        current.shift_remove(&file_key);
        Ok(())
    }

    fn symlink(&self, target: &AbsoluteFsPath, path: &AbsoluteFsPath) -> FsResult<()> {
        let (folder_path, link_name) = self.split_folder_and_file(path)?;
        let Some((real_folder, MockEntity::Folder(_))) =
            self.find_from_path(&folder_path, true, 0)
        else {
            return Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: format!(
                    "Unable to create symlink at \"{path}\". The containing folder does not exist."
                ),
            });
        };

        let segments = self.split_segments(real_folder.as_str());
        let link_key = self.canonical_segment(&link_name);

        let mut tree = self.file_tree.write().expect("MockFileSystem lock poisoned");
        let mut current = &mut *tree;
        for (idx, seg) in segments.iter().enumerate() {
            let key = if idx == 0 {
                seg.clone()
            } else {
                self.canonical_segment(seg)
            };
            let Some((_, MockEntity::Folder(sub))) = current.get_mut(&key) else {
                return Err(FileSystemError::NotFound {
                    path: path.to_string(),
                    message: format!(
                        "Unable to create symlink at \"{path}\". The containing folder does not exist."
                    ),
                });
            };
            current = sub;
        }

        current.insert(link_key, link_name, MockEntity::SymLink(SymLink::new(target.clone())));
        Ok(())
    }

    fn copy_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()> {
        let bytes = self.read_file_buffer(from)?;
        FileSystem::write_file(self, to, &bytes, false)
    }

    fn move_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()> {
        let bytes = self.read_file_buffer(from)?;
        FileSystem::write_file(self, to, &bytes, false)?;
        self.remove_file(from)
    }

    fn ensure_dir(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        let resolved = self.resolve(&[path.as_str()]);
        let segments = self.split_segments(resolved.as_str());
        let mut tree = self.file_tree.write().expect("MockFileSystem lock poisoned");
        let mut current = &mut *tree;

        for (idx, seg) in segments.iter().enumerate() {
            let key = if idx == 0 {
                seg.clone()
            } else {
                self.canonical_segment(seg)
            };
            if let Some((_, MockEntity::File(_))) = current.get(&key) {
                return Err(FileSystemError::NotDirectory {
                    path: path.to_string(),
                    message: "Folder already exists as a file.".to_string(),
                });
            }
            let (_, entity) = current.entry_or_insert_folder(&key, seg);
            let MockEntity::Folder(sub) = entity else {
                return Err(FileSystemError::NotDirectory {
                    path: path.to_string(),
                    message: "Path segment is not a directory.".to_string(),
                });
            };
            current = sub;
        }
        Ok(())
    }

    fn remove_deep(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        let (folder_path, base_name) = self.split_folder_and_file(path)?;
        let Some((real_folder, MockEntity::Folder(_))) =
            self.find_from_path(&folder_path, true, 0)
        else {
            return Err(FileSystemError::NotFound {
                path: path.to_string(),
                message: format!(
                    "Unable to remove folder \"{path}\". The containing folder does not exist."
                ),
            });
        };

        let segments = self.split_segments(real_folder.as_str());
        let base_key = self.canonical_segment(&base_name);

        let mut tree = self.file_tree.write().expect("MockFileSystem lock poisoned");
        let mut current = &mut *tree;
        for (idx, seg) in segments.iter().enumerate() {
            let key = if idx == 0 {
                seg.clone()
            } else {
                self.canonical_segment(seg)
            };
            let Some((_, MockEntity::Folder(sub))) = current.get_mut(&key) else {
                return Err(FileSystemError::NotFound {
                    path: path.to_string(),
                    message: format!(
                        "Unable to remove folder \"{path}\". The containing folder does not exist."
                    ),
                });
            };
            current = sub;
        }
        current.shift_remove(&base_key);
        Ok(())
    }
}

impl FS for MockFileSystem {
    fn use_case_sensitive_file_names(&self) -> bool {
        self.is_case_sensitive()
    }

    fn file_exists(&self, path: &str) -> bool {
        if tsrs_vfs::bundled::embedded_file(path).is_some() {
            return true;
        }
        let abs = self.resolve(&[path]);
        self.exists(&abs) && ReadonlyFileSystem::stat(self, &abs).is_ok_and(|s| s.is_file())
    }

    fn read_file(&self, path: &str) -> Option<String> {
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(path) {
            return Some(embedded.to_string());
        }
        let abs = self.resolve(&[path]);
        if !self.file_exists(abs.as_str()) {
            return None;
        }
        ReadonlyFileSystem::read_file(self, &abs).ok()
    }

    fn write_file(&self, path: &str, data: &str) -> Result<(), String> {
        let abs = self.resolve(&[path]);
        let dir = AbsoluteFsPath::new_unchecked(self.dirname_str(abs.as_str()));
        self.ensure_dir(&dir).map_err(|e| e.to_string())?;
        FileSystem::write_file(self, &abs, data.as_bytes(), false).map_err(|e| e.to_string())
    }

    fn append_file(&self, path: &str, data: &str) -> Result<(), String> {
        let abs = self.resolve(&[path]);
        let mut content = if self.file_exists(abs.as_str()) {
            ReadonlyFileSystem::read_file(self, &abs).map_err(|e| e.to_string())?
        } else {
            String::new()
        };
        content.push_str(data);
        FS::write_file(self, abs.as_str(), &content)
    }

    fn remove(&self, path: &str) -> Result<(), String> {
        let abs = self.resolve(&[path]);
        let Ok(st) = self.lstat(&abs) else {
            return Ok(());
        };
        if st.is_directory() {
            self.remove_deep(&abs).map_err(|e| e.to_string())
        } else {
            self.remove_file(&abs).map_err(|e| e.to_string())
        }
    }

    fn chtimes(&self, path: &str, _a_time: SystemTime, _m_time: SystemTime) -> Result<(), String> {
        let abs = self.resolve(&[path]);
        if !self.exists(&abs) {
            return Err(format!("ENOENT: {abs}"));
        }
        Ok(())
    }

    fn directory_exists(&self, path: &str) -> bool {
        if path == "bundled:///libs" || path == "bundled:///" {
            return true;
        }
        let abs = self.resolve(&[path]);
        self.exists(&abs) && ReadonlyFileSystem::stat(self, &abs).is_ok_and(|s| s.is_directory())
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        let abs = self.resolve(&[path]);
        let Ok(children) = self.readdir(&abs) else {
            return Entries::default();
        };
        let mut files = Vec::new();
        let mut directories = Vec::new();
        let mut symlinks = FxHashSet::default();

        for child in children {
            let name = child.as_str();
            if name == "." || name == ".." {
                continue;
            }
            let child_path = AbsoluteFsPath::new_unchecked(self.join_str(abs.as_str(), &[name]));
            if self.lstat(&child_path).is_ok_and(|s| s.is_symbolic_link()) {
                symlinks.insert(name.to_string());
            }
            if let Ok(st) = ReadonlyFileSystem::stat(self, &child_path) {
                if st.is_directory() {
                    directories.push(child.into_string());
                } else if st.is_file() {
                    files.push(child.into_string());
                }
            }
        }
        Entries {
            files,
            directories,
            symlinks: Some(symlinks),
        }
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(path) {
            let name = path.rsplit('/').next().unwrap_or(path).to_string();
            return Some(FileInfo {
                name,
                size: embedded.len() as i64,
                mode: FileMode::None,
                mod_time: None,
            });
        }
        if path == "bundled:///libs" || path == "bundled:///" {
            return Some(FileInfo {
                name: "libs".to_string(),
                size: 0,
                mode: FileMode::Dir,
                mod_time: None,
            });
        }
        let abs = self.resolve(&[path]);
        let st = ReadonlyFileSystem::stat(self, &abs).ok()?;
        let name = self.basename(abs.as_str(), None).into_string();
        if st.is_directory() {
            Some(FileInfo {
                name,
                size: 0,
                mode: FileMode::Dir,
                mod_time: None,
            })
        } else if st.is_file() {
            let size = self.read_file_buffer(&abs).map_or(0, |b| b.len() as i64);
            Some(FileInfo {
                name,
                size,
                mode: FileMode::None,
                mod_time: None,
            })
        } else {
            None
        }
    }

    fn realpath(&self, path: &str) -> String {
        if path.starts_with("bundled:///") {
            return path.to_string();
        }
        let abs = self.resolve(&[path]);
        ReadonlyFileSystem::realpath(self, &abs)
            .map_or_else(|_| abs.into_string(), AbsoluteFsPath::into_string)
    }
}

macro_rules! delegate_mock_fs {
    ($ty:ident) => {
        impl Deref for $ty {
            type Target = MockFileSystem;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl PathManipulation for $ty {
            fn extname(&self, path: &str) -> String {
                self.0.extname(path)
            }
            fn is_root(&self, path: &AbsoluteFsPath) -> bool {
                self.0.is_root(path)
            }
            fn is_rooted(&self, path: &str) -> bool {
                self.0.is_rooted(path)
            }
            fn dirname_str(&self, file: &str) -> String {
                self.0.dirname_str(file)
            }
            fn join_str(&self, base_path: &str, paths: &[&str]) -> String {
                self.0.join_str(base_path, paths)
            }
            fn relative_str(&self, from: &str, to: &str) -> RelativePath {
                self.0.relative_str(from, to)
            }
            fn basename(&self, file_path: &str, extension: Option<&str>) -> PathSegment {
                self.0.basename(file_path, extension)
            }
            fn normalize_str(&self, path: &str) -> String {
                self.0.normalize_str(path)
            }
            fn resolve(&self, paths: &[&str]) -> AbsoluteFsPath {
                self.0.resolve(paths)
            }
            fn pwd(&self) -> AbsoluteFsPath {
                self.0.pwd()
            }
            fn chdir(&self, path: &AbsoluteFsPath) {
                self.0.chdir(path);
            }
        }

        impl ReadonlyFileSystem for $ty {
            fn is_case_sensitive(&self) -> bool {
                self.0.is_case_sensitive()
            }
            fn exists(&self, path: &AbsoluteFsPath) -> bool {
                self.0.exists(path)
            }
            fn read_file(&self, path: &AbsoluteFsPath) -> FsResult<String> {
                ReadonlyFileSystem::read_file(&self.0, path)
            }
            fn read_file_buffer(&self, path: &AbsoluteFsPath) -> FsResult<Vec<u8>> {
                self.0.read_file_buffer(path)
            }
            fn readdir(&self, path: &AbsoluteFsPath) -> FsResult<Vec<PathSegment>> {
                self.0.readdir(path)
            }
            fn lstat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
                self.0.lstat(path)
            }
            fn stat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
                ReadonlyFileSystem::stat(&self.0, path)
            }
            fn realpath(&self, file_path: &AbsoluteFsPath) -> FsResult<AbsoluteFsPath> {
                ReadonlyFileSystem::realpath(&self.0, file_path)
            }
            fn get_default_lib_location(&self) -> AbsoluteFsPath {
                self.0.get_default_lib_location()
            }
        }

        impl FileSystem for $ty {
            fn write_file(
                &self,
                path: &AbsoluteFsPath,
                data: &[u8],
                exclusive: bool,
            ) -> FsResult<()> {
                FileSystem::write_file(&self.0, path, data, exclusive)
            }
            fn remove_file(&self, path: &AbsoluteFsPath) -> FsResult<()> {
                self.0.remove_file(path)
            }
            fn symlink(&self, target: &AbsoluteFsPath, path: &AbsoluteFsPath) -> FsResult<()> {
                self.0.symlink(target, path)
            }
            fn copy_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()> {
                self.0.copy_file(from, to)
            }
            fn move_file(&self, from: &AbsoluteFsPath, to: &AbsoluteFsPath) -> FsResult<()> {
                self.0.move_file(from, to)
            }
            fn ensure_dir(&self, path: &AbsoluteFsPath) -> FsResult<()> {
                self.0.ensure_dir(path)
            }
            fn remove_deep(&self, path: &AbsoluteFsPath) -> FsResult<()> {
                self.0.remove_deep(path)
            }
        }

        impl FS for $ty {
            fn use_case_sensitive_file_names(&self) -> bool {
                FS::use_case_sensitive_file_names(&self.0)
            }
            fn file_exists(&self, path: &str) -> bool {
                FS::file_exists(&self.0, path)
            }
            fn read_file(&self, path: &str) -> Option<String> {
                FS::read_file(&self.0, path)
            }
            fn write_file(&self, path: &str, data: &str) -> Result<(), String> {
                FS::write_file(&self.0, path, data)
            }
            fn append_file(&self, path: &str, data: &str) -> Result<(), String> {
                FS::append_file(&self.0, path, data)
            }
            fn remove(&self, path: &str) -> Result<(), String> {
                FS::remove(&self.0, path)
            }
            fn chtimes(
                &self,
                path: &str,
                a_time: SystemTime,
                m_time: SystemTime,
            ) -> Result<(), String> {
                FS::chtimes(&self.0, path, a_time, m_time)
            }
            fn directory_exists(&self, path: &str) -> bool {
                FS::directory_exists(&self.0, path)
            }
            fn get_accessible_entries(&self, path: &str) -> Entries {
                FS::get_accessible_entries(&self.0, path)
            }
            fn stat(&self, path: &str) -> Option<FileInfo> {
                FS::stat(&self.0, path)
            }
            fn realpath(&self, path: &str) -> String {
                FS::realpath(&self.0, path)
            }
        }
    };
}

/// POSIX in-memory mock file system (`/` root, forward-slash paths).
///
/// Mirrors Angular's `MockFileSystemPosix`.
pub struct MockFileSystemPosix(MockFileSystem);

impl MockFileSystemPosix {
    pub fn new(is_case_sensitive: bool) -> Self {
        Self(MockFileSystem::new(PathStyle::Posix, is_case_sensitive, None))
    }

    pub fn with_cwd(is_case_sensitive: bool, cwd: &str) -> Self {
        Self(MockFileSystem::new(
            PathStyle::Posix,
            is_case_sensitive,
            Some(cwd),
        ))
    }

    pub fn with_files<P, C>(
        is_case_sensitive: bool,
        files: impl IntoIterator<Item = (P, C)>,
    ) -> FsResult<Self>
    where
        P: AsRef<str>,
        C: AsRef<[u8]>,
    {
        let fs = Self::new(is_case_sensitive);
        fs.init_with_files(files)?;
        Ok(fs)
    }
}

impl Default for MockFileSystemPosix {
    fn default() -> Self {
        Self::new(true)
    }
}

delegate_mock_fs!(MockFileSystemPosix);

/// Windows in-memory mock file system (`C:/` root, forward-slash normalized paths).
///
/// Mirrors Angular's `MockFileSystemWindows`.
pub struct MockFileSystemWindows(MockFileSystem);

impl MockFileSystemWindows {
    pub fn new(is_case_sensitive: bool) -> Self {
        Self(MockFileSystem::new(
            PathStyle::Windows,
            is_case_sensitive,
            None,
        ))
    }

    pub fn with_cwd(is_case_sensitive: bool, cwd: &str) -> Self {
        Self(MockFileSystem::new(
            PathStyle::Windows,
            is_case_sensitive,
            Some(cwd),
        ))
    }

    pub fn with_files<P, C>(
        is_case_sensitive: bool,
        files: impl IntoIterator<Item = (P, C)>,
    ) -> FsResult<Self>
    where
        P: AsRef<str>,
        C: AsRef<[u8]>,
    {
        let fs = Self::new(is_case_sensitive);
        fs.init_with_files(files)?;
        Ok(fs)
    }
}

impl Default for MockFileSystemWindows {
    fn default() -> Self {
        Self::new(false)
    }
}

delegate_mock_fs!(MockFileSystemWindows);

/// Host-native in-memory mock file system matching the current OS path style and case sensitivity.
///
/// Mirrors Angular's `MockFileSystemNative`.
pub struct MockFileSystemNative(MockFileSystem);

impl MockFileSystemNative {
    pub fn new() -> Self {
        Self::with_cwd("/")
    }

    pub fn with_cwd(cwd: &str) -> Self {
        let style = PathStyle::native();
        let is_case_sensitive = tsrs_vfs::osvfs::fs().use_case_sensitive_file_names();
        let normalized = if cfg!(windows) {
            style.normalize(cwd)
        } else {
            normalize_separators(cwd)
        };
        Self(MockFileSystem::new(
            style,
            is_case_sensitive,
            Some(&normalized),
        ))
    }

    pub fn with_files<P, C>(files: impl IntoIterator<Item = (P, C)>) -> FsResult<Self>
    where
        P: AsRef<str>,
        C: AsRef<[u8]>,
    {
        let fs = Self::new();
        fs.init_with_files(files)?;
        Ok(fs)
    }
}

impl Default for MockFileSystemNative {
    fn default() -> Self {
        Self::new()
    }
}

delegate_mock_fs!(MockFileSystemNative);

/// Simulated OS configurations used by [`run_in_each_file_system`] and [`init_mock_file_system`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MockOsKind {
    OsX,
    Windows,
    Unix,
    Native,
}

impl MockOsKind {
    pub const ALL: [Self; 4] = [Self::OsX, Self::Windows, Self::Unix, Self::Native];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OsX => "OS/X",
            Self::Windows => "Windows",
            Self::Unix => "Unix",
            Self::Native => "Native",
        }
    }

    pub fn parse(os: &str) -> Option<Self> {
        match os {
            "OS/X" => Some(Self::OsX),
            "Windows" => Some(Self::Windows),
            "Unix" => Some(Self::Unix),
            "Native" => Some(Self::Native),
            _ => None,
        }
    }
}

thread_local! {
    static MOCK_FS_LOCKED: Cell<bool> = const { Cell::new(false) };
}

/// Locks the current thread's mock file system so subsequent [`init_mock_file_system`] calls reuse it.
pub fn lock_mock_file_system() {
    MOCK_FS_LOCKED.with(|c| c.set(true));
}

/// Unlocks the current thread's mock file system.
pub fn unlock_mock_file_system() {
    MOCK_FS_LOCKED.with(|c| c.set(false));
}

/// Creates and installs a mock [`FileSystem`] for `os` on the current thread.
///
/// Mirrors Angular's `initMockFileSystem(os, cwd)`.
pub fn init_mock_file_system(os: MockOsKind, cwd: Option<&str>) -> Arc<dyn FileSystem> {
    if MOCK_FS_LOCKED.with(Cell::get) {
        return get_file_system();
    }
    let fs: Arc<dyn FileSystem> = match os {
        MockOsKind::OsX => Arc::new(MockFileSystemPosix::with_cwd(false, cwd.unwrap_or("/"))),
        MockOsKind::Unix => Arc::new(MockFileSystemPosix::with_cwd(true, cwd.unwrap_or("/"))),
        MockOsKind::Windows => {
            Arc::new(MockFileSystemWindows::with_cwd(false, cwd.unwrap_or("/")))
        }
        MockOsKind::Native => Arc::new(MockFileSystemNative::with_cwd(cwd.unwrap_or("/"))),
    };
    set_file_system(Arc::clone(&fs));
    fs
}

/// Runs `callback` sequentially against `OS/X`, `Windows`, `Unix`, and `Native` mock file systems,
/// resetting the thread's file system to `InvalidFileSystem` after each run.
///
/// Mirrors Angular's `runInEachFileSystem`.
pub fn run_in_each_file_system(mut callback: impl FnMut(MockOsKind)) {
    struct ResetGuard;
    impl Drop for ResetGuard {
        fn drop(&mut self) {
            reset_file_system();
        }
    }

    for os in MockOsKind::ALL {
        let _guard = ResetGuard;
        init_mock_file_system(os, None);
        callback(os);
    }
}
