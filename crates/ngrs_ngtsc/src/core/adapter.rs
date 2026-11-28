//! `NgCompilerAdapter` trait and default [`NgtscCompilerAdapter`] implementation backed by
//! [`NgtscCompilerHost`] and [`AdapterResourceLoader`].
//!
//! Port of `@angular/compiler-cli/src/ngtsc/core/api/src/adapter.ts`.

use std::sync::Arc;

use rustc_hash::FxHashSet;
use tsrs_ast::SourceFile;
use tsrs_core::{CompilerOptions, P};

use crate::annotations::component::ComponentResourceLoader;
use crate::diagnostics::NgDiagnostic;
use crate::file_system::{AbsoluteFsPath, NgtscCompilerHost};
use crate::resource::{
    AdapterResourceLoader, ResourceHost, ResourceHostContext, TransformResourceResult,
};
pub use crate::transform::SourceFileTypeIdentifier;

/// Custom resource transformation callback signature (`(data, context) -> Result<Option<TransformResourceResult>, String>`).
pub type ResourceTransformFn = dyn Fn(&str, &ResourceHostContext) -> Result<Option<TransformResourceResult>, String>
    + Send
    + Sync;

/// Custom `fileNameToModuleName(importedFilePath, containingFilePath)` callback mirroring
/// `UnifiedModulesHost.fileNameToModuleName`.
pub type FileNameToModuleNameFn = dyn Fn(&str, &str) -> String + Send + Sync;

/// Optional write-file observer invoked whenever [`NgtscCompilerAdapter::write_file`] writes an
/// output file (`(file_name, data)`).
pub type WriteFileCallbackFn = dyn Fn(&str, &str) + Send + Sync;

/// Host/environment adapter consumed by [`NgCompiler`](super::NgCompiler) for file I/O,
/// entry-point metadata, shim detection, unified module naming, and component resource loading.
///
/// Mirrors `NgCompilerAdapter` in
/// `@angular/compiler-cli/src/ngtsc/core/api/src/adapter.ts`.
pub trait NgCompilerAdapter: SourceFileTypeIdentifier {
    /// Entry-point file for library builds (`flatModuleOutFile` or single package entry), if any.
    fn entry_point(&self) -> Option<&AbsoluteFsPath>;

    /// Diagnostics produced while constructing the host/adapter (e.g., `NG4001` missing flat index).
    fn construction_diagnostics(&self) -> &[NgDiagnostic];

    /// Set of [`SourceFile`]s that must not be emitted by [`NgCompiler::emit`](super::NgCompiler::emit).
    fn ignore_for_emit(&self) -> &FxHashSet<P<SourceFile>>;

    /// Maps a file path to a unified module name (e.g. Bazel `moduleName` or `flatModuleId`) when
    /// applicable.
    fn unified_module_name(&self, _file_name: &str) -> Option<String> {
        None
    }

    /// Maps `(imported_file_path, containing_file_path)` to a module specifier when the host
    /// implements `UnifiedModulesHost` (`fileNameToModuleName`).
    fn file_name_to_module_name(
        &self,
        imported_file_path: &str,
        _containing_file_path: &str,
    ) -> Option<String> {
        self.unified_module_name(imported_file_path)
    }

    /// Configured `rootDirs` (or `[rootDir]`) resolved as [`AbsoluteFsPath`]s.
    fn root_dirs(&self) -> &[AbsoluteFsPath];

    /// Checks whether `file_name` exists as a file.
    fn file_exists(&self, file_name: &str) -> bool;

    /// Reads the UTF-8 contents of `file_name`.
    fn read_file(&self, file_name: &str) -> Option<String>;

    /// Writes `data` to `file_name` in the underlying [`FileSystem`](crate::file_system::FileSystem).
    fn write_file(&self, file_name: &str, data: &str) -> Result<(), String>;

    /// Writes a batch of `(file_name, data)` output files (parallelizing I/O when supported by the
    /// underlying host).
    fn write_files(&self, files: &[(String, String)], _parallel: bool) -> Result<(), String> {
        for (file_name, data) in files {
            self.write_file(file_name, data)?;
        }
        Ok(())
    }

    /// Pre-creates unique parent directories for `file_names` on the main thread so worker threads
    /// can subsequently call [`Self::write_file_prepared`] without redundant `mkdir` checks.
    fn prepare_output_dirs(&self, _file_names: &[&str]) -> Result<(), String> {
        Ok(())
    }

    /// Writes `data` directly to `file_name` assuming [`Self::prepare_output_dirs`] was already
    /// called on `file_name`. Must be safe to call concurrently from Rayon worker threads when
    /// [`Self::supports_parallel_prepared_writes`] returns `true`.
    fn write_file_prepared(&self, file_name: &str, data: &str) -> Result<(), String> {
        self.write_file(file_name, data)
    }

    /// Returns `true` if [`Self::write_file_prepared`] can be invoked concurrently from Rayon
    /// worker threads without synchronization.
    fn supports_parallel_prepared_writes(&self) -> bool {
        false
    }

    /// Returns the current working directory.
    fn get_current_directory(&self) -> String;

    /// Canonicalizes `file_name` according to filesystem case sensitivity.
    fn get_canonical_file_name(&self, file_name: &str) -> String;

    /// Returns `true` if the host filesystem uses case-sensitive file names.
    fn use_case_sensitive_file_names(&self) -> bool;

    /// Resolves symlinks for `path`.
    fn realpath(&self, path: &str) -> String;

    /// Component template and stylesheet loader (`AdapterResourceLoader`).
    fn resource_loader(&self) -> &dyn ComponentResourceLoader;

    /// Optional set of modified resource file paths during an incremental rebuild.
    fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
        None
    }

    /// Pre-populates the underlying resource loader cache in parallel across worker threads for
    /// `(url, containing_file)` pairs when supported by the host.
    fn preload_resources_parallel(&self, _requests: &[(String, String)]) {}
}

/// [`ResourceHost`] adapter bridging [`NgtscCompilerHost`] to [`AdapterResourceLoader`].
pub struct NgtscResourceHostAdapter {
    host: Arc<NgtscCompilerHost>,
    root_dir_strings: Vec<String>,
    modified_resource_files: Option<FxHashSet<String>>,
    transform_fn: Option<Arc<ResourceTransformFn>>,
    allow_preload: bool,
}

impl NgtscResourceHostAdapter {
    /// Creates a new [`NgtscResourceHostAdapter`] backed by `host`.
    pub fn new(
        host: Arc<NgtscCompilerHost>,
        root_dirs: &[AbsoluteFsPath],
        modified_resource_files: Option<FxHashSet<String>>,
        transform_fn: Option<Arc<ResourceTransformFn>>,
    ) -> Self {
        Self {
            host,
            root_dir_strings: root_dirs.iter().map(|p| p.as_str().to_owned()).collect(),
            modified_resource_files,
            transform_fn,
            allow_preload: true,
        }
    }
}

impl ResourceHost for NgtscResourceHostAdapter {
    fn read_resource(&self, file_name: &str) -> Result<String, String> {
        self.host
            .read_file(file_name)
            .ok_or_else(|| format!("Resource file not found: {file_name}"))
    }

    fn transform_resource(
        &self,
        data: &str,
        context: &ResourceHostContext,
    ) -> Result<Option<TransformResourceResult>, String> {
        match &self.transform_fn {
            Some(f) => f(data, context),
            None => Ok(None),
        }
    }

    fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
        self.modified_resource_files.clone()
    }

    fn can_preload(&self) -> bool {
        self.allow_preload
    }

    fn can_transform_resource(&self) -> bool {
        self.transform_fn.is_some()
    }

    fn file_exists(&self, file_name: &str) -> bool {
        self.host.file_exists(file_name)
    }

    fn root_dirs(&self) -> &[String] {
        &self.root_dir_strings
    }

    fn get_current_directory(&self) -> String {
        self.host.get_current_directory()
    }
}

/// Default [`NgCompilerAdapter`] implementation backed by [`NgtscCompilerHost`] and
/// [`AdapterResourceLoader`].
pub struct NgtscCompilerAdapter {
    host: Arc<NgtscCompilerHost>,
    resource_loader: AdapterResourceLoader<NgtscResourceHostAdapter>,
    entry_point: Option<AbsoluteFsPath>,
    construction_diagnostics: Vec<NgDiagnostic>,
    ignore_for_emit: FxHashSet<P<SourceFile>>,
    shim_paths: FxHashSet<String>,
    resource_paths: FxHashSet<String>,
    root_dirs: Vec<AbsoluteFsPath>,
    unified_module_id: Option<String>,
    file_name_to_module_name_fn: Option<Arc<FileNameToModuleNameFn>>,
    write_file_observer: Option<Arc<WriteFileCallbackFn>>,
    modified_resource_files: Option<FxHashSet<String>>,
}

impl NgtscCompilerAdapter {
    /// Creates a new [`NgtscCompilerAdapter`] wrapping `host` and `compiler_options`.
    pub fn new(
        host: Arc<NgtscCompilerHost>,
        compiler_options: CompilerOptions,
        root_dirs: Vec<AbsoluteFsPath>,
        entry_point: Option<AbsoluteFsPath>,
        construction_diagnostics: Vec<NgDiagnostic>,
        modified_resource_files: Option<FxHashSet<String>>,
        transform_resource: Option<Arc<ResourceTransformFn>>,
    ) -> Self {
        let resource_host = NgtscResourceHostAdapter::new(
            Arc::clone(&host),
            &root_dirs,
            modified_resource_files.clone(),
            transform_resource,
        );
        let resource_loader = AdapterResourceLoader::new(resource_host, compiler_options);
        Self {
            host,
            resource_loader,
            entry_point,
            construction_diagnostics,
            ignore_for_emit: FxHashSet::default(),
            shim_paths: FxHashSet::default(),
            resource_paths: FxHashSet::default(),
            root_dirs,
            unified_module_id: None,
            file_name_to_module_name_fn: None,
            write_file_observer: None,
            modified_resource_files,
        }
    }

    /// Sets the `SourceFile`s to exclude from JS/`.d.ts` emission.
    #[must_use]
    pub fn with_ignore_for_emit(mut self, ignore_for_emit: FxHashSet<P<SourceFile>>) -> Self {
        self.ignore_for_emit = ignore_for_emit;
        self
    }

    /// Registers explicit shim file paths (e.g., generated flat-module index `.ts` when hidden, or
    /// summary/ngtypecheck shims).
    #[must_use]
    pub fn with_shim_paths(mut self, shim_paths: FxHashSet<String>) -> Self {
        self.shim_paths = shim_paths;
        self
    }

    /// Sets an optional unified module identifier.
    #[must_use]
    pub fn with_unified_module_id(mut self, unified_module_id: Option<String>) -> Self {
        self.unified_module_id = unified_module_id;
        self
    }

    /// Sets a custom `fileNameToModuleName` callback (`UnifiedModulesHost`).
    #[must_use]
    pub fn with_file_name_to_module_name(
        mut self,
        f: Option<Arc<FileNameToModuleNameFn>>,
    ) -> Self {
        self.file_name_to_module_name_fn = f;
        self
    }

    /// Sets an observer callback invoked on every `write_file` call.
    #[must_use]
    pub fn with_write_file_observer(mut self, f: Option<Arc<WriteFileCallbackFn>>) -> Self {
        self.write_file_observer = f;
        self
    }

    /// Returns a reference to the underlying [`NgtscCompilerHost`].
    #[inline]
    pub fn host(&self) -> &Arc<NgtscCompilerHost> {
        &self.host
    }

    /// Returns a reference to the [`AdapterResourceLoader`].
    #[inline]
    pub fn adapter_resource_loader(&self) -> &AdapterResourceLoader<NgtscResourceHostAdapter> {
        &self.resource_loader
    }
}

impl SourceFileTypeIdentifier for NgtscCompilerAdapter {
    fn is_shim(&self, sf: P<SourceFile>) -> bool {
        let name = sf.file_name();
        name.ends_with(".ngtypecheck.ts")
            || name.ends_with(".ngsummary.ts")
            || name.ends_with(".ngfactory.ts")
            || crate::shims::is_shim(sf)
            || self.shim_paths.contains(name)
    }

    fn is_resource(&self, sf: P<SourceFile>) -> bool {
        self.resource_paths.contains(sf.file_name())
    }
}

impl NgCompilerAdapter for NgtscCompilerAdapter {
    fn entry_point(&self) -> Option<&AbsoluteFsPath> {
        self.entry_point.as_ref()
    }

    fn construction_diagnostics(&self) -> &[NgDiagnostic] {
        &self.construction_diagnostics
    }

    fn ignore_for_emit(&self) -> &FxHashSet<P<SourceFile>> {
        &self.ignore_for_emit
    }

    fn unified_module_name(&self, _file_name: &str) -> Option<String> {
        self.unified_module_id.clone()
    }

    fn file_name_to_module_name(
        &self,
        imported_file_path: &str,
        containing_file_path: &str,
    ) -> Option<String> {
        if let Some(f) = &self.file_name_to_module_name_fn {
            return Some(f(imported_file_path, containing_file_path));
        }
        self.unified_module_id.clone()
    }

    fn root_dirs(&self) -> &[AbsoluteFsPath] {
        &self.root_dirs
    }

    fn file_exists(&self, file_name: &str) -> bool {
        self.host.file_exists(file_name)
    }

    fn read_file(&self, file_name: &str) -> Option<String> {
        self.host.read_file(file_name)
    }

    fn write_file(&self, file_name: &str, data: &str) -> Result<(), String> {
        let res = self.host.write_file(file_name, data).map_err(|e| e.to_string());
        if res.is_ok()
            && let Some(obs) = &self.write_file_observer
        {
            obs(file_name, data);
        }
        res
    }

    fn write_files(&self, files: &[(String, String)], parallel: bool) -> Result<(), String> {
        if parallel && files.len() > 4 && self.write_file_observer.is_none() {
            use rayon::prelude::*;
            let host = &self.host;
            let fs = host.fs_arc();
            let mut created_dirs: FxHashSet<String> = FxHashSet::default();
            for (file_name, _) in files {
                let abs_path = fs.resolve(&[file_name.as_str()]);
                let parent_str = fs.dirname_str(abs_path.as_str());
                if created_dirs.insert(parent_str.clone()) {
                    let parent = AbsoluteFsPath::new_unchecked(parent_str);
                    fs.ensure_dir(&parent).map_err(|e| e.to_string())?;
                }
            }
            tsrs_compiler::worker_pool().install(|| {
                files
                    .par_iter()
                    .try_for_each(|(file_name, data)| {
                        let abs_path = fs.resolve(&[file_name.as_str()]);
                        fs.write_file(&abs_path, data.as_bytes(), false)
                            .map_err(|e| e.to_string())
                    })
            })
        } else {
            for (file_name, data) in files {
                self.write_file(file_name, data)?;
            }
            Ok(())
        }
    }

    fn prepare_output_dirs(&self, file_names: &[&str]) -> Result<(), String> {
        if self.write_file_observer.is_some() {
            return Ok(());
        }
        let fs = self.host.fs_arc();
        let mut created_dirs: FxHashSet<String> = FxHashSet::default();
        for &file_name in file_names {
            let abs_path = fs.resolve(&[file_name]);
            let parent_str = fs.dirname_str(abs_path.as_str());
            if created_dirs.insert(parent_str.clone()) {
                let parent = AbsoluteFsPath::new_unchecked(parent_str);
                fs.ensure_dir(&parent).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn write_file_prepared(&self, file_name: &str, data: &str) -> Result<(), String> {
        if self.write_file_observer.is_some() {
            return self.write_file(file_name, data);
        }
        let fs = self.host.fs_arc();
        let abs_path = fs.resolve(&[file_name]);
        fs.write_file(&abs_path, data.as_bytes(), false)
            .map_err(|e| e.to_string())
    }

    fn supports_parallel_prepared_writes(&self) -> bool {
        self.write_file_observer.is_none()
    }

    fn get_current_directory(&self) -> String {
        self.host.get_current_directory()
    }

    fn get_canonical_file_name(&self, file_name: &str) -> String {
        self.host.get_canonical_file_name(file_name)
    }

    fn use_case_sensitive_file_names(&self) -> bool {
        self.host.use_case_sensitive_file_names()
    }

    fn realpath(&self, path: &str) -> String {
        self.host.realpath(path)
    }

    fn resource_loader(&self) -> &dyn ComponentResourceLoader {
        &self.resource_loader
    }

    fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
        self.modified_resource_files.clone()
    }

    fn preload_resources_parallel(&self, requests: &[(String, String)]) {
        use crate::resource::{ComponentResourceType, ResourceLoaderContext};
        use rayon::prelude::*;
        if requests.len() <= 1 || !self.resource_loader.can_preload() {
            return;
        }
        let loader = &self.resource_loader;
        let can_preprocess = loader.can_preprocess();
        tsrs_compiler::worker_pool().install(|| {
            requests.par_iter().for_each(|(url, containing_file)| {
                if let Ok(resolved) = loader.resolve(url, containing_file) {
                    let is_style = std::path::Path::new(&resolved)
                        .extension()
                        .is_some_and(|ext| {
                            ext.eq_ignore_ascii_case("css")
                                || ext.eq_ignore_ascii_case("scss")
                                || ext.eq_ignore_ascii_case("sass")
                                || ext.eq_ignore_ascii_case("less")
                                || ext.eq_ignore_ascii_case("styl")
                        });
                    if can_preprocess && is_style {
                        let ctx = ResourceLoaderContext::new(
                            ComponentResourceType::Style,
                            containing_file.clone(),
                            String::new(),
                        );
                        let _ = loader.preload(&resolved, &ctx);
                    } else {
                        let _ = loader.load(&resolved);
                    }
                }
            });
        });
    }
}
