//! Component resource resolution, preloading, preprocessing, and caching.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/resource/src/loader.ts` and resource host interfaces
//! from `@angular/compiler-cli/src/ngtsc/core/api/src/interfaces.ts`.

use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, RwLock};

use ngrs_compiler::resource_loader::{ResourceLoader, ResourceLoaderError};
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_core::CompilerOptions;
use tsrs_core::tspath::{
    ComparePathsOptions, EncodedRootLength, get_canonical_file_name, get_directory_path,
    get_encoded_root_length, get_relative_path_from_directory, normalize_slashes, resolve_path,
};

const CSS_PREPROCESSOR_EXTENSIONS: &[&str] = &[".scss", ".sass", ".less", ".styl"];

/// Kind of external or inline component resource (`template` or `style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComponentResourceType {
    Template,
    Style,
}

impl ComponentResourceType {
    /// Lowercase string representation (`"template"` or `"style"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Style => "style",
        }
    }
}

impl fmt::Display for ComponentResourceType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when parsing an unknown [`ComponentResourceType`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Unknown component resource type: `{0}`")]
pub struct UnknownComponentResourceTypeError(pub String);

impl FromStr for ComponentResourceType {
    type Err = UnknownComponentResourceTypeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "template" => Ok(Self::Template),
            "style" => Ok(Self::Style),
            _ => Err(UnknownComponentResourceTypeError(s.to_owned())),
        }
    }
}

/// Context passed to [`AdapterResourceLoader::preload`] and
/// [`AdapterResourceLoader::preprocess_inline`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceLoaderContext {
    pub resource_type: ComponentResourceType,
    pub containing_file: String,
    pub order: Option<usize>,
    pub class_name: String,
}

impl ResourceLoaderContext {
    /// Creates a new [`ResourceLoaderContext`].
    pub fn new(
        resource_type: ComponentResourceType,
        containing_file: impl Into<String>,
        class_name: impl Into<String>,
    ) -> Self {
        Self {
            resource_type,
            containing_file: containing_file.into(),
            order: None,
            class_name: class_name.into(),
        }
    }

    /// Sets the style declaration order for HMR/inline styles.
    #[must_use]
    pub fn with_order(mut self, order: usize) -> Self {
        self.order = Some(order);
        self
    }
}

/// Context passed to [`ResourceHost::transform_resource`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceHostContext {
    pub resource_type: ComponentResourceType,
    pub resource_file: Option<String>,
    pub containing_file: String,
    pub order: Option<usize>,
    pub class_name: String,
}

/// Result of [`ResourceHost::transform_resource`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransformResourceResult {
    pub content: String,
}

impl TransformResourceResult {
    /// Creates a new [`TransformResourceResult`].
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

/// Host abstraction capable of resolving, reading, tracking, and transforming Angular component
/// resources (HTML templates, CSS/Sass stylesheets, etc.).
///
/// Mirrors `ResourceHost` and the resource-related subset of `NgCompilerAdapter` in
/// `@angular/compiler-cli`.
pub trait ResourceHost {
    /// Reads the resource at `file_name`.
    fn read_resource(&self, file_name: &str) -> Result<String, String>;

    /// Transforms an inline or external style resource. Returns `Ok(None)` when no transformation
    /// applies.
    fn transform_resource(
        &self,
        _data: &str,
        _context: &ResourceHostContext,
    ) -> Result<Option<TransformResourceResult>, String> {
        Ok(None)
    }

    /// Returns the set of modified resource file paths in an incremental build, or `None` for a
    /// full build.
    fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
        None
    }

    /// Whether this host supports preloading external resources via [`ResourceHost::read_resource`].
    fn can_preload(&self) -> bool {
        true
    }

    /// Whether this host supports transforming style resources via [`ResourceHost::transform_resource`].
    fn can_transform_resource(&self) -> bool {
        false
    }

    /// Checks whether `file_name` exists on disk / in the virtual file system.
    fn file_exists(&self, file_name: &str) -> bool;

    /// Checks whether `directory_name` exists. Defaults to `true` (matching TypeScript's fallback
    /// module resolution host).
    fn directory_exists(&self, _directory_name: &str) -> bool {
        true
    }

    /// Reads a plain file (used as fallback when [`ResourceHost::can_preload`] is `false`).
    fn read_file(&self, file_name: &str) -> Option<String> {
        self.read_resource(file_name).ok()
    }

    /// Current working directory used for resolving relative `rootDirs` or `baseUrl`.
    fn get_current_directory(&self) -> String {
        "/".to_owned()
    }

    /// Resolved project `rootDirs` used when resolving `/`-rooted or virtual-tree resources.
    fn root_dirs(&self) -> &[String] {
        &[]
    }

    /// Whether file name comparisons on this host are case-sensitive.
    fn use_case_sensitive_file_names(&self) -> bool {
        true
    }

    /// Optional host-specific override mapping a resource URL in `containing_file_path` to a
    /// resolved file path, receiving `fallback_resolve` as a fallback callback.
    fn resource_name_to_file_name(
        &self,
        resource_name: &str,
        containing_file_path: &str,
        fallback_resolve: &dyn Fn(&str, &str) -> Option<String>,
    ) -> Option<String> {
        fallback_resolve(resource_name, containing_file_path)
    }
}

impl<H: ResourceHost + ?Sized> ResourceHost for &H {
    fn read_resource(&self, file_name: &str) -> Result<String, String> {
        (**self).read_resource(file_name)
    }
    fn transform_resource(
        &self,
        data: &str,
        context: &ResourceHostContext,
    ) -> Result<Option<TransformResourceResult>, String> {
        (**self).transform_resource(data, context)
    }
    fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
        (**self).get_modified_resource_files()
    }
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_transform_resource(&self) -> bool {
        (**self).can_transform_resource()
    }
    fn file_exists(&self, file_name: &str) -> bool {
        (**self).file_exists(file_name)
    }
    fn directory_exists(&self, directory_name: &str) -> bool {
        (**self).directory_exists(directory_name)
    }
    fn read_file(&self, file_name: &str) -> Option<String> {
        (**self).read_file(file_name)
    }
    fn get_current_directory(&self) -> String {
        (**self).get_current_directory()
    }
    fn root_dirs(&self) -> &[String] {
        (**self).root_dirs()
    }
    fn use_case_sensitive_file_names(&self) -> bool {
        (**self).use_case_sensitive_file_names()
    }
    fn resource_name_to_file_name(
        &self,
        resource_name: &str,
        containing_file_path: &str,
        fallback_resolve: &dyn Fn(&str, &str) -> Option<String>,
    ) -> Option<String> {
        (**self).resource_name_to_file_name(resource_name, containing_file_path, fallback_resolve)
    }
}

impl<H: ResourceHost + ?Sized> ResourceHost for Box<H> {
    fn read_resource(&self, file_name: &str) -> Result<String, String> {
        (**self).read_resource(file_name)
    }
    fn transform_resource(
        &self,
        data: &str,
        context: &ResourceHostContext,
    ) -> Result<Option<TransformResourceResult>, String> {
        (**self).transform_resource(data, context)
    }
    fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
        (**self).get_modified_resource_files()
    }
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_transform_resource(&self) -> bool {
        (**self).can_transform_resource()
    }
    fn file_exists(&self, file_name: &str) -> bool {
        (**self).file_exists(file_name)
    }
    fn directory_exists(&self, directory_name: &str) -> bool {
        (**self).directory_exists(directory_name)
    }
    fn read_file(&self, file_name: &str) -> Option<String> {
        (**self).read_file(file_name)
    }
    fn get_current_directory(&self) -> String {
        (**self).get_current_directory()
    }
    fn root_dirs(&self) -> &[String] {
        (**self).root_dirs()
    }
    fn use_case_sensitive_file_names(&self) -> bool {
        (**self).use_case_sensitive_file_names()
    }
    fn resource_name_to_file_name(
        &self,
        resource_name: &str,
        containing_file_path: &str,
        fallback_resolve: &dyn Fn(&str, &str) -> Option<String>,
    ) -> Option<String> {
        (**self).resource_name_to_file_name(resource_name, containing_file_path, fallback_resolve)
    }
}

impl<H: ResourceHost + ?Sized> ResourceHost for Arc<H> {
    fn read_resource(&self, file_name: &str) -> Result<String, String> {
        (**self).read_resource(file_name)
    }
    fn transform_resource(
        &self,
        data: &str,
        context: &ResourceHostContext,
    ) -> Result<Option<TransformResourceResult>, String> {
        (**self).transform_resource(data, context)
    }
    fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
        (**self).get_modified_resource_files()
    }
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_transform_resource(&self) -> bool {
        (**self).can_transform_resource()
    }
    fn file_exists(&self, file_name: &str) -> bool {
        (**self).file_exists(file_name)
    }
    fn directory_exists(&self, directory_name: &str) -> bool {
        (**self).directory_exists(directory_name)
    }
    fn read_file(&self, file_name: &str) -> Option<String> {
        (**self).read_file(file_name)
    }
    fn get_current_directory(&self) -> String {
        (**self).get_current_directory()
    }
    fn root_dirs(&self) -> &[String] {
        (**self).root_dirs()
    }
    fn use_case_sensitive_file_names(&self) -> bool {
        (**self).use_case_sensitive_file_names()
    }
    fn resource_name_to_file_name(
        &self,
        resource_name: &str,
        containing_file_path: &str,
        fallback_resolve: &dyn Fn(&str, &str) -> Option<String>,
    ) -> Option<String> {
        (**self).resource_name_to_file_name(resource_name, containing_file_path, fallback_resolve)
    }
}

/// Resource loader delegating to a [`ResourceHost`] with URL resolution, preloading, style
/// transformation, and caching. Implements [`ngrs_compiler::resource_loader::ResourceLoader`].
///
/// Mirrors `AdapterResourceLoader` in `@angular/compiler-cli/src/ngtsc/resource/src/loader.ts`.
pub struct AdapterResourceLoader<H> {
    host: H,
    options: CompilerOptions,
    cache: RwLock<FxHashMap<String, String>>,
}

impl<H: fmt::Debug> fmt::Debug for AdapterResourceLoader<H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdapterResourceLoader")
            .field("host", &self.host)
            .field("cached_entries", &self.cache.read().unwrap().len())
            .finish_non_exhaustive()
    }
}

impl<H: ResourceHost> AdapterResourceLoader<H> {
    /// Creates a new [`AdapterResourceLoader`] backed by `host` and `options`.
    pub fn new(host: H, options: CompilerOptions) -> Self {
        Self {
            host,
            options,
            cache: RwLock::new(FxHashMap::default()),
        }
    }

    /// Creates a new [`AdapterResourceLoader`] with default [`CompilerOptions`].
    pub fn with_default_options(host: H) -> Self {
        Self::new(host, CompilerOptions::default())
    }

    /// Borrows the underlying [`ResourceHost`].
    pub fn host(&self) -> &H {
        &self.host
    }

    /// Borrows the TypeScript [`CompilerOptions`].
    pub fn options(&self) -> &CompilerOptions {
        &self.options
    }

    /// Whether this loader supports preloading external resources.
    pub fn can_preload(&self) -> bool {
        self.host.can_preload()
    }

    /// Whether this loader supports preprocessing/transforming resources.
    pub fn can_preprocess(&self) -> bool {
        self.host.can_transform_resource()
    }

    /// Returns `true` if `resolved_url` is currently stored in the cache.
    pub fn is_cached(&self, resolved_url: &str) -> bool {
        self.cache.read().unwrap().contains_key(resolved_url)
    }

    /// Resolves `url` relative to `from_file` (respecting `ResourceHost::resource_name_to_file_name`,
    /// `rootDirs`, relative module lookup locations, and `.scss`/`.sass`/`.less`/`.styl` -> `.css`
    /// fallback).
    pub fn resolve(&self, url: &str, from_file: &str) -> Result<String, ResourceLoaderError> {
        let resolved = self
            .host
            .resource_name_to_file_name(url, from_file, &|u, f| self.fallback_resolve(u, f));
        resolved.ok_or_else(|| {
            ResourceLoaderError::new(
                url,
                format!("HostResourceResolver: could not resolve {url} in context of {from_file}"),
            )
        })
    }

    /// Preloads `resolved_url` (applying [`ResourceHost::transform_resource`] for style resources)
    /// and caches the result for subsequent [`AdapterResourceLoader::load`] / [`ResourceLoader::get`]
    /// calls.
    ///
    /// Returns `Ok(false)` if `resolved_url` was already cached, or `Ok(true)` if newly loaded.
    pub fn preload(
        &self,
        resolved_url: &str,
        context: &ResourceLoaderContext,
    ) -> Result<bool, ResourceLoaderError> {
        if !self.can_preload() {
            return Err(ResourceLoaderError::new(
                resolved_url,
                "HostResourceLoader: the CompilerHost provided does not support pre-loading resources.",
            ));
        }

        if self.is_cached(resolved_url) {
            return Ok(false);
        }

        let mut content = self
            .host
            .read_resource(resolved_url)
            .map_err(|msg| ResourceLoaderError::new(resolved_url, msg))?;

        if self.can_preprocess() && context.resource_type == ComponentResourceType::Style {
            let host_ctx = ResourceHostContext {
                resource_type: ComponentResourceType::Style,
                resource_file: Some(resolved_url.to_owned()),
                containing_file: context.containing_file.clone(),
                order: None,
                class_name: context.class_name.clone(),
            };
            if let Some(transformed) = self
                .host
                .transform_resource(&content, &host_ctx)
                .map_err(|msg| ResourceLoaderError::new(resolved_url, msg))?
            {
                content = transformed.content;
            }
        }

        self.cache
            .write()
            .unwrap()
            .insert(resolved_url.to_owned(), content);
        Ok(true)
    }

    /// Preprocesses an inline resource (e.g. inline component style). If transformation is not
    /// enabled or `context.resource_type` is not [`ComponentResourceType::Style`], returns `data`
    /// unchanged.
    pub fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, ResourceLoaderError> {
        if !self.can_preprocess() || context.resource_type != ComponentResourceType::Style {
            return Ok(data.to_owned());
        }

        let host_ctx = ResourceHostContext {
            resource_type: ComponentResourceType::Style,
            resource_file: None,
            containing_file: context.containing_file.clone(),
            order: context.order,
            class_name: context.class_name.clone(),
        };

        match self
            .host
            .transform_resource(data, &host_ctx)
            .map_err(|msg| ResourceLoaderError::new(&context.containing_file, msg))?
        {
            Some(result) => Ok(result.content),
            None => Ok(data.to_owned()),
        }
    }

    /// Synchronously loads `resolved_url`, returning the cached value if previously preloaded or
    /// reading from the [`ResourceHost`] and caching the result.
    pub fn load(&self, resolved_url: &str) -> Result<String, ResourceLoaderError> {
        if let Some(cached) = self.cache.read().unwrap().get(resolved_url) {
            return Ok(cached.clone());
        }

        let content = if self.can_preload() {
            self.host
                .read_resource(resolved_url)
                .map_err(|msg| ResourceLoaderError::new(resolved_url, msg))?
        } else {
            self.host.read_file(resolved_url).ok_or_else(|| {
                ResourceLoaderError::new(resolved_url, "Resource file could not be read")
            })?
        };

        self.cache
            .write()
            .unwrap()
            .insert(resolved_url.to_owned(), content.clone());
        Ok(content)
    }

    /// Loads `resolved_url` without inserting into `self.cache` on a cache miss, avoiding an
    /// exclusive `RwLock::write()` lock and `String` clone during parallel one-shot analysis.
    pub fn load_ephemeral(&self, resolved_url: &str) -> Result<String, ResourceLoaderError> {
        {
            let guard = self.cache.read().unwrap();
            if !guard.is_empty()
                && let Some(cached) = guard.get(resolved_url)
            {
                return Ok(cached.clone());
            }
        }

        let mut content = if self.can_preload() {
            self.host
                .read_resource(resolved_url)
                .map_err(|msg| ResourceLoaderError::new(resolved_url, msg))?
        } else {
            self.host.read_file(resolved_url).ok_or_else(|| {
                ResourceLoaderError::new(resolved_url, "Resource file could not be read")
            })?
        };
        if self.can_preprocess()
            && std::path::Path::new(resolved_url).extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("css")
                    || ext.eq_ignore_ascii_case("scss")
                    || ext.eq_ignore_ascii_case("sass")
                    || ext.eq_ignore_ascii_case("less")
                    || ext.eq_ignore_ascii_case("styl")
            })
        {
            let host_ctx = ResourceHostContext {
                resource_type: ComponentResourceType::Style,
                resource_file: Some(resolved_url.to_owned()),
                containing_file: resolved_url.to_owned(),
                order: None,
                class_name: String::new(),
            };
            if let Some(transformed) = self
                .host
                .transform_resource(&content, &host_ctx)
                .map_err(|msg| ResourceLoaderError::new(resolved_url, msg))?
            {
                content = transformed.content;
            }
        }
        Ok(content)
    }

    /// Resolves and loads `url` relative to `from_file` in a single fused operation, avoiding an
    /// extra `stat` syscall on the common relative-path fast path when preprocessing is inactive.
    pub fn resolve_and_load(
        &self,
        url: &str,
        from_file: &str,
    ) -> Result<(String, String), ResourceLoaderError> {
        let single_root = self.host.root_dirs().len() <= 1
            && self.options.root_dirs.as_ref().is_none_or(|r| r.len() <= 1);
        if self.can_preload() && !self.can_preprocess() && single_root && !url.starts_with('/') {
            let normalized_url = normalize_slashes(url);
            let rel_url = if normalized_url.starts_with('.') {
                normalized_url
            } else {
                format!("./{normalized_url}")
            };
            let resolved_from = if from_file.starts_with('/') {
                normalize_slashes(from_file)
            } else {
                resolve_path(&self.host.get_current_directory(), &[from_file])
            };
            let from_dir = get_directory_path(&resolved_from);
            let primary = resolve_path(&from_dir, &[&rel_url]);
            if let Some(cached) = self.cache.read().unwrap().get(&primary) {
                return Ok((primary, cached.clone()));
            }
            if let Ok(content) = self.host.read_resource(&primary) {
                self.cache
                    .write()
                    .unwrap()
                    .insert(primary.clone(), content.clone());
                return Ok((primary, content));
            }
        }
        let resolved = self.resolve(url, from_file)?;
        let content = self.load(&resolved)?;
        Ok((resolved, content))
    }

    /// Resolves and loads `url` relative to `from_file` without inserting into `self.cache` on a
    /// cache miss, eliminating `RwLock::write()` contention and `String` clones across parallel
    /// worker threads in one-shot builds.
    pub fn resolve_and_load_ephemeral(
        &self,
        url: &str,
        from_file: &str,
    ) -> Result<(String, String), ResourceLoaderError> {
        let single_root = self.host.root_dirs().len() <= 1
            && self.options.root_dirs.as_ref().is_none_or(|r| r.len() <= 1);
        if self.can_preload() && !self.can_preprocess() && single_root && !url.starts_with('/') {
            let normalized_url = normalize_slashes(url);
            let rel_url = if normalized_url.starts_with('.') {
                normalized_url
            } else {
                format!("./{normalized_url}")
            };
            let resolved_from = if from_file.starts_with('/') {
                normalize_slashes(from_file)
            } else {
                resolve_path(&self.host.get_current_directory(), &[from_file])
            };
            let from_dir = get_directory_path(&resolved_from);
            let primary = resolve_path(&from_dir, &[&rel_url]);
            {
                let guard = self.cache.read().unwrap();
                if !guard.is_empty()
                    && let Some(cached) = guard.get(&primary)
                {
                    return Ok((primary, cached.clone()));
                }
            }
            if let Ok(content) = self.host.read_resource(&primary) {
                return Ok((primary, content));
            }
        }
        let resolved = self.resolve(url, from_file)?;
        let content = self.load_ephemeral(&resolved)?;
        Ok((resolved, content))
    }

    /// Invalidates the entire resource cache.
    pub fn invalidate(&self) {
        self.cache.write().unwrap().clear();
    }

    /// Batch-preloads `(url, containing_file)` resource pairs in parallel across the shared Rayon
    /// worker pool, avoiding duplicate `stat` syscalls when `can_preprocess()` is `false` and
    /// inserting all newly read files into the cache under a single write lock.
    pub fn preload_batch_parallel(&self, requests: &[(String, String)])
    where
        H: Sync,
    {
        use rayon::prelude::*;

        if requests.len() <= 1 || !self.can_preload() {
            return;
        }
        let can_preprocess = self.can_preprocess();
        let single_root = self.effective_root_dirs().len() <= 1;
        let cwd = self.host.get_current_directory();

        let newly_loaded: Vec<(String, String)> = crate::worker_pool().install(|| {
            requests
                .par_iter()
                .filter_map(|(url, containing_file)| {
                    if !can_preprocess && single_root && !url.starts_with('/') {
                        let normalized_url = normalize_slashes(url);
                        let rel_url = if normalized_url.starts_with('.') {
                            normalized_url
                        } else {
                            format!("./{normalized_url}")
                        };
                        let resolved_from = resolve_path(&cwd, &[containing_file]);
                        let from_dir = get_directory_path(&resolved_from);
                        let primary = resolve_path(&from_dir, &[&rel_url]);
                        if self.is_cached(&primary) {
                            return None;
                        }
                        if let Ok(content) = self.host.read_resource(&primary) {
                            return Some((primary, content));
                        }
                    }

                    let resolved = self.resolve(url, containing_file).ok()?;
                    if self.is_cached(&resolved) {
                        return None;
                    }
                    let mut content = self.host.read_resource(&resolved).ok()?;
                    if can_preprocess {
                        let is_style = std::path::Path::new(&resolved)
                            .extension()
                            .is_some_and(|ext| {
                                ext.eq_ignore_ascii_case("css")
                                    || ext.eq_ignore_ascii_case("scss")
                                    || ext.eq_ignore_ascii_case("sass")
                                    || ext.eq_ignore_ascii_case("less")
                                    || ext.eq_ignore_ascii_case("styl")
                            });
                        if is_style {
                            let host_ctx = ResourceHostContext {
                                resource_type: ComponentResourceType::Style,
                                resource_file: Some(resolved.clone()),
                                containing_file: containing_file.clone(),
                                order: None,
                                class_name: String::new(),
                            };
                            if let Ok(Some(transformed)) =
                                self.host.transform_resource(&content, &host_ctx)
                            {
                                content = transformed.content;
                            }
                        }
                    }
                    Some((resolved, content))
                })
                .collect()
        });

        if !newly_loaded.is_empty() {
            let mut cache = self.cache.write().unwrap();
            cache.reserve(newly_loaded.len());
            for (resolved, content) in newly_loaded {
                cache.insert(resolved, content);
            }
        }
    }

    /// Invalidates modified resources reported by [`ResourceHost::get_modified_resource_files`], or
    /// clears the entire cache when incremental modification tracking is unavailable.
    pub fn invalidate_modified(&self) {
        let mut cache = self.cache.write().unwrap();
        match self.host.get_modified_resource_files() {
            Some(modified) => {
                for path in modified {
                    cache.remove(&path);
                }
            }
            None => cache.clear(),
        }
    }

    fn effective_root_dirs(&self) -> Vec<String> {
        let host_roots = self.host.root_dirs();
        if !host_roots.is_empty() {
            return host_roots.to_vec();
        }
        let cwd = self.host.get_current_directory();
        let case_sensitive = self.host.use_case_sensitive_file_names();
        if let Some(root_dirs) = &self.options.root_dirs {
            return root_dirs
                .iter()
                .map(|dir| resolve_path(&cwd, &[&get_canonical_file_name(dir, case_sensitive)]))
                .collect();
        }
        if !self.options.root_dir.is_empty() {
            return vec![resolve_path(
                &cwd,
                &[&get_canonical_file_name(&self.options.root_dir, case_sensitive)],
            )];
        }
        vec![resolve_path(&cwd, &[])]
    }

    fn fallback_resolve(&self, url: &str, from_file: &str) -> Option<String> {
        let normalized_url = normalize_slashes(url);
        if !normalized_url.starts_with('/') {
            let rel_url = if normalized_url.starts_with('.') {
                normalized_url
            } else {
                format!("./{normalized_url}")
            };
            let resolved_from = if from_file.starts_with('/') {
                normalize_slashes(from_file)
            } else {
                resolve_path(&self.host.get_current_directory(), &[from_file])
            };
            let from_dir = get_directory_path(&resolved_from);
            let primary = resolve_path(&from_dir, &[&rel_url]);
            if self.is_cached(&primary) || self.host.file_exists(&primary) {
                return Some(primary);
            }
            if let Some(css_fallback) = replace_css_preprocessor_ext(&primary)
                && (self.is_cached(&css_fallback) || self.host.file_exists(&css_fallback))
            {
                return Some(css_fallback);
            }
            let single_root = self.host.root_dirs().len() <= 1
                && self.options.root_dirs.as_ref().is_none_or(|r| r.len() <= 1);
            if single_root {
                return None;
            }
            for candidate in self.get_resolved_candidate_locations(&rel_url, from_file) {
                if self.is_cached(&candidate) || self.host.file_exists(&candidate) {
                    return Some(candidate);
                }
                if let Some(css_fallback) = replace_css_preprocessor_ext(&candidate)
                    && (self.is_cached(&css_fallback) || self.host.file_exists(&css_fallback))
                {
                    return Some(css_fallback);
                }
            }
            return None;
        }

        for candidate in self.get_rooted_candidate_locations(&normalized_url) {
            if self.is_cached(&candidate) || self.host.file_exists(&candidate) {
                return Some(candidate);
            }
            if let Some(css_fallback) = replace_css_preprocessor_ext(&candidate)
                && (self.is_cached(&css_fallback) || self.host.file_exists(&css_fallback))
            {
                return Some(css_fallback);
            }
        }
        None
    }

    fn get_rooted_candidate_locations(&self, url: &str) -> Vec<String> {
        let segment = format!(".{url}");
        self.effective_root_dirs()
            .into_iter()
            .map(|root_dir| resolve_path(&root_dir, &[&segment]))
            .collect()
    }

    fn get_resolved_candidate_locations(&self, rel_url: &str, from_file: &str) -> Vec<String> {
        let cwd = self.host.get_current_directory();
        let resolved_from = resolve_path(&cwd, &[from_file]);
        let from_dir = get_directory_path(&resolved_from);

        let mut candidates = Vec::with_capacity(4);
        let primary = resolve_path(&from_dir, &[rel_url]);
        candidates.push(primary);

        // Mirror TypeScript's `tryLoadModuleUsingRootDirs`: if `from_file` resides inside one of
        // the configured `rootDirs`, probe sibling `rootDirs` at the same relative subpath.
        let root_dirs = self.effective_root_dirs();
        if root_dirs.len() > 1 {
            let compare_opts = ComparePathsOptions {
                use_case_sensitive_file_names: self.host.use_case_sensitive_file_names(),
                current_directory: cwd,
            };
            for root_dir in &root_dirs {
                if (get_encoded_root_length(root_dir) == EncodedRootLength::Relative)
                    != (get_encoded_root_length(&from_dir) == EncodedRootLength::Relative)
                {
                    continue;
                }
                let rel_dir =
                    get_relative_path_from_directory(root_dir, &from_dir, &compare_opts);
                if get_encoded_root_length(&rel_dir) == EncodedRootLength::Relative
                    && !rel_dir.starts_with("..")
                {
                    for other_root in &root_dirs {
                        let mapped_dir = if rel_dir.is_empty() {
                            other_root.clone()
                        } else {
                            resolve_path(other_root, &[&rel_dir])
                        };
                        let candidate = resolve_path(&mapped_dir, &[rel_url]);
                        if !candidates.contains(&candidate) {
                            candidates.push(candidate);
                        }
                    }
                }
            }
        }

        candidates
    }
}

impl<H: ResourceHost> ResourceLoader for AdapterResourceLoader<H> {
    fn get(&self, url: &str) -> Result<String, ResourceLoaderError> {
        self.load(url)
    }
}

fn replace_css_preprocessor_ext(path: &str) -> Option<String> {
    for &ext in CSS_PREPROCESSOR_EXTENSIONS {
        if let Some(stem) = path.strip_suffix(ext) {
            return Some(format!("{stem}.css"));
        }
    }
    None
}
