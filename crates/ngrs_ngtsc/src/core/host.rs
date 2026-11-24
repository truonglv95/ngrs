//! `NgCompilerHost` — Angular compiler host wrapping [`NgtscCompilerHost`], [`FlatIndexGenerator`]
//! (`flatModuleOutFile` entry-point synthesis), `rootDirs` calculation, and [`NgtscCompilerAdapter`]
//! construction.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/core/src/host.ts`.

use std::sync::Arc;

use rustc_hash::FxHashSet;
use tsrs_ast::SourceFile;
use tsrs_compiler::{Program, ProgramOptions};
use tsrs_core::{CompilerOptions, P, Tristate, tspath::ComparePathsOptions};
use tsrs_tsoptions::new_parsed_command_line;

use crate::diagnostics::NgDiagnostic;
use crate::entry_point::{FlatIndexGenerator, resolve_flat_module_entry_point};
use crate::file_system::{AbsoluteFsPath, FileSystem, NgtscCompilerHost};

use super::adapter::{NgtscCompilerAdapter, ResourceTransformFn};
use super::options::NgCompilerOptions;

/// Angular compiler host preparing root files, `flatModuleOutFile` shims, `rootDirs`,
/// `tsrs_compiler::Program`, and [`NgtscCompilerAdapter`] for [`NgCompiler`](super::NgCompiler).
///
/// Mirrors `NgCompilerHost` in `@angular/compiler-cli/src/ngtsc/core/src/host.ts`.
pub struct NgCompilerHost {
    delegate: Arc<NgtscCompilerHost>,
    input_files: Vec<String>,
    root_dirs: Vec<AbsoluteFsPath>,
    entry_point: Option<AbsoluteFsPath>,
    flat_index_generator: Option<FlatIndexGenerator>,
    construction_diagnostics: Vec<NgDiagnostic>,
    non_emitted_shim_paths: FxHashSet<String>,
    modified_resource_files: Option<FxHashSet<String>>,
    transform_resource: Option<Arc<ResourceTransformFn>>,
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

        let root_dirs = compute_root_dirs(&*fs, &options.ts_options);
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
            input_files: root_files,
            root_dirs,
            entry_point,
            flat_index_generator,
            construction_diagnostics,
            non_emitted_shim_paths,
            modified_resource_files,
            transform_resource,
        }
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

    /// Creates a `tsrs_compiler::Program` for `self.input_files` with `ts_options` (disabling
    /// `canonical_diagnostics` so per-file semantic diagnostics remain queryable).
    pub fn create_program(&self, ts_options: P<CompilerOptions>) -> &'static Program {
        let cmd = P::new(new_parsed_command_line(
            ts_options,
            self.input_files.clone(),
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: self.delegate.use_case_sensitive_file_names(),
                current_directory: self.delegate.get_current_directory(),
            },
        ));
        let mut prog_opts = ProgramOptions::new(cmd, self.delegate.tsrs_host());
        prog_opts.single_threaded = ts_options.single_threaded;
        prog_opts.canonical_diagnostics = false;
        tsrs_compiler::new_program(prog_opts)
    }

    /// Creates a single-threaded `tsrs_compiler::Program` (enforcing `single_threaded: Tristate::True`
    /// on both `CompilerOptions` and `ProgramOptions`).
    pub fn create_single_threaded_program(
        &self,
        ts_options: P<CompilerOptions>,
    ) -> &'static Program {
        let mut cloned_opts = (*ts_options).clone();
        cloned_opts.single_threaded = Tristate::True;
        let opts = P::new(cloned_opts);
        let cmd = P::new(new_parsed_command_line(
            opts,
            self.input_files.clone(),
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: self.delegate.use_case_sensitive_file_names(),
                current_directory: self.delegate.get_current_directory(),
            },
        ));
        let mut prog_opts = ProgramOptions::new(cmd, self.delegate.tsrs_host());
        prog_opts.single_threaded = Tristate::True;
        prog_opts.canonical_diagnostics = false;
        tsrs_compiler::new_program(prog_opts)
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
    }
}

fn compute_root_dirs(fs: &dyn FileSystem, ts_options: &CompilerOptions) -> Vec<AbsoluteFsPath> {
    let mut dirs = Vec::new();
    if let Some(root_dirs) = &ts_options.root_dirs
        && !root_dirs.is_empty()
    {
        for dir in root_dirs {
            dirs.push(fs.resolve(&[dir.as_str()]));
        }
    } else if !ts_options.root_dir.is_empty() {
        dirs.push(fs.resolve(&[ts_options.root_dir.as_str()]));
    } else if !ts_options.config_file_path.is_empty() {
        dirs.push(fs.resolve(&[&fs.dirname_str(ts_options.config_file_path.as_str())]));
    } else {
        dirs.push(fs.pwd());
    }
    dirs
}
