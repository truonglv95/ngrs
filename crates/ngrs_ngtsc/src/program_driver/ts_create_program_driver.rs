//! `TsCreateProgramDriver` — builds updated `tsrs_compiler::Program` instances in-memory
//! over a `tsrs_vfs::FS` overlay for `.ngtypecheck.ts` shims and inline TCB files.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/program_driver/src/ts_create_program_driver.ts`.

use std::fmt::Display;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use indexmap::IndexMap;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_compiler::{CompilerHost, Program, ProgramOptions, new_program};
use tsrs_core::tspath::{self, ComparePathsOptions, Path};
use tsrs_core::{CompilerOptions, P, Tristate};
use tsrs_diagnostics::Message;
use tsrs_tsoptions::{ParsedCommandLine, new_parsed_command_line};
use tsrs_vfs::{Entries, FS, FileInfo, FileMode};

use crate::file_system::{
    AbsoluteFsPath, NgtscCompilerHost, absolute_from_source_file, is_file_system_configured,
};
use crate::shims::{
    ShimReferenceTagger, copy_file_shim_data, is_extended, is_shim, make_shim_file_name,
    retag_all_ts_files, sf_extension_data, untag_all_ts_files,
};
use crate::util::typescript::is_non_declaration_ts_path;

use super::api::{
    FileUpdate, InliningMode, ProgramDriver, UpdateMode, set_original_file_metadata,
};

#[derive(Clone, Debug)]
struct OverlayFile {
    /// Normalized absolute file name (e.g. `"/app/cmp.ngtypecheck.ts"`).
    file_name: String,
    /// Canonical `tsrs_core::tspath::Path` key.
    path: Path,
    /// Updated source text.
    new_text: String,
    /// Original source text if updating a user file inline.
    original_text: Option<String>,
    /// Original `SourceFile` from the user's input program if updating a user file inline.
    original_file: Option<P<SourceFile>>,
}

/// Read-only in-memory `tsrs_vfs::FS` overlay sitting on top of the original `CompilerHost`'s `FS`.
///
/// Serves updated `.ngtypecheck.ts` shim files and inline-modified TCB source files directly from
/// memory while delegating all untouched files and directories to the underlying `CompilerHost`.
/// Writing through this VFS is rejected, matching Angular's `UpdatedProgramHost.writeFile()`.
struct OverlayVfs {
    original_program: &'static Program,
    base_host: Arc<dyn CompilerHost>,
    current_directory: String,
    use_case_sensitive: bool,
    overlays: std::sync::RwLock<FxHashMap<Path, Arc<OverlayFile>>>,
    overlay_dirs: FxHashSet<Path>,
    overlays_by_dir: FxHashMap<Path, Vec<String>>,
}

impl OverlayVfs {
    fn clear_overlay_texts(&self) {
        let mut map = self
            .overlays
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *map = FxHashMap::default();
    }

    fn new(
        original_program: &'static Program,
        base_host: Arc<dyn CompilerHost>,
        overlays: FxHashMap<Path, Arc<OverlayFile>>,
    ) -> Self {
        let current_directory = base_host.get_current_directory().to_owned();
        let use_case_sensitive = base_host.fs().use_case_sensitive_file_names();
        let mut overlay_dirs = FxHashSet::default();
        let mut overlays_by_dir: FxHashMap<Path, Vec<String>> = FxHashMap::default();

        for entry in overlays.values() {
            let parent_dir = tspath::get_directory_path(&entry.file_name);
            let parent_key = tspath::to_path(&parent_dir, &current_directory, use_case_sensitive);
            let base_name = tspath::get_base_file_name(&entry.file_name);
            if !base_name.is_empty() {
                let bucket = overlays_by_dir.entry(parent_key).or_default();
                let exists = bucket.iter().any(|existing| {
                    if use_case_sensitive {
                        existing == &base_name
                    } else {
                        existing.eq_ignore_ascii_case(&base_name)
                    }
                });
                if !exists {
                    bucket.push(base_name);
                }
            }

            let mut dir = parent_dir;
            while !dir.is_empty() {
                let dir_key = tspath::to_path(&dir, &current_directory, use_case_sensitive);
                if !overlay_dirs.insert(dir_key) {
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
            original_program,
            base_host,
            current_directory,
            use_case_sensitive,
            overlays: std::sync::RwLock::new(overlays),
            overlay_dirs,
            overlays_by_dir,
        }
    }

    #[inline]
    fn base_fs(&self) -> &dyn FS {
        self.base_host.fs()
    }

    #[inline]
    fn to_path(&self, file_name: &str) -> Path {
        tspath::to_path(file_name, &self.current_directory, self.use_case_sensitive)
    }
}

impl FS for OverlayVfs {
    fn use_case_sensitive_file_names(&self) -> bool {
        self.use_case_sensitive
    }

    fn file_exists(&self, path: &str) -> bool {
        if path.starts_with("bundled:///") {
            return self.base_fs().file_exists(path);
        }
        let key = self.to_path(path);
        self.overlays
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains_key(&key)
            || self.original_program.get_source_file_by_path(&key).is_some()
            || self.base_fs().file_exists(path)
    }

    fn read_file(&self, path: &str) -> Option<String> {
        if path.starts_with("bundled:///") {
            return self.base_fs().read_file(path);
        }
        let key = self.to_path(path);
        if let Some(entry) = self
            .overlays
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
        {
            return Some(entry.new_text.clone());
        }
        if let Some(sf) = self.original_program.get_source_file_by_path(&key) {
            return Some(sf.text().to_owned());
        }
        self.base_fs().read_file(path)
    }

    fn write_file(&self, _path: &str, _data: &str) -> Result<(), String> {
        Err("TypeCheckProgramHost should never write files".to_owned())
    }

    fn append_file(&self, _path: &str, _data: &str) -> Result<(), String> {
        Err("TypeCheckProgramHost should never write files".to_owned())
    }

    fn remove(&self, _path: &str) -> Result<(), String> {
        Err("TypeCheckProgramHost should never write files".to_owned())
    }

    fn chtimes(
        &self,
        _path: &str,
        _a_time: SystemTime,
        _m_time: SystemTime,
    ) -> Result<(), String> {
        Err("TypeCheckProgramHost should never write files".to_owned())
    }

    fn directory_exists(&self, path: &str) -> bool {
        if path.starts_with("bundled:///") {
            return self.base_fs().directory_exists(path);
        }
        let key = self.to_path(path);
        self.overlay_dirs.contains(&key) || self.base_fs().directory_exists(path)
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        let mut entries = self.base_fs().get_accessible_entries(path);
        if path.starts_with("bundled:///") {
            return entries;
        }

        let target_dir_key = self.to_path(path);
        if let Some(overlay_files) = self.overlays_by_dir.get(&target_dir_key) {
            for base_name in overlay_files {
                let already_present = entries.files.iter().any(|existing| {
                    if self.use_case_sensitive {
                        existing == base_name
                    } else {
                        existing.eq_ignore_ascii_case(base_name)
                    }
                });
                if !already_present {
                    entries.files.push(base_name.clone());
                }
            }
        }

        entries
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        if path.starts_with("bundled:///") {
            return self.base_fs().stat(path);
        }
        let key = self.to_path(path);
        if let Some(entry) = self
            .overlays
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
        {
            let name = tspath::get_base_file_name(&entry.file_name);
            return Some(FileInfo {
                name,
                size: entry.new_text.len() as i64,
                mode: FileMode::None,
                mod_time: None,
            });
        }
        if let Some(sf) = self.original_program.get_source_file_by_path(&key) {
            let name = tspath::get_base_file_name(sf.file_name());
            return Some(FileInfo {
                name,
                size: sf.text().len() as i64,
                mode: FileMode::None,
                mod_time: None,
            });
        }
        if let Some(info) = self.base_fs().stat(path) {
            return Some(info);
        }
        if self.overlay_dirs.contains(&key) {
            let norm = tspath::get_normalized_absolute_path(path, &self.current_directory);
            let name = tspath::get_base_file_name(&norm);
            return Some(FileInfo {
                name,
                size: 0,
                mode: FileMode::Dir,
                mod_time: None,
            });
        }
        None
    }

    fn realpath(&self, path: &str) -> String {
        if path.starts_with("bundled:///") {
            return self.base_fs().realpath(path);
        }
        let key = self.to_path(path);
        if let Some(entry) = self
            .overlays
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
        {
            if self.base_fs().file_exists(path) {
                return self.base_fs().realpath(path);
            }
            return entry.file_name.clone();
        }
        self.base_fs().realpath(path)
    }
}

/// `CompilerHost` wrapper mirroring Angular's `UpdatedProgramHost` in `ts_create_program_driver.ts`:
/// copies per-file shim metadata onto re-parsed shim `SourceFile`s and tags user `.ts` files via
/// [`ShimReferenceTagger`] so `Program::reuse_program` and `new_program` preserve per-file shim
/// `referencedFiles` links.
struct UpdatedProgramHost {
    inner: Arc<dyn CompilerHost>,
    original_program: &'static Program,
    old_program: Mutex<Option<&'static Program>>,
    all_overlay_paths: FxHashSet<Path>,
    changed_overlay_paths: FxHashSet<Path>,
    shim_suffixes: Vec<String>,
    shim_tagger: Mutex<ShimReferenceTagger>,
    reuse_original_source_files: bool,
}

impl UpdatedProgramHost {
    #[allow(clippy::too_many_arguments)]
    fn new(
        inner: Arc<dyn CompilerHost>,
        original_program: &'static Program,
        old_program: &'static Program,
        all_overlay_paths: FxHashSet<Path>,
        changed_overlay_paths: FxHashSet<Path>,
        shim_extension_prefixes: &[String],
        shim_suffixes: Vec<String>,
        reuse_original_source_files: bool,
    ) -> Self {
        Self {
            inner,
            original_program,
            old_program: Mutex::new(Some(old_program)),
            all_overlay_paths,
            changed_overlay_paths,
            shim_suffixes,
            shim_tagger: Mutex::new(ShimReferenceTagger::new(shim_extension_prefixes)),
            reuse_original_source_files,
        }
    }

    fn is_shim_path(&self, file_name: &str) -> bool {
        self.shim_suffixes.iter().any(|suffix| {
            file_name.len() >= suffix.len()
                && file_name[file_name.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
        })
    }

    fn should_tag_source_file(&self, sf: P<SourceFile>, delegate_sf: Option<P<SourceFile>>) -> bool {
        if self.shim_suffixes.is_empty()
            || sf.is_declaration_file()
            || is_shim(sf)
            || self.is_shim_path(sf.file_name())
            || !is_non_declaration_ts_path(sf.file_name())
        {
            return false;
        }

        if delegate_sf.is_some_and(|orig| {
            is_extended(orig) && sf_extension_data(orig).tagged_reference_files.is_some()
        }) {
            return true;
        }

        let sf_path = if is_file_system_configured() {
            absolute_from_source_file(&sf)
        } else {
            AbsoluteFsPath::try_new(sf.file_name())
                .unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(sf.file_name()))
        };
        self.shim_suffixes.iter().all(|suffix| {
            let shim_name = make_shim_file_name(&sf_path, suffix);
            self.inner.fs().file_exists(shim_name.as_str())
        })
    }

    fn post_program_creation_cleanup(&self) {
        self.shim_tagger
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .finalize();
        *self
            .old_program
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

impl CompilerHost for UpdatedProgramHost {
    fn fs(&self) -> &dyn FS {
        self.inner.fs()
    }

    fn default_library_path(&self) -> &str {
        self.inner.default_library_path()
    }

    fn get_current_directory(&self) -> &str {
        self.inner.get_current_directory()
    }

    fn trace(&self, msg: &'static Message, args: &[&dyn Display]) {
        self.inner.trace(msg, args);
    }

    fn get_source_file(&self, opts: SourceFileParseOptions) -> Option<P<SourceFile>> {
        let delegate_sf = self
            .original_program
            .get_source_file_by_path(&opts.path)
            .map(|sf| sf.canonical_source_file().unwrap_or(sf));

        // Reuse already-parsed `SourceFile`s:
        // 1. All `.d.ts` / `bundled:///` files from `original_program` (never shim-tagged).
        // 2. Unchanged non-overlay user `.ts` files from `old_program` once `old_program` is
        //    distinct from `original_program` (preserving untagged `referenced_files` on
        //    `original_program` while `new_prog` is tagged for `getReuseTsProgram()`).
        // 3. Unchanged `.ngtypecheck.ts` / inline overlay files from `old_program`.
        let old_program_opt = *self
            .old_program
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !self.all_overlay_paths.contains(&opts.path) {
            if let Some(orig) = delegate_sf
                && orig.canonical_source_file().is_none()
                && (orig.is_declaration_file()
                    || opts.file_name.starts_with("bundled:///")
                    || self.reuse_original_source_files)
            {
                return Some(orig);
            }
            if let Some(old_prog) = old_program_opt
                && !std::ptr::eq(old_prog, self.original_program)
                && let Some(old_user_sf) = old_prog
                    .get_source_file_by_path(&opts.path)
                    .map(|sf| sf.canonical_source_file().unwrap_or(sf))
                && old_user_sf.canonical_source_file().is_none()
                && delegate_sf.is_some_and(|orig| old_user_sf.text() == orig.text())
            {
                if let Some(orig) = delegate_sf {
                    copy_file_shim_data(orig, old_user_sf);
                }
                if self.should_tag_source_file(old_user_sf, delegate_sf) {
                    self.shim_tagger
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .tag(old_user_sf);
                }
                return Some(old_user_sf);
            }
        } else if !self.changed_overlay_paths.contains(&opts.path)
            && let Some(old_prog) = old_program_opt
            && let Some(old_shim) = old_prog
                .get_source_file_by_path(&opts.path)
                .map(|sf| sf.canonical_source_file().unwrap_or(sf))
            && old_shim.canonical_source_file().is_none()
        {
            if let Some(orig) = delegate_sf {
                copy_file_shim_data(orig, old_shim);
            }
            if self.should_tag_source_file(old_shim, delegate_sf) {
                self.shim_tagger
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .tag(old_shim);
            }
            return Some(old_shim);
        }

        let sf = if !self.all_overlay_paths.contains(&opts.path)
            && let Some(orig) = delegate_sf
        {
            tsrs_ast::use_id_blocks();
            let script_kind = tsrs_core::ensure_script_kind_from_file_name(&opts.file_name);
            tsrs_parser::parse_source_file(opts, orig.text(), script_kind)
        } else {
            self.inner.get_source_file(opts)?
        };
        if let Some(orig) = delegate_sf {
            copy_file_shim_data(orig, sf);
        }
        if self.should_tag_source_file(sf, delegate_sf) {
            self.shim_tagger
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .tag(sf);
        }
        Some(sf)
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
    ) -> Option<P<ParsedCommandLine>> {
        self.inner.get_resolved_project_reference(file_name, path)
    }
}

/// Updates a `tsrs_compiler::Program` instance with a new in-memory `Program` incorporating
/// template type-checking shim (`.ngtypecheck.ts`) and inline TCB changes.
///
/// Mirrors `TsCreateProgramDriver` in
/// `@angular/compiler-cli/src/ngtsc/program_driver/src/ts_create_program_driver.ts`.
pub struct TsCreateProgramDriver {
    original_program: &'static Program,
    original_host: Arc<dyn CompilerHost>,
    options: CompilerOptions,
    shim_extension_prefixes: Vec<String>,
    shim_suffixes: Vec<String>,
    inlining_mode: InliningMode,
    /// Active overlay files keyed by insertion-ordered `AbsoluteFsPath`.
    overlays: IndexMap<AbsoluteFsPath, Arc<OverlayFile>>,
    /// Most recent `OverlayVfs` attached to `self.program` so one-shot mode can release its
    /// retained `.ngtypecheck.ts` source strings once `tc_program` finishes parsing & checking.
    last_overlay_vfs: Option<Arc<OverlayVfs>>,
    /// Latest type-checking `Program` incorporating `overlays`.
    program: &'static Program,
    /// Derived type-check `Program` addresses created by this driver (distinct from `original_program`)
    /// so `release_type_check_program` can free their `CheckerPool` arena regions once diagnostics complete.
    owned_tc_programs: FxHashSet<usize>,
    /// Leaked `ProcessedFiles` + `ProjectReferenceFileMapper` (`loader_host`) pairs allocated by
    /// `new_program` inside `update_files`, freed once all derived `owned_tc_programs` are released.
    owned_tc_shared_data: Vec<tsrs_compiler::SharedProgramData>,
    /// When `true`, unchanged user `.ts` `SourceFile` ASTs from `original_program` are shared
    /// directly without re-parsing or mutating `referenced_files` shim tags (used in multi-core
    /// whole-program compilations where all `.ngtypecheck.ts` shims are explicit root files).
    reuse_original_source_files: bool,
}

impl TsCreateProgramDriver {
    /// Creates a new [`TsCreateProgramDriver`] from an initial `Program`, `CompilerHost`,
    /// `CompilerOptions`, and per-file shim extension prefixes (e.g. `vec!["ngtypecheck".into()]`).
    pub fn new(
        original_program: &'static Program,
        original_host: Arc<dyn CompilerHost>,
        options: CompilerOptions,
        shim_extension_prefixes: Vec<String>,
    ) -> Self {
        let shim_suffixes = shim_extension_prefixes
            .iter()
            .map(|prefix| format!(".{prefix}.ts"))
            .collect();
        Self {
            original_program,
            original_host,
            options,
            shim_extension_prefixes,
            shim_suffixes,
            inlining_mode: InliningMode::InlineOps,
            overlays: IndexMap::new(),
            last_overlay_vfs: None,
            program: original_program,
            owned_tc_programs: FxHashSet::default(),
            owned_tc_shared_data: Vec::new(),
            reuse_original_source_files: false,
        }
    }

    /// Convenience constructor deriving `original_host` and `options` directly from `original_program`.
    pub fn from_program(
        original_program: &'static Program,
        shim_extension_prefixes: Vec<String>,
    ) -> Self {
        let original_host = Arc::clone(original_program.host());
        let options = (*original_program.options()).clone();
        Self::new(
            original_program,
            original_host,
            options,
            shim_extension_prefixes,
        )
    }

    /// Convenience constructor accepting an [`NgtscCompilerHost`].
    pub fn from_ngtsc_host(
        original_program: &'static Program,
        host: &NgtscCompilerHost,
        shim_extension_prefixes: Vec<String>,
    ) -> Self {
        Self::new(
            original_program,
            host.tsrs_host(),
            host.options().clone(),
            shim_extension_prefixes,
        )
    }

    /// Configures [`InliningMode`] on this driver (defaults to [`InliningMode::InlineOps`]).
    #[must_use]
    pub fn with_inlining_mode(mut self, mode: InliningMode) -> Self {
        self.inlining_mode = mode;
        self
    }

    /// Mutably sets the [`InliningMode`] on this driver.
    pub fn set_inlining_mode(&mut self, mode: InliningMode) {
        self.inlining_mode = mode;
    }

    /// Enables direct zero-reparse sharing of unchanged user `.ts` `SourceFile` ASTs from
    /// `original_program` when building `tc_prog`.
    #[must_use]
    pub fn with_reuse_original_source_files(mut self, enable: bool) -> Self {
        self.reuse_original_source_files = enable;
        self
    }

    /// Returns the original user `Program` prior to any type-checking overlays.
    #[inline]
    pub fn original_program(&self) -> &'static Program {
        self.original_program
    }

    /// Returns the configured per-file shim extension prefixes (e.g. `["ngtypecheck"]`).
    #[inline]
    pub fn shim_extension_prefixes(&self) -> &[String] {
        &self.shim_extension_prefixes
    }

    /// Returns the number of active overlay files currently tracked by this driver.
    #[inline]
    pub fn overlay_count(&self) -> usize {
        self.overlays.len()
    }

    fn to_path(&self, file_name: &str) -> Path {
        tspath::to_path(
            file_name,
            self.original_host.get_current_directory(),
            self.original_host.fs().use_case_sensitive_file_names(),
        )
    }

    fn is_shim_path(&self, file_name: &str) -> bool {
        self.shim_suffixes.iter().any(|suffix| {
            file_name.len() >= suffix.len()
                && file_name[file_name.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
        })
    }

    fn build_root_file_names(&self) -> Vec<String> {
        let orig_cmd = self.original_program.command_line();
        let mut root_files: Vec<String> = orig_cmd.file_names().to_vec();
        let mut seen_paths: FxHashSet<Path> =
            root_files.iter().map(|f| self.to_path(f)).collect();

        // Preserve any per-file shims in `original_program` that are neither root files nor
        // reachable through a tagged user `SourceFile` in `original_program`.
        let any_tagged_in_orig = self.original_program.get_source_files().iter().any(|&sf| {
            is_extended(sf) && sf_extension_data(sf).tagged_reference_files.is_some()
        });
        if !any_tagged_in_orig {
            for &sf in self.original_program.get_source_files() {
                if self.is_shim_path(sf.file_name()) && seen_paths.insert(sf.path().clone()) {
                    root_files.push(sf.file_name().to_owned());
                }
            }
        }

        // Ensure any newly introduced overlay files not already present in `original_program`
        // are included in the root file list so `tsrs_compiler::new_program` discovers, binds,
        // and type-checks them in-memory.
        for entry in self.overlays.values() {
            let is_new_file = self
                .original_program
                .get_source_file_by_path(&entry.path)
                .is_none();
            if is_new_file
                && is_non_declaration_ts_path(&entry.file_name)
                && seen_paths.insert(entry.path.clone())
            {
                root_files.push(entry.file_name.clone());
            }
        }

        root_files
    }

    fn attach_original_file_metadata(&self, program: &'static Program) {
        for entry in self.overlays.values() {
            if entry.original_file.is_none() && entry.original_text.is_none() {
                continue;
            }
            if let Some(updated_sf) = program.get_source_file_by_path(&entry.path) {
                set_original_file_metadata(
                    updated_sf,
                    entry.original_file,
                    entry.original_text.clone(),
                );
            }
        }
    }
}

impl ProgramDriver for TsCreateProgramDriver {
    fn inlining_mode(&self) -> InliningMode {
        self.inlining_mode
    }

    fn get_program(&self) -> &'static Program {
        self.program
    }

    fn drop_one_shot_overlays(&mut self) {
        self.overlays = IndexMap::new();
        if let Some(vfs) = self.last_overlay_vfs.take() {
            vfs.clear_overlay_texts();
        }
    }

    fn release_type_check_program(&mut self, clear_overlays: bool) {
        if clear_overlays {
            self.drop_one_shot_overlays();
        } else if let Some(vfs) = self.last_overlay_vfs.take() {
            vfs.clear_overlay_texts();
        }
        if !self.reuse_original_source_files && !std::ptr::eq(self.program, self.original_program) {
            untag_all_ts_files(self.program);
        }
        let orig_addr = std::ptr::from_ref::<Program>(self.original_program) as usize;
        self.program = self.original_program;
        for addr in self.owned_tc_programs.drain() {
            if addr != orig_addr {
                // SAFETY: Every address in `owned_tc_programs` was produced by `new_program` or
                // `reuse_program` inside `TsCreateProgramDriver::update_files`, `UpdatedProgramHost`
                // cleared its temporary `old_program` pointer during `post_program_creation_cleanup`,
                // and `self.program` has been reset to `self.original_program`.
                unsafe {
                    tsrs_compiler::free_program(&*(addr as *const Program));
                }
            }
        }
        for shared in self.owned_tc_shared_data.drain(..) {
            // SAFETY: Every `Program` created by `new_program` (or derived from it via `reuse_program`)
            // in `owned_tc_programs` has been freed above, and `original_program`'s `SharedProgramData`
            // is never pushed into `owned_tc_shared_data`.
            unsafe {
                shared.free();
            }
        }
    }

    fn update_files(
        &mut self,
        contents: IndexMap<AbsoluteFsPath, FileUpdate>,
        update_mode: UpdateMode,
    ) {
        if contents.is_empty() {
            // If `UpdateMode::Incremental`, no changes are requested so nothing needs to happen.
            // If `UpdateMode::Complete`, we can skip rebuilding only when no active overlays exist.
            if update_mode != UpdateMode::Complete || self.overlays.is_empty() {
                return;
            }
        }

        if update_mode == UpdateMode::Complete {
            self.overlays.clear();
            if contents.is_empty() {
                self.program = self.original_program;
                return;
            }
        }

        let current_dir = self.original_host.get_current_directory();
        let mut changed_overlay_paths: FxHashSet<Path> =
            FxHashSet::with_capacity_and_hasher(contents.len(), rustc_hash::FxBuildHasher);

        for (abs_path, update) in contents {
            let normalized_name =
                tspath::get_normalized_absolute_path(abs_path.as_str(), current_dir);
            let path = self.to_path(&normalized_name);

            // Fast skip on incremental updates when an out-of-line shim's text is byte-for-byte
            // identical to the `SourceFile` already present in `self.program`.
            if update_mode == UpdateMode::Incremental
                && update.original_file.is_none()
                && update.original_text.is_none()
                && self
                    .program
                    .get_source_file_by_path(&path)
                    .is_some_and(|sf| sf.text() == update.new_text)
            {
                continue;
            }

            changed_overlay_paths.insert(path.clone());

            // Resolve `original_file` from `original_program` when `original_text` was supplied
            // without an explicit `P<SourceFile>` handle.
            let resolved_original_file = update.original_file.or_else(|| {
                update
                    .original_text
                    .as_ref()
                    .and_then(|_| self.original_program.get_source_file_by_path(&path))
            });

            self.overlays.insert(
                abs_path,
                Arc::new(OverlayFile {
                    file_name: normalized_name,
                    path,
                    new_text: update.new_text,
                    original_text: update.original_text,
                    original_file: resolved_original_file,
                }),
            );
        }

        if update_mode == UpdateMode::Incremental && changed_overlay_paths.is_empty() {
            return;
        }

        let is_single_update = changed_overlay_paths.len() == 1;
        let single_changed_path: Option<Path> =
            is_single_update.then(|| changed_overlay_paths.iter().next().cloned()).flatten();

        let mut overlay_map =
            FxHashMap::with_capacity_and_hasher(self.overlays.len(), rustc_hash::FxBuildHasher);
        let mut all_overlay_paths =
            FxHashSet::with_capacity_and_hasher(self.overlays.len(), rustc_hash::FxBuildHasher);
        for entry in self.overlays.values() {
            overlay_map.insert(entry.path.clone(), Arc::clone(entry));
            all_overlay_paths.insert(entry.path.clone());
        }

        let old_program = self.program;

        let overlay_vfs_concrete = Arc::new(OverlayVfs::new(
            self.original_program,
            Arc::clone(&self.original_host),
            overlay_map,
        ));
        self.last_overlay_vfs = Some(Arc::clone(&overlay_vfs_concrete));
        let overlay_vfs: Arc<dyn FS> = overlay_vfs_concrete;
        let base_updated_host = tsrs_compiler::new_cached_fs_compiler_host(
            current_dir,
            overlay_vfs,
            self.original_host.default_library_path(),
            None,
            None,
            self.original_host.content_mapper_project(),
        );
        let tagging_host = Arc::new(UpdatedProgramHost::new(
            base_updated_host,
            self.original_program,
            old_program,
            all_overlay_paths,
            changed_overlay_paths,
            &self.shim_extension_prefixes,
            self.shim_suffixes.clone(),
            self.reuse_original_source_files,
        ));
        let updated_host: Arc<dyn CompilerHost> = Arc::clone(&tagging_host) as Arc<dyn CompilerHost>;

        if !self.reuse_original_source_files {
            retag_all_ts_files(old_program);
        }

        let should_be_single_threaded =
            self.options.single_threaded.is_true() || self.original_program.single_threaded();

        let root_files = self.build_root_file_names();

        // Fast path: when updating a single file that already exists in `self.program` and the
        // root file list has not changed, attempt `Program::reuse_program` first so unchanged
        // `SourceFile`s and module resolutions are reused in place when structurally compatible.
        let can_try_single_file_reuse = (update_mode == UpdateMode::Incremental
            || std::ptr::eq(self.program, self.original_program))
            && is_single_update
            && self.program.single_threaded() == should_be_single_threaded
            && root_files == self.program.command_line().file_names();

        if can_try_single_file_reuse
            && let Some(ref changed_path) = single_changed_path
            && self.program.files_by_path().contains_key(changed_path)
        {
            let (reused_prog, _, reused) =
                self.program
                    .reuse_program(changed_path, Arc::clone(&updated_host), None, None);
            if reused && let Some(program) = reused_prog {
                tagging_host.post_program_creation_cleanup();
                if !self.reuse_original_source_files {
                    untag_all_ts_files(old_program);
                    retag_all_ts_files(program);
                }
                self.attach_original_file_metadata(program);
                if !std::ptr::eq(program, self.original_program) {
                    self.owned_tc_programs
                        .insert(std::ptr::from_ref::<Program>(program) as usize);
                }
                self.program = program;
                return;
            }
        }

        let mut compiler_options = self.options.clone();
        if should_be_single_threaded {
            compiler_options.single_threaded = Tristate::True;
        }

        let orig_cmd = self.original_program.command_line();
        let compare_paths_options = ComparePathsOptions {
            use_case_sensitive_file_names: self.original_host.fs().use_case_sensitive_file_names(),
            current_directory: current_dir.to_owned(),
        };
        let cmd = P::new(new_parsed_command_line(
            P::new(compiler_options),
            root_files,
            orig_cmd.project_references().to_vec(),
            compare_paths_options,
        ));

        let mut prog_opts = ProgramOptions::new(cmd, updated_host);
        prog_opts.single_threaded = if should_be_single_threaded {
            Tristate::True
        } else {
            self.options.single_threaded
        };
        prog_opts.canonical_diagnostics = false;
        prog_opts.checker_regions = true;
        prog_opts.checker_diagnostic_regions = true;
        prog_opts.checker_recycling = !should_be_single_threaded;
        prog_opts.regions = Some(Arc::new(tsrs_compiler::ProgramRegions::default()));

        let new_prog = new_program(&tsrs_core::Context::background(), prog_opts)
            .expect("background Context cannot be canceled");
        tagging_host.post_program_creation_cleanup();
        if !self.reuse_original_source_files {
            untag_all_ts_files(old_program);
            retag_all_ts_files(new_prog);
        }
        self.attach_original_file_metadata(new_prog);
        if !std::ptr::eq(new_prog, self.original_program) {
            self.owned_tc_programs
                .insert(std::ptr::from_ref::<Program>(new_prog) as usize);
            self.owned_tc_shared_data
                .push(tsrs_compiler::shared_program_data(new_prog));
        }
        self.program = new_prog;
    }
}
