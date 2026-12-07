//! `NgCompilerHost` — Angular compiler host wrapping [`NgtscCompilerHost`], [`FlatIndexGenerator`]
//! (`flatModuleOutFile` entry-point synthesis), `rootDirs` calculation, and [`NgtscCompilerAdapter`]
//! construction.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/core/src/host.ts`.

use std::sync::Arc;
use std::time::SystemTime;

use indexmap::IndexMap;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_compiler::{CompilerHost, Program, ProgramOptions};
use tsrs_core::{
    CompilerOptions, P, ScriptKind, Tristate,
    tspath::{self, ComparePathsOptions, Path},
};
use tsrs_parser::parse_source_file;
use tsrs_tsoptions::new_parsed_command_line;
use tsrs_vfs::{Entries, FS, FileInfo, FileMode};

use crate::diagnostics::NgDiagnostic;
use crate::entry_point::{FlatIndexGenerator, resolve_flat_module_entry_point};
use crate::file_system::{AbsoluteFsPath, FileSystem, NgtscCompilerHost};
use crate::shims::{NgExtensionData, NgFileShimData, set_sf_extension_data};

use super::adapter::{
    FileNameToModuleNameFn, NgtscCompilerAdapter, ResourceTransformFn, WriteFileCallbackFn,
};
use super::options::NgCompilerOptions;

/// Angular compiler host preparing root files, `flatModuleOutFile` shims, `rootDirs`,
/// `tsrs_compiler::Program`, and [`NgtscCompilerAdapter`] for [`NgCompiler`](super::NgCompiler).
///
/// Mirrors `NgCompilerHost` in `@angular/compiler-cli/src/ngtsc/core/src/host.ts`.
pub struct NgCompilerHost {
    delegate: Arc<NgtscCompilerHost>,
    custom_tsrs_host: Option<Arc<dyn CompilerHost>>,
    file_name_to_module_name_fn: Option<Arc<FileNameToModuleNameFn>>,
    write_file_observer: Option<Arc<WriteFileCallbackFn>>,
    input_files: Vec<String>,
    root_dirs: Vec<AbsoluteFsPath>,
    entry_point: Option<AbsoluteFsPath>,
    flat_index_generator: Option<FlatIndexGenerator>,
    construction_diagnostics: Vec<NgDiagnostic>,
    non_emitted_shim_paths: FxHashSet<String>,
    modified_resource_files: Option<FxHashSet<String>>,
    transform_resource: Option<Arc<ResourceTransformFn>>,
    prior_shim_texts: IndexMap<AbsoluteFsPath, String>,
    prior_shim_program: Arc<std::sync::Mutex<Option<&'static Program>>>,
}

impl NgCompilerHost {
    /// Wraps a [`FileSystem`] and root `input_files` according to `options`, synthesizing a
    /// flat-module index entry point when `options.flat_module_out_file` is configured.
    ///
    /// Mirrors `NgCompilerHost.wrap` in `@angular/compiler-cli/src/ngtsc/core/src/host.ts`.
    pub fn wrap(
        fs: Arc<dyn FileSystem>,
        input_files: impl IntoIterator<Item = String>,
        options: &NgCompilerOptions,
    ) -> Self {
        Self::wrap_with_resources(fs, input_files, options, None, None)
    }

    /// Extended variant of [`Self::wrap`] accepting modified resource files and an optional
    /// custom resource transformation hook.
    pub fn wrap_with_resources(
        fs: Arc<dyn FileSystem>,
        input_files: impl IntoIterator<Item = String>,
        options: &NgCompilerOptions,
        modified_resource_files: Option<FxHashSet<String>>,
        transform_resource: Option<Arc<ResourceTransformFn>>,
    ) -> Self {
        let mut root_files: Vec<String> = input_files
            .into_iter()
            .map(|f| fs.resolve(&[f.as_str()]).into_string())
            .collect();

        let root_dirs = compute_root_dirs(&*fs, options);
        let mut construction_diagnostics = options.validate_options();
        let mut entry_point: Option<AbsoluteFsPath> = None;
        let mut flat_index_generator: Option<FlatIndexGenerator> = None;
        let mut non_emitted_shim_paths = FxHashSet::default();

        let normalized_inputs: Vec<AbsoluteFsPath> = root_files
            .iter()
            .filter(|f| !f.ends_with(".d.ts"))
            .map(|f| fs.resolve(&[f.as_str()]))
            .collect();

        if let Some(flat_out) = options
            .flat_module_out_file
            .as_deref()
            .filter(|s| !s.is_empty())
        {
            match resolve_flat_module_entry_point(
                &normalized_inputs,
                Some(flat_out),
                options.flat_module_id.as_deref(),
            ) {
                Ok(Some(generator)) => {
                    let flat_path_str = generator.flat_index_path.as_str().to_owned();
                    let source_text = generator.source_text();
                    let parent =
                        AbsoluteFsPath::new_unchecked(fs.dirname_str(flat_path_str.as_str()));
                    let _ = fs.ensure_dir(&parent);
                    let _ = fs.write_file(&generator.flat_index_path, source_text.as_bytes(), false);
                    if !root_files.contains(&flat_path_str) {
                        root_files.push(flat_path_str.clone());
                    }
                    if !generator.should_emit() {
                        non_emitted_shim_paths.insert(flat_path_str);
                    }
                    entry_point = Some(generator.entry_point.clone());
                    flat_index_generator = Some(generator);
                }
                Ok(None) => {}
                Err(diag) => {
                    construction_diagnostics.push(diag);
                }
            }
        } else if normalized_inputs.len() == 1 && options.ts_options.get_emit_declarations() {
            // Single-entry library compilation: track the sole root file as the package entry point
            // when declarations are emitted, enabling private-export diagnostics (`NG3001`) if needed.
            entry_point = None;
        }

        let delegate = Arc::new(NgtscCompilerHost::new(fs, (*options.ts_options).clone()));

        Self {
            delegate,
            custom_tsrs_host: None,
            file_name_to_module_name_fn: None,
            write_file_observer: None,
            input_files: root_files,
            root_dirs,
            entry_point,
            flat_index_generator,
            construction_diagnostics,
            non_emitted_shim_paths,
            modified_resource_files,
            transform_resource,
            prior_shim_texts: IndexMap::new(),
            prior_shim_program: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    /// Seeds persisted `.ngtypecheck.ts` shim texts from a previous incremental build so unchanged
    /// TCB shims remain available in-memory when creating the next `Program`.
    pub fn set_prior_shim_texts(&mut self, shims: IndexMap<AbsoluteFsPath, String>) {
        self.prior_shim_texts = shims;
    }

    /// Seeds the previous type-check `Program` so unchanged `.ngtypecheck.ts` `SourceFile` ASTs
    /// can be reused directly without re-parsing.
    pub fn set_prior_shim_program(&mut self, program: &'static Program) {
        *self
            .prior_shim_program
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(program);
    }

    /// Clears any retained pointer to the previous type-check `Program` once the new `Program` has
    /// finished parsing/reusing `SourceFile`s so the old `Program` can be safely freed.
    pub fn clear_prior_shim_program(&self) {
        *self
            .prior_shim_program
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    /// Builder variant of [`Self::set_prior_shim_texts`].
    #[must_use]
    pub fn with_prior_shim_texts(mut self, shims: IndexMap<AbsoluteFsPath, String>) -> Self {
        self.prior_shim_texts = shims;
        self
    }

    /// Overrides the `tsrs_compiler::CompilerHost` used to load/cache `SourceFile`s when creating
    /// `Program`s (e.g. `MultiCompileHostExt` or incremental `SourceFile` reuse).
    #[must_use]
    pub fn with_custom_tsrs_host(mut self, host: Arc<dyn CompilerHost>) -> Self {
        self.custom_tsrs_host = Some(host);
        self
    }

    /// Returns the active `tsrs_compiler::CompilerHost` (`custom_tsrs_host` if set, otherwise
    /// `delegate.tsrs_host()`).
    pub fn effective_tsrs_host(&self) -> Arc<dyn CompilerHost> {
        self.custom_tsrs_host
            .clone()
            .unwrap_or_else(|| self.delegate.tsrs_host())
    }

    /// Configures a custom `fileNameToModuleName` callback (`UnifiedModulesHost`).
    #[must_use]
    pub fn with_file_name_to_module_name(
        mut self,
        f: Option<Arc<FileNameToModuleNameFn>>,
    ) -> Self {
        self.file_name_to_module_name_fn = f;
        self
    }

    /// Configures an observer callback invoked whenever an output file is written via the adapter.
    #[must_use]
    pub fn with_write_file_observer(mut self, f: Option<Arc<WriteFileCallbackFn>>) -> Self {
        self.write_file_observer = f;
        self
    }

    /// Explicitly overrides the library entry-point path (used for `NG3001` private-export checks
    /// and export aliasing).
    #[must_use]
    pub fn with_entry_point(mut self, entry_point: Option<AbsoluteFsPath>) -> Self {
        self.entry_point = entry_point;
        self
    }

    /// Underlying [`NgtscCompilerHost`].
    #[inline]
    pub fn delegate(&self) -> &Arc<NgtscCompilerHost> {
        &self.delegate
    }

    /// Underlying [`FileSystem`].
    #[inline]
    pub fn fs(&self) -> &Arc<dyn FileSystem> {
        self.delegate.fs_arc()
    }

    /// Root input file names (including any synthesized flat-module index `.ts` file).
    #[inline]
    pub fn input_files(&self) -> &[String] {
        &self.input_files
    }

    /// Resolved `rootDirs`.
    #[inline]
    pub fn root_dirs(&self) -> &[AbsoluteFsPath] {
        &self.root_dirs
    }

    /// Entry-point file path, if configured.
    #[inline]
    pub fn entry_point(&self) -> Option<&AbsoluteFsPath> {
        self.entry_point.as_ref()
    }

    /// Generated [`FlatIndexGenerator`], if `flatModuleOutFile` succeeded.
    #[inline]
    pub fn flat_index_generator(&self) -> Option<&FlatIndexGenerator> {
        self.flat_index_generator.as_ref()
    }

    /// Diagnostics recorded during host setup.
    #[inline]
    pub fn construction_diagnostics(&self) -> &[NgDiagnostic] {
        &self.construction_diagnostics
    }

    fn prepare_program_inputs_and_host(&self) -> (Vec<String>, Arc<dyn CompilerHost>) {
        let base_host = self.effective_tsrs_host();
        if self.prior_shim_texts.is_empty() {
            return (self.input_files.clone(), base_host);
        }

        let mut files = self.input_files.clone();
        let mut seen_files: rustc_hash::FxHashSet<String> = files.iter().cloned().collect();
        let cwd = self.delegate.get_current_directory();
        let cs = self.delegate.use_case_sensitive_file_names();
        let mut active_shims: FxHashMap<Path, (String, String, AbsoluteFsPath)> =
            FxHashMap::default();

        for (shim_abs, text) in &self.prior_shim_texts {
            let Some(stem) = shim_abs.as_str().strip_suffix(".ngtypecheck.ts") else {
                continue;
            };
            let ts_cand = self.fs().resolve(&[&format!("{stem}.ts")]);
            let orig_abs = if seen_files.contains(ts_cand.as_str()) {
                ts_cand
            } else {
                let tsx_cand = self.fs().resolve(&[&format!("{stem}.tsx")]);
                if seen_files.contains(tsx_cand.as_str()) {
                    tsx_cand
                } else if self.fs().exists(&ts_cand) {
                    ts_cand
                } else if self.fs().exists(&tsx_cand) {
                    tsx_cand
                } else {
                    continue;
                }
            };

            let shim_str = shim_abs.as_str().to_owned();
            if seen_files.insert(shim_str.clone()) {
                files.push(shim_str.clone());
            }
            let path_key = tspath::to_path(&shim_str, &cwd, cs);
            active_shims.insert(path_key, (shim_str, text.clone(), orig_abs));
        }

        if active_shims.is_empty() {
            return (files, base_host);
        }

        let overlay_fs: Arc<dyn FS> = Arc::new(PriorShimOverlayVfs::new(
            base_host,
            cwd.clone(),
            cs,
            active_shims.clone(),
        ));
        let wrapped_host: Arc<dyn CompilerHost> = Arc::new(PriorShimOverlayHost {
            inner: self.effective_tsrs_host(),
            overlay_fs,
            shims: active_shims,
            prior_shim_program: Arc::clone(&self.prior_shim_program),
        });
        (files, wrapped_host)
    }

    /// Creates a `tsrs_compiler::Program` for `self.input_files` with `ts_options` (disabling
    /// `canonical_diagnostics` so per-file semantic diagnostics remain queryable).
    pub fn create_program(&self, ts_options: P<CompilerOptions>) -> &'static Program {
        self.create_or_reuse_program(ts_options, None, None)
    }

    /// Creates a `tsrs_compiler::Program` respecting `ts_options.single_threaded`, attempting
    /// `Program::reuse_program` first when `old_program` and `single_changed_file` are supplied
    /// and structurally compatible.
    pub fn create_or_reuse_program(
        &self,
        ts_options: P<CompilerOptions>,
        old_program: Option<&'static Program>,
        single_changed_file: Option<&str>,
    ) -> &'static Program {
        let want_single_threaded = ts_options.single_threaded.is_true();
        let (program_files, host) = self.prepare_program_inputs_and_host();

        if let (Some(old_prog), Some(changed_file)) = (old_program, single_changed_file)
            && old_prog.single_threaded() == want_single_threaded
            && program_files == old_prog.command_line().file_names()
        {
            let cwd = self.delegate.get_current_directory();
            let cs = self.delegate.use_case_sensitive_file_names();
            let norm = tspath::get_normalized_absolute_path(changed_file, &cwd);
            let changed_path = tspath::to_path(&norm, &cwd, cs);
            if old_prog.files_by_path().contains_key(&changed_path) {
                let (reused_prog, _, reused) =
                    old_prog.reuse_program(&changed_path, Arc::clone(&host), None, None);
                if reused && let Some(prog) = reused_prog {
                    self.clear_prior_shim_program();
                    return prog;
                }
            }
        }

        let cmd = P::new(new_parsed_command_line(
            ts_options,
            program_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: self.delegate.use_case_sensitive_file_names(),
                current_directory: self.delegate.get_current_directory(),
            },
        ));
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = ts_options.single_threaded;
        prog_opts.canonical_diagnostics = false;
        prog_opts.checker_regions = true;
        prog_opts.checker_diagnostic_regions = true;
        let prog = tsrs_compiler::new_program(&tsrs_core::Context::background(), prog_opts)
            .expect("background Context cannot be canceled");
        self.clear_prior_shim_program();
        prog
    }

    /// Creates a single-threaded `tsrs_compiler::Program` (enforcing `single_threaded: Tristate::True`
    /// on both `CompilerOptions` and `ProgramOptions`).
    pub fn create_single_threaded_program(
        &self,
        ts_options: P<CompilerOptions>,
    ) -> &'static Program {
        self.create_or_reuse_single_threaded_program(ts_options, None, None)
    }

    /// Creates a single-threaded `tsrs_compiler::Program`, attempting `Program::reuse_program`
    /// first when `old_program` and `single_changed_file` are supplied and structurally compatible.
    pub fn create_or_reuse_single_threaded_program(
        &self,
        ts_options: P<CompilerOptions>,
        old_program: Option<&'static Program>,
        single_changed_file: Option<&str>,
    ) -> &'static Program {
        let mut cloned_opts = (*ts_options).clone();
        cloned_opts.single_threaded = Tristate::True;
        let opts = P::new(cloned_opts);
        let (program_files, host) = self.prepare_program_inputs_and_host();

        if let (Some(old_prog), Some(changed_file)) = (old_program, single_changed_file)
            && old_prog.single_threaded()
            && program_files == old_prog.command_line().file_names()
        {
            let cwd = self.delegate.get_current_directory();
            let cs = self.delegate.use_case_sensitive_file_names();
            let norm = tspath::get_normalized_absolute_path(changed_file, &cwd);
            let changed_path = tspath::to_path(&norm, &cwd, cs);
            if old_prog.files_by_path().contains_key(&changed_path) {
                let (reused_prog, _, reused) =
                    old_prog.reuse_program(&changed_path, Arc::clone(&host), None, None);
                if reused && let Some(prog) = reused_prog {
                    self.clear_prior_shim_program();
                    return prog;
                }
            }
        }

        let cmd = P::new(new_parsed_command_line(
            opts,
            program_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: self.delegate.use_case_sensitive_file_names(),
                current_directory: self.delegate.get_current_directory(),
            },
        ));
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        prog_opts.canonical_diagnostics = false;
        prog_opts.checker_regions = true;
        let prog = tsrs_compiler::new_program(&tsrs_core::Context::background(), prog_opts)
            .expect("background Context cannot be canceled");
        self.clear_prior_shim_program();
        prog
    }

    /// Builds an [`NgtscCompilerAdapter`] bound to `program` and `options`.
    pub fn create_adapter(
        &self,
        program: &'static Program,
        options: &NgCompilerOptions,
    ) -> NgtscCompilerAdapter {
        let mut ignore_for_emit: FxHashSet<P<SourceFile>> = FxHashSet::default();
        for &sf in program.get_source_files() {
            if sf.file_name().ends_with(".ngtypecheck.ts")
                || self.non_emitted_shim_paths.contains(sf.file_name())
            {
                ignore_for_emit.insert(sf);
            }
        }

        let effective_entry_point = self
            .flat_index_generator
            .as_ref()
            .map(|g| g.flat_index_path.clone())
            .or_else(|| self.entry_point.clone());

        NgtscCompilerAdapter::new(
            Arc::clone(&self.delegate),
            (*options.ts_options).clone(),
            self.root_dirs.clone(),
            effective_entry_point,
            self.construction_diagnostics.clone(),
            self.modified_resource_files.clone(),
            self.transform_resource.clone(),
        )
        .with_ignore_for_emit(ignore_for_emit)
        .with_shim_paths(self.non_emitted_shim_paths.clone())
        .with_unified_module_id(options.flat_module_id.clone())
        .with_file_name_to_module_name(self.file_name_to_module_name_fn.clone())
        .with_write_file_observer(self.write_file_observer.clone())
    }
}

fn compute_root_dirs(fs: &dyn FileSystem, options: &NgCompilerOptions) -> Vec<AbsoluteFsPath> {
    fn push_unique(dirs: &mut Vec<AbsoluteFsPath>, p: AbsoluteFsPath) {
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    let ts_options = &options.ts_options;
    let mut dirs = Vec::new();
    if let Some(root_dirs) = &ts_options.root_dirs
        && !root_dirs.is_empty()
    {
        for dir in root_dirs {
            push_unique(&mut dirs, fs.resolve(&[dir.as_str()]));
        }
    } else if !ts_options.root_dir.is_empty() {
        push_unique(&mut dirs, fs.resolve(&[ts_options.root_dir.as_str()]));
    } else {
        if let Some(ws_root) = options.workspace_root.as_deref().filter(|s| !s.is_empty()) {
            push_unique(&mut dirs, fs.resolve(&[ws_root]));
        }
        if !ts_options.config_file_path.is_empty() {
            push_unique(
                &mut dirs,
                fs.resolve(&[&fs.dirname_str(ts_options.config_file_path.as_str())]),
            );
        }
        if dirs.is_empty() {
            push_unique(&mut dirs, fs.pwd());
        }
    }
    dirs
}

struct PriorShimOverlayVfs {
    base_host: Arc<dyn CompilerHost>,
    cwd: String,
    case_sensitive: bool,
    shims: FxHashMap<Path, (String, String, AbsoluteFsPath)>,
    shim_dirs: FxHashSet<Path>,
}

impl PriorShimOverlayVfs {
    fn new(
        base_host: Arc<dyn CompilerHost>,
        cwd: String,
        case_sensitive: bool,
        shims: FxHashMap<Path, (String, String, AbsoluteFsPath)>,
    ) -> Self {
        let mut shim_dirs = FxHashSet::default();
        for (file_name, _, _) in shims.values() {
            let mut dir = tspath::get_directory_path(file_name);
            while !dir.is_empty() {
                let key = tspath::to_path(&dir, &cwd, case_sensitive);
                if !shim_dirs.insert(key) {
                    break;
                }
                let parent = tspath::get_directory_path(&dir);
                if parent == dir {
                    break;
                }
                dir = parent;
            }
        }
        Self {
            base_host,
            cwd,
            case_sensitive,
            shims,
            shim_dirs,
        }
    }

    #[inline]
    fn to_path(&self, path: &str) -> Path {
        tspath::to_path(path, &self.cwd, self.case_sensitive)
    }
}

impl FS for PriorShimOverlayVfs {
    fn use_case_sensitive_file_names(&self) -> bool {
        self.case_sensitive
    }

    fn file_exists(&self, path: &str) -> bool {
        if !path.starts_with("bundled:///") && self.shims.contains_key(&self.to_path(path)) {
            return true;
        }
        self.base_host.fs().file_exists(path)
    }

    fn read_file(&self, path: &str) -> Option<String> {
        if !path.starts_with("bundled:///")
            && let Some((_, text, _)) = self.shims.get(&self.to_path(path))
        {
            return Some(text.clone());
        }
        self.base_host.fs().read_file(path)
    }

    fn write_file(&self, path: &str, data: &str) -> Result<(), String> {
        self.base_host.fs().write_file(path, data)
    }

    fn append_file(&self, path: &str, data: &str) -> Result<(), String> {
        self.base_host.fs().append_file(path, data)
    }

    fn remove(&self, path: &str) -> Result<(), String> {
        self.base_host.fs().remove(path)
    }

    fn chtimes(&self, path: &str, a_time: SystemTime, m_time: SystemTime) -> Result<(), String> {
        self.base_host.fs().chtimes(path, a_time, m_time)
    }

    fn directory_exists(&self, path: &str) -> bool {
        if !path.starts_with("bundled:///") && self.shim_dirs.contains(&self.to_path(path)) {
            return true;
        }
        self.base_host.fs().directory_exists(path)
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        let mut entries = self.base_host.fs().get_accessible_entries(path);
        if path.starts_with("bundled:///") {
            return entries;
        }
        let target_key = self.to_path(path);
        for (file_name, _, _) in self.shims.values() {
            let parent = tspath::get_directory_path(file_name);
            if self.to_path(&parent) == target_key {
                let base_name = tspath::get_base_file_name(file_name);
                if !base_name.is_empty() && !entries.files.contains(&base_name) {
                    entries.files.push(base_name);
                }
            }
        }
        entries
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        if !path.starts_with("bundled:///")
            && let Some((file_name, text, _)) = self.shims.get(&self.to_path(path))
        {
            return Some(FileInfo {
                name: tspath::get_base_file_name(file_name),
                size: text.len() as i64,
                mode: FileMode::None,
                mod_time: None,
            });
        }
        self.base_host.fs().stat(path)
    }

    fn realpath(&self, path: &str) -> String {
        if !path.starts_with("bundled:///")
            && let Some((file_name, _, _)) = self.shims.get(&self.to_path(path))
        {
            return file_name.clone();
        }
        self.base_host.fs().realpath(path)
    }
}

struct PriorShimOverlayHost {
    inner: Arc<dyn CompilerHost>,
    overlay_fs: Arc<dyn FS>,
    shims: FxHashMap<Path, (String, String, AbsoluteFsPath)>,
    prior_shim_program: Arc<std::sync::Mutex<Option<&'static Program>>>,
}

impl CompilerHost for PriorShimOverlayHost {
    fn fs(&self) -> &dyn FS {
        &*self.overlay_fs
    }

    fn default_library_path(&self) -> &str {
        self.inner.default_library_path()
    }

    fn get_current_directory(&self) -> &str {
        self.inner.get_current_directory()
    }

    fn trace(&self, msg: &'static tsrs_diagnostics::Message, args: &[&dyn std::fmt::Display]) {
        self.inner.trace(msg, args);
    }

    fn get_source_file(&self, opts: SourceFileParseOptions) -> Option<P<SourceFile>> {
        if let Some((_, text, orig_abs)) = self.shims.get(&opts.path) {
            let prev_prog_opt = *self
                .prior_shim_program
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(prev_prog) = prev_prog_opt
                && let Some(prev_sf) = prev_prog
                    .get_source_file_by_path(&opts.path)
                    .map(|sf| sf.canonical_source_file().unwrap_or(sf))
                && prev_sf.canonical_source_file().is_none()
                && prev_sf.text() == text
            {
                return Some(prev_sf);
            }
            let sf = parse_source_file(opts, text, ScriptKind::TS);
            set_sf_extension_data(
                sf,
                NgExtensionData {
                    file_shim: Some(NgFileShimData::new(orig_abs.clone(), "ngtypecheck")),
                    is_top_level_shim: false,
                    original_referenced_files: None,
                    tagged_reference_files: None,
                },
            );
            return Some(sf);
        }
        self.inner.get_source_file(opts)
    }

    fn get_content_mapped_source_files(
        &self,
        parse_options: SourceFileParseOptions,
        mapper: &tsrs_contentmapper::Mapper,
    ) -> Result<tsrs_contentmapper::SourceFiles, tsrs_contentmapper::Error> {
        self.inner
            .get_content_mapped_source_files(parse_options, mapper)
    }

    fn content_mapper_project(&self) -> Option<Arc<dyn tsrs_contentmapper::Project>> {
        self.inner.content_mapper_project()
    }

    fn get_resolved_project_reference(
        &self,
        file_name: &str,
        path: Path,
    ) -> Option<P<tsrs_tsoptions::ParsedCommandLine>> {
        self.inner.get_resolved_project_reference(file_name, path)
    }
}
