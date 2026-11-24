//! Logical project paths and `rootDirs` mapping (`LogicalProjectPath` and `LogicalFileSystem`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/file_system/src/logical.ts`.

use std::borrow::Borrow;
use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, RwLock};

use rustc_hash::FxHashMap;
use tsrs_ast::SourceFile;
use tsrs_vfs::FS;

use super::api::FileSystem;
use super::helpers::{
    absolute_from_source_file, dirname, is_file_system_configured, relative, resolve,
    to_relative_import,
};
use super::types::{
    AbsoluteFsPath, PathSegment, PathStyle, posix_dirname, posix_is_rooted, posix_relative,
    posix_resolve, strip_extension,
};

/// A path relative to the logical root of a TypeScript project (one of the project's `rootDirs`),
/// always formatted in POSIX form starting with `/` and without a `.ts`/`.d.ts`/`.tsx`/`.js` extension.
///
/// Mirrors Angular's `LogicalProjectPath = BrandedPath<'LogicalProjectPath'>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct LogicalProjectPath(String);

impl LogicalProjectPath {
    #[inline]
    pub fn new_unchecked(path: impl Into<String>) -> Self {
        Self(path.into())
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[inline]
    pub fn into_string(self) -> String {
        self.0
    }

    /// Computes a relative module specifier between two [`LogicalProjectPath`]s (`from` importing `to`).
    ///
    /// Mirrors `LogicalProjectPath.relativePathBetween(from, to)` in `logical.ts`.
    pub fn relative_path_between(from: &Self, to: &Self) -> PathSegment {
        if is_file_system_configured() {
            let from_dir = dirname(&resolve(from.as_str(), &[]));
            let to_abs = resolve(to.as_str(), &[]);
            let rel = relative(from_dir.as_str(), to_abs.as_str());
            return to_relative_import(&rel).into_path_segment_lossy();
        }

        let from_dir = posix_dirname(posix_resolve("/", &[from.as_str()]).as_str());
        let to_abs = posix_resolve("/", &[to.as_str()]);
        let rel = posix_relative(&from_dir, to_abs.as_str());
        let s = rel.as_str();
        if !posix_is_rooted(s) && !s.starts_with("..") {
            PathSegment::new_unchecked(format!("./{s}"))
        } else {
            rel.into_path_segment_lossy()
        }
    }
}

impl Deref for LogicalProjectPath {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for LogicalProjectPath {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for LogicalProjectPath {
    #[inline]
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LogicalProjectPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartialEq<str> for LogicalProjectPath {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for LogicalProjectPath {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

/// Trait abstracting `Pick<ts.CompilerHost, 'getCanonicalFileName'>` for [`LogicalFileSystem`].
pub trait CanonicalFileNameProvider {
    fn get_canonical_file_name(&self, file_name: &str) -> String;
}

impl CanonicalFileNameProvider for bool {
    fn get_canonical_file_name(&self, file_name: &str) -> String {
        if *self {
            file_name.to_string()
        } else {
            file_name.to_lowercase()
        }
    }
}

impl CanonicalFileNameProvider for dyn FileSystem + '_ {
    fn get_canonical_file_name(&self, file_name: &str) -> String {
        if self.is_case_sensitive() {
            file_name.to_string()
        } else {
            file_name.to_lowercase()
        }
    }
}

impl CanonicalFileNameProvider for Arc<dyn FileSystem> {
    fn get_canonical_file_name(&self, file_name: &str) -> String {
        if self.is_case_sensitive() {
            file_name.to_string()
        } else {
            file_name.to_lowercase()
        }
    }
}

impl CanonicalFileNameProvider for dyn FS + '_ {
    fn get_canonical_file_name(&self, file_name: &str) -> String {
        if self.use_case_sensitive_file_names() {
            file_name.to_string()
        } else {
            file_name.to_lowercase()
        }
    }
}

/// Translates physical [`AbsoluteFsPath`]s into [`LogicalProjectPath`]s based on TypeScript `rootDirs`.
///
/// Mirrors Angular's `LogicalFileSystem`.
pub struct LogicalFileSystem {
    root_dirs: Vec<AbsoluteFsPath>,
    canonical_root_dirs: Vec<AbsoluteFsPath>,
    is_case_sensitive: bool,
    cache: RwLock<FxHashMap<AbsoluteFsPath, Option<LogicalProjectPath>>>,
}

impl LogicalFileSystem {
    pub fn new(root_dirs: Vec<AbsoluteFsPath>, host: &impl CanonicalFileNameProvider) -> Self {
        let is_case_sensitive = host.get_canonical_file_name("AbC") == "AbC";
        let mut sorted_roots: Vec<AbsoluteFsPath> = root_dirs
            .into_iter()
            .map(|dir| trim_non_root_trailing_slash(&dir))
            .collect();
        // Sort longest rootDir first so nested rootDirs match the most specific root first.
        sorted_roots.sort_by_key(|b| std::cmp::Reverse(b.as_str().len()));

        let canonical_root_dirs = sorted_roots
            .iter()
            .map(|dir| AbsoluteFsPath::new_unchecked(host.get_canonical_file_name(dir.as_str())))
            .collect();

        Self {
            root_dirs: sorted_roots,
            canonical_root_dirs,
            is_case_sensitive,
            cache: RwLock::new(FxHashMap::default()),
        }
    }

    pub fn with_case_sensitivity(root_dirs: Vec<AbsoluteFsPath>, is_case_sensitive: bool) -> Self {
        Self::new(root_dirs, &is_case_sensitive)
    }

    /// Computes the logical project path of a `tsrs_ast::SourceFile`.
    pub fn logical_path_of_sf(&self, sf: &SourceFile) -> Option<LogicalProjectPath> {
        let physical = if is_file_system_configured() {
            absolute_from_source_file(sf)
        } else {
            AbsoluteFsPath::new_unchecked(sf.file_name())
        };
        self.logical_path_of_file(&physical)
    }

    /// Computes the logical project path of `physical_file`, or `None` if it is outside `rootDirs`
    /// or inside a nested `/node_modules/` directory.
    pub fn logical_path_of_file(&self, physical_file: &AbsoluteFsPath) -> Option<LogicalProjectPath> {
        if let Some(cached) = self
            .cache
            .read()
            .expect("LogicalFileSystem cache lock poisoned")
            .get(physical_file)
            .cloned()
        {
            return cached;
        }

        let canonical_file = if self.is_case_sensitive {
            physical_file.clone()
        } else {
            AbsoluteFsPath::new_unchecked(physical_file.as_str().to_lowercase())
        };

        let mut logical_file: Option<LogicalProjectPath> = None;
        for (root_dir, canonical_root_dir) in
            self.root_dirs.iter().zip(self.canonical_root_dirs.iter())
        {
            if is_within_base_path(canonical_root_dir, &canonical_file, self.is_case_sensitive) {
                let candidate = Self::create_logical_project_path(physical_file, root_dir);
                if candidate.as_str().contains("/node_modules/") {
                    logical_file = None;
                } else {
                    logical_file = Some(candidate);
                    break;
                }
            }
        }

        self.cache
            .write()
            .expect("LogicalFileSystem cache lock poisoned")
            .insert(physical_file.clone(), logical_file.clone());
        logical_file
    }

    fn create_logical_project_path(
        file: &AbsoluteFsPath,
        root_dir: &AbsoluteFsPath,
    ) -> LogicalProjectPath {
        let prefix_len = root_dir.as_str().len();
        let slice = if file.as_str().len() >= prefix_len
            && file.as_str().is_char_boundary(prefix_len)
        {
            &file.as_str()[prefix_len..]
        } else {
            let root_chars = root_dir.as_str().chars().count();
            let byte_idx = file
                .as_str()
                .char_indices()
                .nth(root_chars)
                .map_or(file.as_str().len(), |(idx, _)| idx);
            &file.as_str()[byte_idx..]
        };
        let stripped = strip_extension(slice);
        if stripped.starts_with('/') {
            LogicalProjectPath::new_unchecked(stripped)
        } else {
            LogicalProjectPath::new_unchecked(format!("/{stripped}"))
        }
    }
}

fn trim_non_root_trailing_slash(path: &AbsoluteFsPath) -> AbsoluteFsPath {
    if path.is_root() {
        return path.clone();
    }
    let trimmed = path.as_str().trim_end_matches('/');
    if trimmed.is_empty() {
        AbsoluteFsPath::new_unchecked("/")
    } else {
        AbsoluteFsPath::new_unchecked(trimmed)
    }
}

fn is_within_base_path(
    base: &AbsoluteFsPath,
    path: &AbsoluteFsPath,
    case_sensitive: bool,
) -> bool {
    let style = PathStyle::detect(base.as_str());
    let rel = style.relative(base.as_str(), path.as_str(), case_sensitive);
    let s = rel.as_str();
    !style.is_rooted(s) && !s.starts_with("..")
}
