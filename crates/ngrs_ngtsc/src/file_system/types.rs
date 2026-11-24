//! Branded path types, file statistics, errors, and platform path manipulation helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/file_system/src/types.ts` and `util.ts`.

use std::borrow::Borrow;
use std::fmt;
use std::ops::Deref;
use std::path::Path;

/// Error returned by [`crate::file_system::FileSystem`] operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileSystemError {
    #[error("ENOENT: {message} (path: {path})")]
    NotFound { path: String, message: String },

    #[error("EEXIST: {message} (path: {path})")]
    AlreadyExists { path: String, message: String },

    #[error("EISDIR: {message} (path: {path})")]
    IsDirectory { path: String, message: String },

    #[error("ENOTDIR: {message} (path: {path})")]
    NotDirectory { path: String, message: String },

    #[error("EACCES: {message} (path: {path})")]
    PermissionDenied { path: String, message: String },

    #[error("Invalid path: {0}")]
    InvalidPath(String),

    #[error(
        "FileSystem has not been configured. Please call `set_file_system()` before calling this method."
    )]
    Unconfigured,

    #[error("IO error on {path}: {message}")]
    Io { path: String, message: String },
}

impl FileSystemError {
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::NotFound { .. })
    }

    pub fn from_io_error(path: impl Into<String>, err: &std::io::Error) -> Self {
        let path = path.into();
        let message = err.to_string();
        match err.kind() {
            std::io::ErrorKind::NotFound => Self::NotFound { path, message },
            std::io::ErrorKind::AlreadyExists => Self::AlreadyExists { path, message },
            std::io::ErrorKind::PermissionDenied => Self::PermissionDenied { path, message },
            std::io::ErrorKind::IsADirectory => Self::IsDirectory { path, message },
            std::io::ErrorKind::NotADirectory => Self::NotDirectory { path, message },
            _ => Self::Io { path, message },
        }
    }
}

/// Result alias for [`FileSystemError`].
pub type FsResult<T> = Result<T, FileSystemError>;

/// A fully qualified path in the file system, normalized with forward slashes (`/`).
///
/// Mirrors Angular's `AbsoluteFsPath = BrandedPath<'AbsoluteFsPath'>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct AbsoluteFsPath(String);

impl AbsoluteFsPath {
    /// Creates an `AbsoluteFsPath` normalizing backslashes to `/` without checking rootedness.
    #[inline]
    pub fn new_unchecked(path: impl Into<String>) -> Self {
        let raw = path.into();
        if raw.contains('\\') {
            Self(normalize_separators(&raw))
        } else {
            Self(raw)
        }
    }

    /// Creates an `AbsoluteFsPath` after verifying the path is rooted under POSIX or Windows rules.
    pub fn try_new(path: &str) -> FsResult<Self> {
        let normalized = normalize_separators(path);
        if !is_any_rooted(&normalized) {
            return Err(FileSystemError::InvalidPath(format!(
                "Internal Error: absolute_from({path}): path is not absolute"
            )));
        }
        Ok(Self(normalized))
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[inline]
    pub fn into_string(self) -> String {
        self.0
    }

    /// Returns true if this path is a filesystem root (`/` or `C:/`).
    pub fn is_root(&self) -> bool {
        let style = PathStyle::detect(&self.0);
        style.dirname(&self.0) == self.0
    }

    /// Computes parent directory preserving path style.
    #[must_use]
    pub fn dirname(&self) -> Self {
        let style = PathStyle::detect(&self.0);
        Self(style.dirname(&self.0))
    }

    /// Extracts the final path segment, optionally stripping `extension`.
    pub fn basename(&self, extension: Option<&str>) -> PathSegment {
        let style = PathStyle::detect(&self.0);
        style.basename(&self.0, extension)
    }

    /// Extracts the file extension (including leading `.`), or `""` if none.
    pub fn extname(&self) -> String {
        extname(&self.0)
    }

    /// Joins relative segments onto this absolute path.
    #[must_use]
    pub fn join(&self, paths: &[&str]) -> Self {
        let style = PathStyle::detect(&self.0);
        Self(style.join(&self.0, paths))
    }
}

impl Deref for AbsoluteFsPath {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for AbsoluteFsPath {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl AsRef<Path> for AbsoluteFsPath {
    #[inline]
    fn as_ref(&self) -> &Path {
        Path::new(&self.0)
    }
}

impl Borrow<str> for AbsoluteFsPath {
    #[inline]
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AbsoluteFsPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<AbsoluteFsPath> for String {
    fn from(path: AbsoluteFsPath) -> Self {
        path.0
    }
}

impl PartialEq<str> for AbsoluteFsPath {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for AbsoluteFsPath {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for AbsoluteFsPath {
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}

/// A path that is relative to another (unspecified) root, normalized with forward slashes (`/`).
///
/// Mirrors Angular's `PathSegment = BrandedPath<'PathSegment'>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PathSegment(String);

impl PathSegment {
    /// Creates a `PathSegment` normalizing backslashes to `/` without checking rootedness.
    #[inline]
    pub fn new_unchecked(segment: impl Into<String>) -> Self {
        let raw = segment.into();
        if raw.contains('\\') {
            Self(normalize_separators(&raw))
        } else {
            Self(raw)
        }
    }

    /// Creates a `PathSegment` after verifying it is not rooted.
    pub fn try_new(path: &str) -> FsResult<Self> {
        let normalized = normalize_separators(path);
        if is_any_rooted(&normalized) {
            return Err(FileSystemError::InvalidPath(format!(
                "Internal Error: relative_from({path}): path is not relative"
            )));
        }
        Ok(Self(normalized))
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[inline]
    pub fn into_string(self) -> String {
        self.0
    }

    #[must_use]
    pub fn dirname(&self) -> Self {
        Self(posix_dirname(&self.0))
    }

    #[must_use]
    pub fn basename(&self, extension: Option<&str>) -> Self {
        posix_basename(&self.0, extension)
    }

    pub fn extname(&self) -> String {
        extname(&self.0)
    }

    #[must_use]
    pub fn join(&self, paths: &[&str]) -> Self {
        Self(posix_join(&self.0, paths))
    }
}

impl Deref for PathSegment {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for PathSegment {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for PathSegment {
    #[inline]
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PathSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<PathSegment> for String {
    fn from(seg: PathSegment) -> Self {
        seg.0
    }
}

impl PartialEq<str> for PathSegment {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for PathSegment {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for PathSegment {
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}

/// Result of computing a relative path (`PathSegment | AbsoluteFsPath` in Angular).
///
/// On multi-root file systems such as Windows, `relative("C:/a/b", "D:/a/c")` yields an
/// [`AbsoluteFsPath`] (`"D:/a/c"`), whereas same-tree paths yield a [`PathSegment`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RelativePath {
    Segment(PathSegment),
    Absolute(AbsoluteFsPath),
}

impl RelativePath {
    #[inline]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Segment(s) => s.as_str(),
            Self::Absolute(a) => a.as_str(),
        }
    }

    pub fn into_string(self) -> String {
        match self {
            Self::Segment(s) => s.into_string(),
            Self::Absolute(a) => a.into_string(),
        }
    }

    pub fn as_segment(&self) -> Option<&PathSegment> {
        match self {
            Self::Segment(s) => Some(s),
            Self::Absolute(_) => None,
        }
    }

    pub fn into_path_segment_lossy(self) -> PathSegment {
        match self {
            Self::Segment(s) => s,
            Self::Absolute(a) => PathSegment::new_unchecked(a.into_string()),
        }
    }
}

impl Deref for RelativePath {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for RelativePath {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for RelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<str> for RelativePath {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for RelativePath {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<PathSegment> for RelativePath {
    fn eq(&self, other: &PathSegment) -> bool {
        self.as_str() == other.as_str()
    }
}

impl PartialEq<AbsoluteFsPath> for RelativePath {
    fn eq(&self, other: &AbsoluteFsPath) -> bool {
        self.as_str() == other.as_str()
    }
}

/// Trait representing Angular's `PathString = string | AbsoluteFsPath | PathSegment`,
/// enabling path helpers like `dirname`, `join`, and `strip_extension` to preserve the caller's
/// branded path type.
pub trait PathString {
    type Owned;

    fn as_path_str(&self) -> &str;
    fn from_owned_string(s: String) -> Self::Owned;
}

impl PathString for AbsoluteFsPath {
    type Owned = AbsoluteFsPath;

    fn as_path_str(&self) -> &str {
        self.as_str()
    }

    fn from_owned_string(s: String) -> Self::Owned {
        AbsoluteFsPath::new_unchecked(s)
    }
}

impl PathString for PathSegment {
    type Owned = PathSegment;

    fn as_path_str(&self) -> &str {
        self.as_str()
    }

    fn from_owned_string(s: String) -> Self::Owned {
        PathSegment::new_unchecked(s)
    }
}

impl PathString for String {
    type Owned = String;

    fn as_path_str(&self) -> &str {
        self.as_str()
    }

    fn from_owned_string(s: String) -> Self::Owned {
        s
    }
}

impl PathString for str {
    type Owned = String;

    fn as_path_str(&self) -> &str {
        self
    }

    fn from_owned_string(s: String) -> Self::Owned {
        s
    }
}

impl<T: PathString + ?Sized> PathString for &T {
    type Owned = T::Owned;

    fn as_path_str(&self) -> &str {
        (**self).as_path_str()
    }

    fn from_owned_string(s: String) -> Self::Owned {
        T::from_owned_string(s)
    }
}

/// Information about an entry in the [`crate::file_system::FileSystem`] (analogous to Node's `fs.Stats`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileStats {
    is_file: bool,
    is_dir: bool,
    is_symlink: bool,
}

impl FileStats {
    pub const fn new(is_file: bool, is_dir: bool, is_symlink: bool) -> Self {
        Self {
            is_file,
            is_dir,
            is_symlink,
        }
    }

    pub const fn file() -> Self {
        Self::new(true, false, false)
    }

    pub const fn directory() -> Self {
        Self::new(false, true, false)
    }

    pub const fn symlink() -> Self {
        Self::new(false, false, true)
    }

    pub const fn is_file(&self) -> bool {
        self.is_file
    }

    pub const fn is_directory(&self) -> bool {
        self.is_dir
    }

    pub const fn is_symbolic_link(&self) -> bool {
        self.is_symlink
    }
}

/// Converts Windows-style backslashes (`\`) to POSIX forward slashes (`/`).
#[inline]
pub fn normalize_separators(path: &str) -> String {
    path.replace('\\', "/")
}

/// Removes a `.d.ts`, `.ts`, `.tsx`, or `.js` extension from a file path.
///
/// Mirrors `stripExtension` in `util.ts`.
pub fn strip_extension<T: PathString + ?Sized>(path: &T) -> T::Owned {
    let s = path.as_path_str();
    let stripped = if let Some(stem) = s.strip_suffix(".d.ts") {
        stem
    } else if let Some(stem) = s.strip_suffix(".ts") {
        stem
    } else if let Some(stem) = s.strip_suffix(".tsx") {
        stem
    } else if let Some(stem) = s.strip_suffix(".js") {
        stem
    } else {
        s
    };
    T::from_owned_string(stripped.to_string())
}

/// Extracts the extension of `path` (from the last `.` to the end of the basename), or `""`.
///
/// Matches Node's `path.extname`.
pub fn extname(path: &str) -> String {
    let norm = normalize_separators(path);
    let trimmed = norm.trim_end_matches('/');
    let base = trimmed.rsplit('/').next().unwrap_or("");
    if base.is_empty() || base == "." || base == ".." {
        return String::new();
    }
    match base.rfind('.') {
        // Leading dot with no subsequent dot (e.g. `.gitignore`) has no extension.
        Some(idx) if idx > 0 => base[idx..].to_string(),
        _ => String::new(),
    }
}

/// Path conventions used by a file system implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStyle {
    Posix,
    Windows,
}

impl PathStyle {
    /// Returns the host OS path style.
    pub const fn native() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Posix
        }
    }

    /// Detects path style from a path string (`C:/...` -> `Windows`, else `Posix`).
    pub fn detect(path: &str) -> Self {
        if parse_windows_drive(path).is_some() {
            Self::Windows
        } else {
            Self::Posix
        }
    }

    pub fn is_rooted(self, path: &str) -> bool {
        match self {
            Self::Posix => posix_is_rooted(path),
            Self::Windows => win32_is_rooted(path),
        }
    }

    pub fn normalize(self, path: &str) -> String {
        match self {
            Self::Posix => posix_normalize(path),
            Self::Windows => win32_normalize(path),
        }
    }

    pub fn resolve(self, cwd: &str, paths: &[&str]) -> AbsoluteFsPath {
        match self {
            Self::Posix => posix_resolve(cwd, paths),
            Self::Windows => win32_resolve(cwd, paths),
        }
    }

    pub fn dirname(self, path: &str) -> String {
        match self {
            Self::Posix => posix_dirname(path),
            Self::Windows => win32_dirname(path),
        }
    }

    pub fn join(self, base: &str, paths: &[&str]) -> String {
        match self {
            Self::Posix => posix_join(base, paths),
            Self::Windows => win32_join(base, paths),
        }
    }

    pub fn relative(self, from: &str, to: &str, case_sensitive: bool) -> RelativePath {
        match self {
            Self::Posix => posix_relative_with_case(from, to, case_sensitive),
            Self::Windows => win32_relative(from, to),
        }
    }

    pub fn basename(self, path: &str, extension: Option<&str>) -> PathSegment {
        match self {
            Self::Posix => posix_basename(path, extension),
            Self::Windows => win32_basename(path, extension),
        }
    }
}

/// Checks whether `path` is rooted under either POSIX (`/`) or Windows (`C:/`, `\`) rules,
/// or is a `bundled:///` virtual path.
pub fn is_any_rooted(path: &str) -> bool {
    posix_is_rooted(path) || win32_is_rooted(path) || path.starts_with("bundled:///")
}

// ============================================================================
// POSIX path helpers
// ============================================================================

/// Returns true if `path` starts with `/` (or `bundled:///`).
#[inline]
pub fn posix_is_rooted(path: &str) -> bool {
    path.starts_with('/') || path.starts_with("bundled:///")
}

/// Normalizes separators and strips a Windows drive prefix (`C:/foo` -> `/foo`),
/// matching Angular's `MockFileSystemPosix.normalize`.
pub fn posix_normalize(path: &str) -> String {
    let slash = normalize_separators(path);
    if let Some((_, rest)) = parse_windows_drive(&slash) {
        if rest.starts_with('/') {
            return rest.to_string();
        }
        return format!("/{rest}");
    }
    slash
}

/// Resolves `paths` against `cwd` using POSIX semantics.
pub fn posix_resolve(cwd: &str, paths: &[&str]) -> AbsoluteFsPath {
    if let Some(&last_bundled) = paths.iter().rev().find(|p| p.starts_with("bundled:///")) {
        return AbsoluteFsPath::new_unchecked(normalize_separators(last_bundled));
    }
    if paths.is_empty() && cwd.starts_with("bundled:///") {
        return AbsoluteFsPath::new_unchecked(normalize_separators(cwd));
    }

    let mut segments: Vec<String> = Vec::new();
    let base_norm = posix_normalize(cwd);
    push_resolved_segments(&mut segments, &base_norm, true);

    for raw in paths {
        if raw.is_empty() {
            continue;
        }
        let p = posix_normalize(raw);
        let rooted = p.starts_with('/');
        push_resolved_segments(&mut segments, &p, rooted);
    }

    if segments.is_empty() {
        AbsoluteFsPath::new_unchecked("/")
    } else {
        AbsoluteFsPath::new_unchecked(format!("/{}", segments.join("/")))
    }
}

/// Computes POSIX `dirname`.
pub fn posix_dirname(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    if let Some(rest) = path.strip_prefix("bundled:///") {
        let trimmed = rest.trim_end_matches('/');
        if trimmed.is_empty() {
            return "bundled:///".to_string();
        }
        return match trimmed.rfind('/') {
            Some(idx) => format!("bundled:///{}", &trimmed[..idx]),
            None => "bundled:///".to_string(),
        };
    }

    let norm = posix_normalize(path);
    let is_abs = norm.starts_with('/');
    let trimmed = norm.trim_end_matches('/');
    if trimmed.is_empty() {
        return if is_abs {
            "/".to_string()
        } else {
            ".".to_string()
        };
    }

    match trimmed.rfind('/') {
        Some(0) => "/".to_string(),
        Some(idx) => trimmed[..idx].to_string(),
        None => ".".to_string(),
    }
}

/// Joins path parts using POSIX semantics (`path.posix.join`).
pub fn posix_join(base: &str, paths: &[&str]) -> String {
    if let Some(rest) = base.strip_prefix("bundled:///") {
        let mut combined = rest.trim_end_matches('/').to_string();
        for p in paths {
            let p = normalize_separators(p);
            let p = p.trim_matches('/');
            if !p.is_empty() {
                if !combined.is_empty() {
                    combined.push('/');
                }
                combined.push_str(p);
            }
        }
        return format!("bundled:///{combined}");
    }

    let mut raw_parts: Vec<String> = Vec::with_capacity(1 + paths.len());
    if !base.is_empty() {
        raw_parts.push(posix_normalize(base));
    }
    for p in paths {
        if !p.is_empty() {
            raw_parts.push(posix_normalize(p));
        }
    }
    if raw_parts.is_empty() {
        return ".".to_string();
    }

    let joined = raw_parts.join("/");
    simplify_posix_path(&joined)
}

/// Computes POSIX `relative(from, to)`.
pub fn posix_relative(from: &str, to: &str) -> RelativePath {
    posix_relative_with_case(from, to, true)
}

/// Computes POSIX `relative(from, to)` with configurable case sensitivity for common prefix matching.
pub fn posix_relative_with_case(from: &str, to: &str, case_sensitive: bool) -> RelativePath {
    let from_abs = posix_resolve("/", &[from]);
    let to_abs = posix_resolve("/", &[to]);
    let from_parts: Vec<&str> = from_abs
        .as_str()
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let to_parts: Vec<&str> = to_abs
        .as_str()
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();

    let common = common_prefix_len(&from_parts, &to_parts, case_sensitive);
    let up_count = from_parts.len() - common;
    let mut rel_parts: Vec<&str> = vec![".."; up_count];
    rel_parts.extend_from_slice(&to_parts[common..]);
    RelativePath::Segment(PathSegment::new_unchecked(rel_parts.join("/")))
}

/// Computes POSIX `basename(path, extension)`.
pub fn posix_basename(path: &str, extension: Option<&str>) -> PathSegment {
    let norm = posix_normalize(path);
    let trimmed = norm.trim_end_matches('/');
    let base = trimmed.rsplit('/').next().unwrap_or("");
    let stripped = match extension {
        Some(ext) if !ext.is_empty() && base.ends_with(ext) => &base[..base.len() - ext.len()],
        _ => base,
    };
    PathSegment::new_unchecked(stripped)
}

// ============================================================================
// Windows path helpers (emitting forward-slash normalized paths like `C:/...`)
// ============================================================================

/// Returns `Some((drive_letter, remainder_after_colon))` if `path` starts with `X:`.
#[inline]
pub fn parse_windows_drive(path: &str) -> Option<(char, &str)> {
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some((bytes[0] as char, &path[2..]))
    } else {
        None
    }
}

/// Returns true if `path` is rooted under Windows conventions (`/`, `\`, `C:`, `C:/`, `C:\`).
pub fn win32_is_rooted(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    if path.starts_with("bundled:///") {
        return true;
    }
    let bytes = path.as_bytes();
    if bytes[0] == b'/' || bytes[0] == b'\\' {
        return true;
    }
    if let Some((_, rest)) = parse_windows_drive(path) {
        return rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\');
    }
    false
}

/// Normalizes a path for Windows: leading `/` or `\` becomes `C:/`, and `\` becomes `/`,
/// matching Angular's `MockFileSystemWindows.normalize`.
pub fn win32_normalize(path: &str) -> String {
    if path.starts_with("bundled:///") {
        return normalize_separators(path);
    }
    let slash = normalize_separators(path);
    if let Some(rest) = slash.strip_prefix('/') {
        return format!("C:/{rest}");
    }
    slash
}

/// Resolves `paths` against `cwd` using Windows semantics, returning a `/` normalized `AbsoluteFsPath`.
pub fn win32_resolve(cwd: &str, paths: &[&str]) -> AbsoluteFsPath {
    if let Some(&last_bundled) = paths.iter().rev().find(|p| p.starts_with("bundled:///")) {
        return AbsoluteFsPath::new_unchecked(normalize_separators(last_bundled));
    }
    if paths.is_empty() && cwd.starts_with("bundled:///") {
        return AbsoluteFsPath::new_unchecked(normalize_separators(cwd));
    }

    let cwd_norm = win32_normalize(cwd);
    let mut drive: char = parse_windows_drive(&cwd_norm).map_or('C', |(d, _)| d);
    let mut segments: Vec<String> = Vec::new();

    if let Some((_, rest)) = parse_windows_drive(&cwd_norm) {
        push_resolved_segments(&mut segments, rest, true);
    } else {
        push_resolved_segments(&mut segments, &cwd_norm, true);
    }

    for raw in paths {
        if raw.is_empty() {
            continue;
        }
        let slash = normalize_separators(raw);
        if let Some((d, rest)) = parse_windows_drive(&slash) {
            if rest.is_empty() || rest.starts_with('/') {
                drive = d;
                push_resolved_segments(&mut segments, rest, true);
            } else if d.eq_ignore_ascii_case(&drive) {
                push_resolved_segments(&mut segments, rest, false);
            } else {
                drive = d;
                push_resolved_segments(&mut segments, rest, true);
            }
        } else if slash.starts_with('/') {
            // Rooted on current drive (e.g. `/test` with cwd `C:/work` -> `C:/test`)
            push_resolved_segments(&mut segments, &slash, true);
        } else {
            push_resolved_segments(&mut segments, &slash, false);
        }
    }

    if segments.is_empty() {
        AbsoluteFsPath::new_unchecked(format!("{drive}:/"))
    } else {
        AbsoluteFsPath::new_unchecked(format!("{drive}:/{}", segments.join("/")))
    }
}

/// Computes Windows `dirname` normalized with `/`.
pub fn win32_dirname(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    if path.starts_with("bundled:///") {
        return posix_dirname(path);
    }
    let norm = win32_normalize(path);
    if let Some((drive, rest)) = parse_windows_drive(&norm) {
        let is_rooted = rest.starts_with('/');
        let trimmed = rest.trim_end_matches('/');
        if trimmed.is_empty() {
            return if is_rooted {
                format!("{drive}:/")
            } else {
                format!("{drive}:")
            };
        }
        return match trimmed.rfind('/') {
            Some(0) => format!("{drive}:/"),
            Some(idx) => format!("{drive}:{}", &trimmed[..idx]),
            None => {
                if is_rooted {
                    format!("{drive}:/")
                } else {
                    format!("{drive}:")
                }
            }
        };
    }
    posix_dirname(&norm)
}

/// Joins path segments using Windows semantics normalized with `/`.
pub fn win32_join(base: &str, paths: &[&str]) -> String {
    if base.starts_with("bundled:///") {
        return posix_join(base, paths);
    }
    let mut raw_parts: Vec<String> = Vec::with_capacity(1 + paths.len());
    if !base.is_empty() {
        raw_parts.push(normalize_separators(base));
    }
    for p in paths {
        if !p.is_empty() {
            raw_parts.push(normalize_separators(p));
        }
    }
    if raw_parts.is_empty() {
        return ".".to_string();
    }

    let first = &raw_parts[0];
    if let Some((drive, first_rest)) = parse_windows_drive(first) {
        let mut combined = first_rest.to_string();
        for part in &raw_parts[1..] {
            if !combined.ends_with('/') {
                combined.push('/');
            }
            combined.push_str(part);
        }
        let simplified = simplify_posix_path(&combined);
        if simplified == "/" {
            format!("{drive}:/")
        } else if simplified.starts_with('/') {
            format!("{drive}:{simplified}")
        } else if simplified == "." {
            format!("{drive}:.")
        } else {
            format!("{drive}:{simplified}")
        }
    } else {
        let joined = raw_parts.join("/");
        let simplified = simplify_posix_path(&joined);
        win32_normalize(&simplified)
    }
}

/// Computes Windows `relative(from, to)`.
///
/// If `from` and `to` are on different drives, returns `RelativePath::Absolute(to_resolved)`.
pub fn win32_relative(from: &str, to: &str) -> RelativePath {
    let from_abs = win32_resolve("C:/", &[from]);
    let to_abs = win32_resolve("C:/", &[to]);

    let (from_drive, from_rest) = parse_windows_drive(from_abs.as_str()).unwrap_or(('C', ""));
    let (to_drive, to_rest) = parse_windows_drive(to_abs.as_str()).unwrap_or(('C', ""));

    if !from_drive.eq_ignore_ascii_case(&to_drive) {
        return RelativePath::Absolute(to_abs);
    }

    let from_parts: Vec<&str> = from_rest.split('/').filter(|s| !s.is_empty()).collect();
    let to_parts: Vec<&str> = to_rest.split('/').filter(|s| !s.is_empty()).collect();

    let common = common_prefix_len(&from_parts, &to_parts, false);
    let up_count = from_parts.len() - common;
    let mut rel_parts: Vec<&str> = vec![".."; up_count];
    rel_parts.extend_from_slice(&to_parts[common..]);
    RelativePath::Segment(PathSegment::new_unchecked(rel_parts.join("/")))
}

/// Computes Windows `basename(path, extension)`.
pub fn win32_basename(path: &str, extension: Option<&str>) -> PathSegment {
    let slash = normalize_separators(path);
    let without_drive = match parse_windows_drive(&slash) {
        Some((_, rest)) => rest,
        None => slash.as_str(),
    };
    posix_basename(without_drive, extension)
}

// ============================================================================
// Internal segment helpers
// ============================================================================

fn push_resolved_segments(segments: &mut Vec<String>, path: &str, reset: bool) {
    if reset {
        segments.clear();
    }
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other.to_string()),
        }
    }
}

fn simplify_posix_path(path: &str) -> String {
    let is_abs = path.starts_with('/');
    let mut stack: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if let Some(&last) = stack.last() {
                    if last != ".." {
                        stack.pop();
                    } else if !is_abs {
                        stack.push("..");
                    }
                } else if !is_abs {
                    stack.push("..");
                }
            }
            other => stack.push(other),
        }
    }
    if is_abs {
        if stack.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", stack.join("/"))
        }
    } else if stack.is_empty() {
        ".".to_string()
    } else {
        stack.join("/")
    }
}

fn common_prefix_len(a: &[&str], b: &[&str], case_sensitive: bool) -> usize {
    let mut idx = 0;
    let max = a.len().min(b.len());
    while idx < max {
        let eq = if case_sensitive {
            a[idx] == b[idx]
        } else {
            a[idx].to_lowercase() == b[idx].to_lowercase()
        };
        if !eq {
            break;
        }
        idx += 1;
    }
    idx
}
