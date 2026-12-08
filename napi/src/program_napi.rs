//! Stateful Incremental Angular TypeScript Project Compiler (`NgrsProgram`).

use super::*;

pub(crate) struct SendNgCompiler(Option<NgCompiler>);

// SAFETY: `SendNgCompiler` transfers exclusive ownership of `NgCompiler` between threads (never
// shared concurrently), adopting the current thread token before access or drop.
unsafe impl Send for SendNgCompiler {}

impl SendNgCompiler {
    pub(crate) fn new(compiler: NgCompiler) -> Self {
        Self(Some(compiler))
    }

    fn take(&mut self) -> Option<NgCompiler> {
        let mut comp = self.0.take()?;
        // SAFETY: Exclusive ownership is held by the caller.
        unsafe {
            comp.adopt_current_thread();
        }
        Some(comp)
    }
}

impl Drop for SendNgCompiler {
    fn drop(&mut self) {
        if let Some(mut comp) = self.0.take() {
            // SAFETY: Exclusive ownership is held during `Drop`.
            unsafe {
                comp.adopt_current_thread();
            }
            drop(comp);
        }
    }
}

pub(crate) type DeferredTypecheckJoinResult = (SendNgCompiler, Vec<NgrsDiagnostic>, i32);
pub(crate) type DeferredTypecheckReceiverSlot =
    Arc<Mutex<Option<std::sync::mpsc::Receiver<DeferredTypecheckJoinResult>>>>;
pub(crate) type DeferredTypecheckOutcomeSlot =
    Arc<Mutex<Option<(Option<SendNgCompiler>, Vec<NgrsDiagnostic>, i32)>>>;

/// Asynchronous libuv worker task awaiting completion of the background Rust template
/// type-checking OS thread without blocking the Node.js event loop while Rolldown bundles.
pub struct FinishDeferredTypecheckTask {
    rx_slot: DeferredTypecheckReceiverSlot,
    outcome_slot: DeferredTypecheckOutcomeSlot,
}

#[napi]
impl napi::Task for FinishDeferredTypecheckTask {
    type Output = Vec<NgrsDiagnostic>;
    type JsValue = Vec<NgrsDiagnostic>;

    fn compute(&mut self) -> napi::Result<Self::Output> {
        let rx_opt = self.rx_slot.lock().unwrap().take();
        if let Some(rx) = rx_opt {
            let (send_comp, diags, exit_code) = rx.recv().map_err(|_| {
                napi::Error::from_reason("Deferred Angular typecheck worker thread panicked.")
            })?;
            let stored_comp = send_comp.0.is_some().then_some(send_comp);
            *self.outcome_slot.lock().unwrap() = Some((stored_comp, diags.clone(), exit_code));
            return Ok(diags);
        }
        if let Some((_, diags, _)) = &*self.outcome_slot.lock().unwrap() {
            return Ok(diags.clone());
        }
        Ok(Vec::new())
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> napi::Result<Self::JsValue> {
        Ok(output)
    }
}

pub struct SendNgrsProgram(NgrsProgram);

// SAFETY: `SendNgrsProgram` transfers exclusive ownership of a freshly built `NgrsProgram` from
// its dedicated 64 MiB background OS thread to the Node.js main thread, adopting the current
// thread token before access or drop.
unsafe impl Send for SendNgrsProgram {}

impl SendNgrsProgram {
    fn into_inner(self) -> NgrsProgram {
        let mut prog = unsafe { std::ptr::read(&raw const self.0) };
        std::mem::forget(self);
        if let Some(ref mut comp) = prog.live_compiler {
            // SAFETY: Exclusive ownership is held on the resolving thread.
            unsafe {
                comp.adopt_current_thread();
            }
        }
        prog
    }
}

impl Drop for SendNgrsProgram {
    fn drop(&mut self) {
        if let Some(ref mut comp) = self.0.live_compiler {
            // SAFETY: Exclusive ownership is held during `Drop`.
            unsafe {
                comp.adopt_current_thread();
            }
        }
    }
}

/// Asynchronous N-API task awaiting completion of a dedicated 64 MiB Rust OS thread running
/// [`NgrsProgram::open`] concurrently with Node.js / Vite / Rolldown initialization.
pub struct OpenNgrsProgramTask {
    rx: Option<std::sync::mpsc::Receiver<napi::Result<SendNgrsProgram>>>,
}

#[napi]
impl napi::Task for OpenNgrsProgramTask {
    type Output = SendNgrsProgram;
    type JsValue = NgrsProgram;

    fn compute(&mut self) -> napi::Result<Self::Output> {
        let rx = self
            .rx
            .take()
            .ok_or_else(|| napi::Error::from_reason("OpenNgrsProgramTask polled twice."))?;
        rx.recv().map_err(|_| {
            napi::Error::from_reason("Background Angular compiler open thread panicked.")
        })?
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> napi::Result<Self::JsValue> {
        Ok(output.into_inner())
    }
}

// ============================================================================
// Stateful Incremental Project Compiler (`NgrsProgram`)
// ============================================================================

/// Stateful, incremental Angular TypeScript project compiler backed by [`OsFileSystem`] (with
/// in-memory output capture and optional `fileReplacements` overlay) for Vite dev-server and
/// `@ngrs/build` production builds.
#[napi]
pub struct NgrsProgram {
    tsconfig_path: String,
    project_file: AbsoluteFsPath,
    base_path: AbsoluteFsPath,
    base_norm: String,
    canon_base_norm: String,
    project_options: NgrsProgramOptions,
    os_fs: Arc<OsFileSystem>,
    overlay_fs: Arc<ProjectOverlayFileSystem>,
    fs_dyn: Arc<dyn FileSystem>,
    cached_config: ParsedConfiguration,
    has_explicit_files_list: bool,
    live_compiler: Option<NgCompiler>,
    prior_program: Option<&'static Program>,
    prior_state: Option<NgIncrementalState>,
    owned_main_programs: FxHashSet<usize>,
    owned_shared_program_data: FxHashMap<usize, tsrs_compiler::SharedProgramData>,
    file_versions: IndexMap<AbsoluteFsPath, String>,
    source_file_cache: Arc<Mutex<FxHashMap<String, P<SourceFile>>>>,
    canon_cache: Mutex<FxHashMap<String, String>>,
    cached_js: HashMap<String, Arc<str>>,
    cached_maps: HashMap<String, Arc<str>>,
    compiled_styles: Arc<Mutex<FxHashMap<String, Arc<str>>>>,
    sass_partials: Arc<Mutex<FxHashMap<String, Arc<[String]>>>>,
    sass_warnings: Arc<Mutex<IndexMap<String, Vec<NgrsDiagnostic>>>>,
    failed_external_sass: Arc<Mutex<FxHashSet<String>>>,
    emitted_dts_by_output_path: IndexMap<String, Option<String>>,
    source_to_output_path: HashMap<String, String>,
    diagnostics: Vec<NgrsDiagnostic>,
    ts_to_resources: HashMap<String, Vec<String>>,
    resource_to_owners: HashMap<String, Vec<String>>,
    hmr_updates: HashMap<String, String>,
    hmr_id_to_class: HashMap<String, ClassDeclaration>,
    file_to_hmr_ids: HashMap<String, Vec<String>>,
    defer_active: bool,
    deferred_rx: DeferredTypecheckReceiverSlot,
    deferred_outcome: DeferredTypecheckOutcomeSlot,
    cache_root_dir: String,
    disk_cache_enabled: bool,
    program_cache_key: String,
    was_restored_from_disk_cache: bool,
    needs_compiler_hydration: bool,
}

impl Drop for NgrsProgram {
    fn drop(&mut self) {
        let _ = self.reclaim_deferred_compiler();
        if let Some(mut comp) = self.live_compiler.take() {
            // SAFETY: Exclusive ownership is held during `Drop`.
            unsafe {
                comp.adopt_current_thread();
            }
            comp.release_type_check_program(true);
            drop(comp);
        }
        self.prior_program = None;
        self.prior_state = None;
        self.source_file_cache.lock().unwrap().clear();
        for addr in self.owned_main_programs.drain() {
            // SAFETY: `live_compiler`, `prior_program`, and `source_file_cache` have been dropped
            // above, so no external references to `addr` remain.
            unsafe {
                tsrs_compiler::free_program(&*(addr as *const Program));
            }
        }
        for (_, shared) in self.owned_shared_program_data.drain() {
            // SAFETY: Every `Program` sharing this `(processed, mapper)` pair was freed above.
            unsafe {
                shared.free();
            }
        }
        mimalloc_tuning::purge_all_threads();
    }
}

#[napi]
impl NgrsProgram {
    /// Opens an Angular project from `tsconfig.json` / `tsconfig.app.json` (or its directory) on
    /// disk, applies any `fileReplacements` / HMR / sourcemap / compilation-mode overrides, builds
    /// a TypeScript + Angular program, and caches initial emitted JS, `.d.ts`, diagnostics, and
    /// external template/style resource dependencies.
    #[napi(factory)]
    #[allow(clippy::needless_pass_by_value)]
    pub fn open(tsconfig_path: String, options: Option<NgrsProgramOptions>) -> napi::Result<Self> {
        Self::open_internal(tsconfig_path, options, false)
    }

    /// Asynchronously opens an Angular project on a dedicated 64 MiB Rust OS thread immediately
    /// upon invocation (overlapping with Node.js / Vite / Rolldown startup and `polyfills` graph
    /// resolution). When `defer_typecheck: true` is also enabled, the background type-checking
    /// worker starts immediately once initial Ivy JS emission completes.
    #[napi]
    pub fn open_async(
        tsconfig_path: String,
        options: Option<NgrsProgramOptions>,
    ) -> napi::Result<napi::bindgen_prelude::AsyncTask<OpenNgrsProgramTask>> {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("ngrs-open-program".to_owned())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                tsrs_ast::use_id_blocks();
                let res = Self::open_internal(tsconfig_path, options, false).map(SendNgrsProgram);
                let _ = tx.send(res);
            })
            .map_err(|e| {
                napi::Error::from_reason(format!("Failed to spawn compiler open thread: {e}"))
            })?;
        Ok(napi::bindgen_prelude::AsyncTask::new(OpenNgrsProgramTask {
            rx: Some(rx),
        }))
    }

    pub(crate) fn open_internal(
        tsconfig_path: String,
        options: Option<NgrsProgramOptions>,
        auto_start_deferred_typecheck: bool,
    ) -> napi::Result<Self> {
        mimalloc_tuning::configure_once();
        let os_fs = Arc::new(OsFileSystem::new());
        let resolved_paths = calc_project_file_and_base_path(&tsconfig_path, &*os_fs);
        if !os_fs.exists(&resolved_paths.project_file)
            || !os_fs
                .stat(&resolved_paths.project_file)
                .is_ok_and(|s| s.is_file())
        {
            return Err(napi::Error::from_reason(format!(
                "Cannot read tsconfig file '{}'.",
                resolved_paths.project_file
            )));
        }

        let project_options = options.unwrap_or_default();
        let is_one_shot = project_options.one_shot == Some(true);
        let overlay_fs = Arc::new(
            ProjectOverlayFileSystem::new(
                Arc::clone(&os_fs),
                &resolved_paths.base_path,
                project_options.file_replacements.as_deref().unwrap_or(&[]),
            )
            .map_err(napi::Error::from_reason)?,
        );
        if let Some(overrides) = &project_options.resource_overrides {
            overlay_fs.upsert_resource_overrides(&resolved_paths.base_path, overrides);
        }
        let fs_dyn: Arc<dyn FileSystem> = Arc::clone(&overlay_fs) as Arc<dyn FileSystem>;
        set_file_system(Arc::clone(&fs_dyn));

        let has_explicit_files_list =
            !is_one_shot && tsconfig_has_explicit_files(&resolved_paths.project_file, &*fs_dyn);
        let cached_config = load_project_configuration(
            &tsconfig_path,
            &project_options,
            &fs_dyn,
        );

        let defer_active = project_options.defer_typecheck == Some(true)
            && project_options.skip_typecheck != Some(true);
        let base_norm = normalize_forward_slashes(resolved_paths.base_path.as_str());
        let canon_base_norm = normalize_forward_slashes(
            canonicalize_with_existing_ancestor(&resolved_paths.base_path, &os_fs).as_str(),
        );
        let cache_root_dir = cached_config
            .ng_options
            .workspace_root
            .clone()
            .unwrap_or_else(|| resolved_paths.base_path.as_str().to_owned());
        let no_cache_env = std::env::var("NGRS_NO_CACHE")
            .ok()
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let has_initial_overrides = project_options
            .resource_overrides
            .as_ref()
            .is_some_and(|v| !v.is_empty());
        let disk_cache_enabled =
            !no_cache_env && !has_initial_overrides && cached_config.errors.is_empty();
        let program_cache_key = if disk_cache_enabled {
            compute_program_cache_key(
                &resolved_paths.project_file,
                &os_fs,
                &base_norm,
                &canon_base_norm,
                &cache_root_dir,
                &project_options,
                &cached_config,
            )
        } else {
            String::new()
        };

        let mut instance = Self {
            tsconfig_path,
            project_file: resolved_paths.project_file,
            base_path: resolved_paths.base_path,
            base_norm,
            canon_base_norm,
            project_options,
            os_fs,
            overlay_fs,
            fs_dyn,
            cached_config,
            has_explicit_files_list,
            live_compiler: None,
            prior_program: None,
            prior_state: None,
            owned_main_programs: FxHashSet::default(),
            owned_shared_program_data: FxHashMap::default(),
            file_versions: IndexMap::new(),
            source_file_cache: Arc::new(Mutex::new(FxHashMap::default())),
            canon_cache: Mutex::new(FxHashMap::default()),
            cached_js: HashMap::new(),
            cached_maps: HashMap::new(),
            compiled_styles: Arc::new(Mutex::new(FxHashMap::default())),
            sass_partials: Arc::new(Mutex::new(FxHashMap::default())),
            sass_warnings: Arc::new(Mutex::new(IndexMap::new())),
            failed_external_sass: Arc::new(Mutex::new(FxHashSet::default())),
            emitted_dts_by_output_path: IndexMap::new(),
            source_to_output_path: HashMap::new(),
            diagnostics: Vec::new(),
            ts_to_resources: HashMap::new(),
            resource_to_owners: HashMap::new(),
            hmr_updates: HashMap::new(),
            hmr_id_to_class: HashMap::new(),
            file_to_hmr_ids: HashMap::new(),
            defer_active,
            deferred_rx: Arc::new(Mutex::new(None)),
            deferred_outcome: Arc::new(Mutex::new(None)),
            cache_root_dir,
            disk_cache_enabled,
            program_cache_key,
            was_restored_from_disk_cache: false,
            needs_compiler_hydration: false,
        };

        if instance.disk_cache_enabled && instance.try_restore_from_disk_cache() {
            return Ok(instance);
        }

        let _ = instance.execute_compilation(None, false, &[], false, false);
        if auto_start_deferred_typecheck
            && defer_active
            && instance.failed_external_sass.lock().unwrap().is_empty()
        {
            instance.start_deferred_typecheck()?;
        }
        Ok(instance)
    }

    /// Spawns a dedicated 64 MiB Rust OS thread running full TypeScript + Angular template +
    /// extended diagnostics concurrently while Vite / Rolldown bundles emitted JavaScript.
    #[napi]
    pub fn start_deferred_typecheck(&mut self) -> napi::Result<()> {
        if self.project_options.skip_typecheck == Some(true) {
            self.defer_active = false;
            return Ok(());
        }
        if self.deferred_rx.lock().unwrap().is_some() {
            return Ok(());
        }
        self.defer_active = false;
        let Some(compiler) = self.live_compiler.take() else {
            return Ok(());
        };
        let pending_snapshot = self.prepare_deferred_snapshot(compiler.program());
        let is_one_shot = self.project_options.one_shot == Some(true);
        if is_one_shot {
            self.prior_program = None;
        }
        // Ensure no `NgIncrementalState` clone of `TraitData` lingers on the main thread while
        // `compiler` is owned by the background typecheck thread.
        self.prior_state = None;
        *self.deferred_outcome.lock().unwrap() = None;

        let fs_dyn = Arc::clone(&self.fs_dyn);
        let config_errors = self.cached_config.errors.clone();
        let pre_emit_diags = self.diagnostics.clone();
        let mut send_comp = SendNgCompiler::new(compiler);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);

        std::thread::Builder::new()
            .name("ngrs-deferred-typecheck".to_owned())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                set_file_system(Arc::clone(&fs_dyn));
                tsrs_ast::use_id_blocks();
                let mut comp = send_comp.take().expect("compiler present");
                let mut raw_diags = config_errors;
                raw_diags.extend(comp.get_diagnostics());
                // Immediately free the derived `.ngtypecheck.ts` `Program`, `TemplateTypeChecker`
                // state/overlays, and all `CheckerPool` arena regions on the background worker!
                comp.release_type_check_program(true);
                if !is_one_shot {
                    mimalloc_tuning::purge_all_threads();
                }
                let mut diags = deduplicate_napi_diagnostics(&raw_diags, &*fs_dyn);
                if !pre_emit_diags.is_empty() {
                    let mut seen: FxHashSet<(i32, String, Option<String>, Option<u32>, Option<u32>)> =
                        diags
                            .iter()
                            .map(|d| (d.code, d.message.clone(), d.file.clone(), d.line, d.column))
                            .collect();
                    for pre in pre_emit_diags {
                        let key = (
                            pre.code,
                            pre.message.clone(),
                            pre.file.clone(),
                            pre.line,
                            pre.column,
                        );
                        if seen.insert(key) {
                            diags.push(pre);
                        }
                    }
                }
                let has_any_error = diags.iter().any(|d| d.category == "error");
                if !has_any_error
                    && let Some(pending) = pending_snapshot
                {
                    finalize_and_persist_snapshot(pending, &diags);
                }
                let exit_code = i32::from(has_any_error);
                // Keep `comp` alive inside `SendNgCompiler` rather than dropping its AST/checker
                // arenas on the hot build critical path (avoiding allocator lock contention with
                // Rolldown / Brotli; freed on `NgrsProgram::drop` or instant OS exit in CLI).
                let _ = tx.send((SendNgCompiler::new(comp), diags, exit_code));
            })
            .map_err(|e| napi::Error::from_reason(format!("Failed to spawn typecheck thread: {e}")))?;

        *self.deferred_rx.lock().unwrap() = Some(rx);
        Ok(())
    }

    /// Synchronously joins any in-flight deferred typecheck thread and returns all diagnostics.
    #[napi]
    pub fn finish_deferred_typecheck(&mut self) -> napi::Result<Vec<NgrsDiagnostic>> {
        if self.defer_active {
            self.start_deferred_typecheck()?;
        }
        self.reclaim_deferred_compiler()?;
        Ok(self.diagnostics.clone())
    }

    /// Returns a `Promise<NgrsDiagnostic[]>` that joins the background Rust typecheck OS thread on
    /// libuv's worker pool without blocking the Node.js main thread while Rolldown finishes bundling.
    #[napi]
    pub fn finish_deferred_typecheck_async(
        &mut self,
    ) -> napi::Result<napi::bindgen_prelude::AsyncTask<FinishDeferredTypecheckTask>> {
        if self.defer_active {
            self.start_deferred_typecheck()?;
        }
        Ok(napi::bindgen_prelude::AsyncTask::new(
            FinishDeferredTypecheckTask {
                rx_slot: Arc::clone(&self.deferred_rx),
                outcome_slot: Arc::clone(&self.deferred_outcome),
            },
        ))
    }

    fn reclaim_deferred_compiler(&mut self) -> napi::Result<()> {
        let rx_opt = self.deferred_rx.lock().unwrap().take();
        if let Some(rx) = rx_opt {
            let (mut send_comp, diags, _) = rx.recv().map_err(|_| {
                napi::Error::from_reason("Deferred Angular typecheck worker thread panicked.")
            })?;
            self.diagnostics.clone_from(&diags);
            if let Some(comp) = send_comp.take() {
                self.prior_program = Some(comp.program());
                self.prior_state = None;
                self.live_compiler = Some(comp);
                self.prune_retired_programs();
            }
            return Ok(());
        }

        let outcome_opt = self.deferred_outcome.lock().unwrap().take();
        if let Some((send_comp_opt, diags, _)) = outcome_opt {
            self.diagnostics.clone_from(&diags);
            if let Some(mut send_comp) = send_comp_opt
                && let Some(comp) = send_comp.take()
            {
                self.prior_program = Some(comp.program());
                self.prior_state = None;
                self.live_compiler = Some(comp);
                self.prune_retired_programs();
            }
        }
        Ok(())
    }

    /// Looks up cached emitted JavaScript for `file_path` (accepting `.ts`/`.tsx`/`.mts`/`.cts`
    /// source paths, `.js`/`.mjs`/`.cjs` output paths, relative paths, symlinked or canonical
    /// `realpath` paths, and Vite module IDs with `?` query suffixes).
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_emitted_js(&self, file_path: String) -> Option<String> {
        let stripped = strip_query_and_hash(&file_path);
        if !stripped.is_empty() && self.os_fs.is_rooted(stripped) {
            let norm_fast = normalize_forward_slashes(stripped);
            if let Some(js) = self.cached_js.get(&norm_fast) {
                if let Some(map_json) = self.cached_maps.get(&norm_fast) {
                    return Some(attach_inline_source_map_json(js, map_json));
                }
                return Some(js.to_string());
            }
        }
        for candidate in self.lookup_keys_for_path(&file_path) {
            if let Some(js) = self.cached_js.get(&candidate) {
                if let Some(map_json) = self.cached_maps.get(&candidate) {
                    return Some(attach_inline_source_map_json(js, map_json));
                }
                return Some(js.to_string());
            }
        }
        None
    }

    /// Returns separated `{ code, map }` for `file_path` directly without Base64 encoding or regex
    /// extraction on the JavaScript side.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_emitted_module(&self, file_path: String) -> Option<EmittedModule> {
        let stripped = strip_query_and_hash(&file_path);
        if !stripped.is_empty() && self.os_fs.is_rooted(stripped) {
            let norm_fast = normalize_forward_slashes(stripped);
            if let Some(js) = self.cached_js.get(&norm_fast) {
                let map = self.cached_maps.get(&norm_fast).map(ToString::to_string);
                return Some(EmittedModule {
                    code: js.to_string(),
                    map,
                });
            }
        }
        for candidate in self.lookup_keys_for_path(&file_path) {
            if let Some(js) = self.cached_js.get(&candidate) {
                let map = self.cached_maps.get(&candidate).map(ToString::to_string);
                return Some(EmittedModule {
                    code: js.to_string(),
                    map,
                });
            }
        }
        None
    }

    /// Returns only the emitted JavaScript `code` for `file_path` without cloning or
    /// Base64-encoding source maps across N-API.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_emitted_code(&self, file_path: String) -> Option<String> {
        let stripped = strip_query_and_hash(&file_path);
        if !stripped.is_empty() && self.os_fs.is_rooted(stripped) {
            let norm_fast = normalize_forward_slashes(stripped);
            if let Some(js) = self.cached_js.get(&norm_fast) {
                return Some(js.to_string());
            }
        }
        for candidate in self.lookup_keys_for_path(&file_path) {
            if let Some(js) = self.cached_js.get(&candidate) {
                return Some(js.to_string());
            }
        }
        None
    }

    /// Returns the compiled CSS text produced by native `grass_compiler` for `style_path`, if any.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_compiled_style_css(&self, style_path: String) -> Option<String> {
        let guard = self.compiled_styles.lock().unwrap();
        for candidate in self.lookup_keys_for_path(&style_path) {
            if let Some(css) = guard.get(&candidate) {
                return Some(css.to_string());
            }
        }
        None
    }

    /// Returns all SCSS/Sass partial paths (`@use` / `@forward` / `@import`) loaded while compiling
    /// `style_path` in Rust.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_sass_partials_for_style(&self, style_path: String) -> Vec<String> {
        let guard = self.sass_partials.lock().unwrap();
        for candidate in self.lookup_keys_for_path(&style_path) {
            if let Some(partials) = guard.get(&candidate) {
                return partials.to_vec();
            }
        }
        Vec::new()
    }

    /// Returns any external `.scss`/`.sass` file paths that could not be compiled natively by
    /// `grass_compiler` and require fallback compilation via JS `sass`.
    #[napi]
    pub fn get_uncompiled_external_sass_files(&self) -> Vec<String> {
        self.failed_external_sass
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect()
    }

    /// Returns the source `.ts` paths that currently have emitted JavaScript in cache without
    /// cloning JS or Base64 source-map payloads across N-API.
    #[napi]
    pub fn get_emitted_source_paths(&self) -> Vec<String> {
        self.source_to_output_path.keys().cloned().collect()
    }

    /// Returns only emitted `.d.ts` declaration files without cloning JavaScript or
    /// Base64-encoding source maps across N-API (used by `@ngrs/build:ng-packagr`).
    #[napi]
    pub fn get_all_emitted_dts_files(&self) -> Vec<EmittedDtsFile> {
        self.emitted_dts_by_output_path
            .iter()
            .filter_map(|(out_path, dts_opt)| {
                dts_opt.as_ref().map(|dts| EmittedDtsFile {
                    path: out_path.clone(),
                    dts: dts.clone(),
                })
            })
            .collect()
    }

    /// Returns all currently cached emitted JavaScript / `.d.ts` files for the project.
    #[napi]
    pub fn get_all_emitted_files(&self) -> Vec<EmittedFile> {
        self.emitted_dts_by_output_path
            .iter()
            .map(|(out_path, dts_opt)| {
                let keys = self.lookup_keys_for_path(out_path);
                let raw_js = keys
                    .iter()
                    .find_map(|k| self.cached_js.get(k).cloned())
                    .unwrap_or_else(|| Arc::from(""));
                let map_opt = keys.iter().find_map(|k| self.cached_maps.get(k).cloned());
                let full_js = if let Some(ref map_json) = map_opt
                    && !raw_js.is_empty()
                    && !raw_js.contains("sourceMappingURL=")
                {
                    attach_inline_source_map_json(&raw_js, map_json)
                } else {
                    raw_js.to_string()
                };
                EmittedFile {
                    path: out_path.clone(),
                    js: full_js,
                    dts: dts_opt.clone(),
                }
            })
            .collect()
    }

    /// Returns diagnostics from the most recent compilation (`open` or `rebuild`).
    #[napi]
    pub fn get_diagnostics(&mut self) -> Vec<NgrsDiagnostic> {
        let _ = self.reclaim_deferred_compiler();
        self.diagnostics.clone()
    }

    /// Returns absolute paths of external template and stylesheet resources (`.html`, `.css`,
    /// `.scss`, etc.) referenced by a `.ts` component file.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_resource_dependencies(&self, file_path: String) -> Vec<String> {
        for candidate in self.lookup_keys_for_path(&file_path) {
            if let Some(deps) = self.ts_to_resources.get(&candidate) {
                return deps.clone();
            }
        }
        Vec::new()
    }

    /// Returns absolute `.ts` component file paths referencing `resource_path` via `templateUrl`,
    /// `styleUrl`, or `styleUrls`.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_owners_for_resource(&self, resource_path: String) -> Vec<String> {
        for candidate in self.lookup_keys_for_path(&resource_path) {
            if let Some(owners) = self.resource_to_owners.get(&candidate) {
                return owners.clone();
            }
        }
        Vec::new()
    }

    /// Alias for [`Self::get_owners_for_resource`] returning `.ts` component files affected when
    /// `resource_path` changes.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_affected_components_for_resource(&self, resource_path: String) -> Vec<String> {
        self.get_owners_for_resource(resource_path)
    }

    /// Returns all unique external template and stylesheet resource paths referenced across the
    /// project.
    #[napi]
    pub fn get_all_resources(&self) -> Vec<String> {
        let mut seen = IndexSet::new();
        for deps in self.ts_to_resources.values() {
            for dep in deps {
                seen.insert(dep.clone());
            }
        }
        seen.into_iter().collect()
    }

    /// Registers in-memory preprocessed resource contents (e.g. `.scss` / `.sass` stylesheets
    /// compiled to CSS via Dart Sass) so subsequent [`Self::rebuild`] calls encapsulate the
    /// preprocessed CSS directly.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn set_resource_overrides(&self, files: Vec<VirtualFile>) {
        self.overlay_fs
            .upsert_resource_overrides(&self.base_path, &files);
    }

    /// Clears all in-memory resource overrides registered via [`Self::set_resource_overrides`].
    #[napi]
    pub fn clear_resource_overrides(&self) {
        self.overlay_fs.clear_resource_overrides();
    }

    /// Returns `true` when this [`NgrsProgram`] instance satisfied its initial open directly from
    /// `.angular/cache/ngrs-cache.bin` without running cold TypeScript/Angular compilation.
    #[napi]
    pub fn is_restored_from_disk_cache(&self) -> bool {
        self.was_restored_from_disk_cache
    }

    /// Returns the ESM HMR metadata update module (`export default function ...`) for `hmr_id`
    /// (accepting either the URL-encoded or decoded `file@ClassName` component ID) when `hmr` is
    /// enabled.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_hmr_update_module(&mut self, hmr_id: String) -> Option<String> {
        if let Some(cached) = self.hmr_updates.get(&hmr_id) {
            return Some(cached.clone());
        }
        if self.needs_compiler_hydration && self.live_compiler.is_none() {
            let _ = self.execute_compilation(None, false, &[], false, false);
            if let Some(cached) = self.hmr_updates.get(&hmr_id) {
                return Some(cached.clone());
            }
        }
        let class_decl = self.hmr_id_to_class.get(&hmr_id).cloned()?;
        let _ = self.reclaim_deferred_compiler();
        set_file_system(Arc::clone(&self.fs_dyn));
        let update_js = self
            .live_compiler
            .as_mut()?
            .emit_hmr_update_module(&class_decl)?;
        let decoded = percent_decode_str(&hmr_id);
        let encoded = if decoded == hmr_id {
            self.file_to_hmr_ids
                .values()
                .flatten()
                .find(|enc| percent_decode_str(enc) == decoded)
                .cloned()
                .unwrap_or_else(|| hmr_id.clone())
        } else {
            hmr_id
        };
        self.hmr_updates.insert(encoded, update_js.clone());
        self.hmr_updates.insert(decoded, update_js.clone());
        Some(update_js)
    }

    /// Returns the encoded Angular HMR component IDs (`file%40ClassName`) declared in `file_path`
    /// when `hmr` is enabled.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_hmr_ids_for_file(&self, file_path: String) -> Vec<String> {
        for candidate in self.lookup_keys_for_path(&file_path) {
            if let Some(ids) = self.file_to_hmr_ids.get(&candidate) {
                return ids.clone();
            }
        }
        Vec::new()
    }

    /// Incrementally recompiles the project after `changed_files` (`.ts`, `.html`, `.css`, `.scss`,
    /// `fileReplacements` targets, or `tsconfig.json`) are modified on disk, updating cached JS,
    /// `.d.ts`, diagnostics, and resource dependency graphs.
    #[napi]
    #[allow(clippy::needless_pass_by_value)]
    pub fn rebuild(&mut self, changed_files: Vec<String>) -> RebuildResult {
        let _ = self.reclaim_deferred_compiler();
        set_file_system(Arc::clone(&self.fs_dyn));

        let mut modified_resources: FxHashSet<String> = FxHashSet::default();
        let mut changed_ts_files: Vec<String> = Vec::new();
        let mut any_ts_or_config_change = false;
        let mut needs_config_reload = false;
        let mut reset_incremental = false;

        let project_keys = self.lookup_keys_for_path(self.project_file.as_str());

        if changed_files.is_empty() {
            // When no explicit paths are supplied, scan tracked files for disk content changes.
            let existing_roots = self.cached_config.root_names.clone();
            for root in &existing_roots {
                if self.refresh_ts_file_if_changed(root) {
                    push_unique_string(&mut changed_ts_files, root.clone());
                    any_ts_or_config_change = true;
                }
            }
            for res_key in self.resource_to_owners.keys() {
                modified_resources.insert(res_key.clone());
            }
        } else {
            let known_roots: FxHashSet<String> = self
                .cached_config
                .root_names
                .iter()
                .flat_map(|r| self.lookup_keys_for_path(r))
                .collect();

            for raw in &changed_files {
                let clean = strip_query_and_hash(raw);
                if clean.is_empty() {
                    continue;
                }
                let keys = self.lookup_keys_for_path(clean);

                if keys.iter().any(|k| {
                    project_keys.contains(k)
                        || k.ends_with("/tsconfig.json")
                        || (Path::new(k)
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                            && k.contains("tsconfig"))
                }) {
                    needs_config_reload = true;
                    reset_incremental = true;
                    any_ts_or_config_change = true;
                    continue;
                }

                // Expand `fileReplacements` `with` targets back to their logical `replace` files!
                let mut replaced_targets = Vec::new();
                for key in &keys {
                    let key_abs = AbsoluteFsPath::new_unchecked(key.clone());
                    if let Some(mapped_replaces) = self.overlay_fs.replaces_for_with(&key_abs) {
                        for rep_abs in mapped_replaces {
                            replaced_targets.push(rep_abs.as_str().to_owned());
                        }
                    }
                }
                for rep_path in replaced_targets {
                    self.invalidate_ts_path(&rep_path);
                    push_unique_string(&mut changed_ts_files, rep_path);
                    any_ts_or_config_change = true;
                }

                let primary = &keys[0];
                if is_non_dts_ts_source_path(primary) {
                    for k in &keys {
                        self.invalidate_ts_path(k);
                    }
                    push_unique_string(&mut changed_ts_files, primary.clone());
                    let abs_primary = AbsoluteFsPath::new_unchecked(primary.clone());
                    let exists_now = self.fs_dyn.exists(&abs_primary);
                    let was_known_root = keys.iter().any(|k| known_roots.contains(k));
                    if (!exists_now && was_known_root)
                        || (exists_now && !was_known_root && !self.has_explicit_files_list)
                    {
                        needs_config_reload = true;
                    }
                    any_ts_or_config_change = true;
                } else if is_dts_file_path(primary) {
                    for k in &keys {
                        self.evict_cached_source_file(k);
                    }
                    reset_incremental = true;
                    any_ts_or_config_change = true;
                }

                if is_component_resource_path(primary)
                    || keys.iter().any(|k| self.resource_to_owners.contains_key(k))
                {
                    for k in &keys {
                        modified_resources.insert(k.clone());
                        // Also include exact resource dependency paths owned by matching components
                        // so `IncrementalCompilation` matches regardless of symlink spelling.
                        if let Some(owners) = self.resource_to_owners.get(k) {
                            for owner in owners {
                                if let Some(owner_deps) = self.ts_to_resources.get(owner) {
                                    for dep in owner_deps {
                                        let dep_keys = self.lookup_keys_for_path(dep);
                                        if dep_keys.iter().any(|dk| keys.contains(dk)) {
                                            modified_resources.insert(dep.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else if !is_non_dts_ts_source_path(primary) && !is_dts_file_path(primary) {
                    any_ts_or_config_change = true;
                }
            }
        }

        if reset_incremental {
            self.live_compiler = None;
            self.prior_program = None;
            self.prior_state = None;
            self.file_versions.clear();
            self.source_file_cache.lock().unwrap().clear();
            self.canon_cache.lock().unwrap().clear();
            self.prune_retired_programs();
        }

        if needs_config_reload {
            self.has_explicit_files_list =
                tsconfig_has_explicit_files(&self.project_file, &*self.fs_dyn);
            self.cached_config = load_project_configuration(
                &self.tsconfig_path,
                &self.project_options,
                &self.fs_dyn,
            );
        }

        let only_resources_changed = !any_ts_or_config_change
            && !modified_resources.is_empty()
            && self.live_compiler.is_some();
        let mod_opt = (!modified_resources.is_empty()).then_some(modified_resources);

        self.execute_compilation(
            mod_opt,
            only_resources_changed,
            &changed_ts_files,
            needs_config_reload,
            true,
        )
    }

    fn lookup_keys_for_path(&self, raw_path: &str) -> Vec<String> {
        let stripped = strip_query_and_hash(raw_path);
        if stripped.is_empty() {
            return Vec::new();
        }

        let mut out = Vec::with_capacity(2);
        let resolved = if self.os_fs.is_rooted(stripped) {
            self.os_fs.resolve(&[stripped])
        } else {
            let from_base = self.os_fs.resolve(&[self.base_path.as_str(), stripped]);
            if self.fs_dyn.exists(&from_base) {
                from_base
            } else {
                let from_pwd = self.os_fs.resolve(&[stripped]);
                if self.fs_dyn.exists(&from_pwd) {
                    from_pwd
                } else {
                    from_base
                }
            }
        };

        let resolved_norm = normalize_forward_slashes(resolved.as_str());
        let canonical_norm = if let Some(cached) = self.canon_cache.lock().unwrap().get(&resolved_norm).cloned() {
            cached
        } else {
            let canonical = canonicalize_with_existing_ancestor(&resolved, &self.os_fs);
            let norm = normalize_forward_slashes(canonical.as_str());
            self.canon_cache
                .lock()
                .unwrap()
                .insert(resolved_norm.clone(), norm.clone());
            norm
        };

        push_unique_string(&mut out, resolved_norm);
        push_unique_string(&mut out, canonical_norm.clone());
        if self.base_norm != self.canon_base_norm
            && let Some(rest) = canonical_norm.strip_prefix(self.canon_base_norm.as_str())
            && (rest.is_empty() || rest.starts_with('/'))
        {
            push_unique_string(&mut out, format!("{}{rest}", self.base_norm));
        }

        out
    }

    fn evict_cached_source_file(&self, path: &str) {
        let norm = normalize_forward_slashes(path);
        self.source_file_cache.lock().unwrap().remove(&norm);
    }

    fn invalidate_ts_path(&mut self, path: &str) {
        self.evict_cached_source_file(path);
        let abs = self.fs_dyn.resolve(&[path]);
        if let Ok(content) = self.fs_dyn.read_file(&abs) {
            let fp = fingerprint_source_text(&content);
            self.file_versions.insert(abs.clone(), fp.clone());
            let canon = canonicalize_with_existing_ancestor(&abs, &self.os_fs);
            if canon != abs {
                self.file_versions.insert(canon, fp);
            }
        } else {
            self.file_versions.shift_remove(&abs);
            let canon = canonicalize_with_existing_ancestor(&abs, &self.os_fs);
            self.file_versions.shift_remove(&canon);
        }
    }

    fn refresh_ts_file_if_changed(&mut self, path: &str) -> bool {
        let abs = self.fs_dyn.resolve(&[path]);
        let Ok(content) = self.fs_dyn.read_file(&abs) else {
            let existed = self.file_versions.shift_remove(&abs).is_some();
            if existed {
                for k in self.lookup_keys_for_path(path) {
                    self.evict_cached_source_file(&k);
                }
            }
            return existed;
        };
        let fp = fingerprint_source_text(&content);
        if self.file_versions.get(&abs) == Some(&fp) {
            return false;
        }
        for k in self.lookup_keys_for_path(path) {
            self.evict_cached_source_file(&k);
            self.file_versions
                .insert(AbsoluteFsPath::new_unchecked(k), fp.clone());
        }
        true
    }

    fn seed_missing_file_versions(&mut self, root_names: &[String]) {
        use rayon::prelude::*;
        let missing: Vec<AbsoluteFsPath> = root_names
            .iter()
            .map(|root| self.fs_dyn.resolve(&[root.as_str()]))
            .filter(|abs| !self.file_versions.contains_key(abs))
            .collect();
        if missing.is_empty() {
            return;
        }

        if missing.len() > 4 && self.project_options.single_threaded != Some(true) {
            let fs_dyn = &*self.fs_dyn;
            let entries: Vec<(AbsoluteFsPath, String)> = ngrs_ngtsc::worker_pool().install(|| {
                missing
                    .par_iter()
                    .filter_map(|abs| {
                        let content = fs_dyn.read_file(abs).ok()?;
                        let fp = fingerprint_source_text(&content);
                        Some((abs.clone(), fp))
                    })
                    .collect()
            });
            for (abs, fp) in entries {
                self.file_versions.insert(abs, fp);
            }
        } else {
            for abs in missing {
                if let Ok(content) = self.fs_dyn.read_file(&abs) {
                    let fp = fingerprint_source_text(&content);
                    self.file_versions.insert(abs, fp);
                }
            }
        }
    }

    fn sync_program_file_versions(&mut self, program: &Program) {
        for &sf in program.get_source_files() {
            if sf.is_declaration_file()
                || program.is_source_file_from_external_library(sf)
                || program.is_source_file_default_library(sf.path())
                || sf.file_name().ends_with(".ngtypecheck.ts")
            {
                continue;
            }
            let sf_abs = source_file_to_abs_path(&sf);
            if !self.file_versions.contains_key(&sf_abs) {
                let fp = fingerprint_source_text(sf.text());
                self.file_versions.insert(sf_abs, fp);
            }
        }
    }

    fn register_owned_main_program(&mut self, program: &'static Program) {
        self.owned_main_programs
            .insert(std::ptr::from_ref::<Program>(program) as usize);
        let proc_addr = std::ptr::from_ref(&**program) as usize;
        self.owned_shared_program_data
            .entry(proc_addr)
            .or_insert_with(|| tsrs_compiler::shared_program_data(program));
    }

    fn prune_retired_programs(&mut self) {
        if self.deferred_rx.lock().unwrap().is_some()
            || self.deferred_outcome.lock().unwrap().is_some()
        {
            return;
        }
        let mut keep: FxHashSet<usize> = FxHashSet::default();
        let mut keep_proc_addrs: FxHashSet<usize> = FxHashSet::default();
        if let Some(p) = self.prior_program {
            keep.insert(std::ptr::from_ref::<Program>(p) as usize);
            keep_proc_addrs.insert(std::ptr::from_ref(&**p) as usize);
        }
        if let Some(ref comp) = self.live_compiler {
            let main_p = comp.program();
            let cur_p = comp.get_current_program();
            keep.insert(std::ptr::from_ref::<Program>(main_p) as usize);
            keep.insert(std::ptr::from_ref::<Program>(cur_p) as usize);
            keep_proc_addrs.insert(std::ptr::from_ref(&**main_p) as usize);
            keep_proc_addrs.insert(std::ptr::from_ref(&**cur_p) as usize);
        }
        let retired: Vec<usize> = self
            .owned_main_programs
            .iter()
            .copied()
            .filter(|addr| !keep.contains(addr))
            .collect();
        let mut any_freed = !retired.is_empty();
        for addr in retired {
            self.owned_main_programs.remove(&addr);
            // SAFETY: Every address in `owned_main_programs` was created by `NgCompilerHost`,
            // `ProjectSourceFileCacheHost` and `PriorShimOverlayHost` cleared their temporary
            // `old_program` pointers immediately after program creation, and no live compiler or
            // prior_program references `addr`.
            unsafe {
                tsrs_compiler::free_program(&*(addr as *const Program));
            }
        }
        for &addr in &self.owned_main_programs {
            // SAFETY: `addr` is still live and retained in `keep`.
            let prog = unsafe { &*(addr as *const Program) };
            keep_proc_addrs.insert(std::ptr::from_ref(&**prog) as usize);
        }
        let retired_procs: Vec<usize> = self
            .owned_shared_program_data
            .keys()
            .copied()
            .filter(|proc_addr| !keep_proc_addrs.contains(proc_addr))
            .collect();
        for proc_addr in retired_procs {
            if let Some(shared) = self.owned_shared_program_data.remove(&proc_addr) {
                any_freed = true;
                // SAFETY: Every `Program` referencing `proc_addr` has been freed above.
                unsafe {
                    shared.free();
                }
            }
        }
        if any_freed && self.project_options.one_shot != Some(true) {
            mimalloc_tuning::purge_all_threads();
        }
    }

    fn execute_compilation(
        &mut self,
        modified_resources: Option<FxHashSet<String>>,
        only_resources_changed: bool,
        changed_ts_files: &[String],
        needs_config_reload: bool,
        collect_outputs: bool,
    ) -> RebuildResult {
        let config = self.cached_config.clone();
        if !config.errors.is_empty() && config.root_names.is_empty() {
            let exit_code = exit_code_from_result(&config.errors);
            let diagnostics = deduplicate_napi_diagnostics(&config.errors, &*self.fs_dyn);
            self.diagnostics.clone_from(&diagnostics);
            return RebuildResult {
                emitted_files: Vec::new(),
                diagnostics,
                exit_code,
            };
        }

        self.needs_compiler_hydration = false;
        let is_one_shot = self.project_options.one_shot == Some(true);
        let want_resources = !is_one_shot
            || self.project_options.track_resources == Some(true)
            || self.disk_cache_enabled;
        if !is_one_shot {
            self.seed_missing_file_versions(&config.root_names);
        }

        let modified_abs_set: Option<IndexSet<AbsoluteFsPath>> = modified_resources
            .as_ref()
            .map(|set| set.iter().map(|s| path_str_to_abs_path(s)).collect());

        let prev_live_compiler = self.live_compiler.take();
        let fallback_prior = self.prior_program.take().zip(self.prior_state.take());
        let is_incremental_build = prev_live_compiler.is_some() || fallback_prior.is_some();

        self.failed_external_sass.lock().unwrap().clear();
        let mut compiler = if only_resources_changed
            && modified_abs_set.as_ref().is_some_and(|m| !m.is_empty())
            && let Some(prev_compiler) = prev_live_compiler
        {
            NgCompiler::from_ticket(
                resource_change_ticket(prev_compiler, modified_abs_set.unwrap_or_default()),
                config.ng_options.clone(),
            )
        } else {
            let inline_sass_transform = build_native_sass_resource_transform(
                self.project_options.inline_style_language.as_deref(),
                self.project_options
                    .style_include_paths
                    .as_deref()
                    .unwrap_or(&[]),
                self.project_options
                    .silence_sass_deprecations
                    .as_deref()
                    .unwrap_or(&[]),
                &self.base_path,
                self.disk_cache_enabled.then_some(self.cache_root_dir.as_str()),
                self.project_options.disable_native_external_sass == Some(true),
                self.disk_cache_enabled || (!is_one_shot && self.project_options.hmr != Some(false)),
                want_resources,
                Arc::clone(&self.overlay_fs),
                Arc::clone(&self.compiled_styles),
                Arc::clone(&self.sass_partials),
                Arc::clone(&self.sass_warnings),
                Arc::clone(&self.failed_external_sass),
            );
            let mut host = NgCompilerHost::wrap_with_resources(
                Arc::clone(&self.fs_dyn),
                config.root_names.iter().cloned(),
                &config.ng_options,
                modified_resources,
                inline_sass_transform,
            );

            let extracted_prior = if let Some(mut prev_comp) = prev_live_compiler {
                let old_prog = prev_comp.program();
                let old_tc_prog = prev_comp.get_current_program();
                let old_state = prev_comp.incremental_state();
                let (ts_diags, ng_diags) = prev_comp.take_diagnostic_caches();
                drop(prev_comp);
                Some((old_prog, Some(old_tc_prog), old_state, ts_diags, ng_diags))
            } else {
                fallback_prior.map(|(old_prog, old_state)| {
                    (
                        old_prog,
                        None,
                        old_state,
                        FxHashMap::default(),
                        FxHashMap::default(),
                    )
                })
            };

            if let Some((old_program, old_tc_program, old_state, prev_ts_diags, prev_ng_diags)) =
                extracted_prior
            {
                if let Some(shims) = old_state.prior_type_check_shim_texts()
                    && !shims.is_empty()
                {
                    host.set_prior_shim_texts(shims.clone());
                }
                if let Some(tc_prog) = old_tc_program {
                    host.set_prior_shim_program(tc_prog);
                }
                let caching_host = Arc::new(ProjectSourceFileCacheHost {
                    inner: host.effective_tsrs_host(),
                    cache: Arc::clone(&self.source_file_cache),
                    old_program: Mutex::new(Some(old_program)),
                    fs: Arc::clone(&self.fs_dyn),
                });
                host = host.with_custom_tsrs_host(Arc::clone(&caching_host) as Arc<dyn CompilerHost>);

                let reuse_candidate = if let Some(tc_prog) = old_tc_program
                    && !std::ptr::eq(tc_prog, old_program)
                    && old_program.command_line().file_names().len()
                        != tc_prog.command_line().file_names().len()
                    && old_program
                        .get_source_files()
                        .iter()
                        .filter(|sf| !sf.is_declaration_file())
                        .all(|&sf| {
                            tc_prog
                                .get_source_file_by_path(sf.path())
                                .is_some_and(|tsf| std::ptr::eq(&*tsf, &*sf))
                        })
                {
                    tc_prog
                } else {
                    old_program
                };

                let single_changed_owned = (!needs_config_reload && changed_ts_files.len() == 1)
                    .then(|| {
                        self.lookup_keys_for_path(&changed_ts_files[0])
                            .into_iter()
                            .find(|k| reuse_candidate.get_source_file(k).is_some())
                            .unwrap_or_else(|| changed_ts_files[0].clone())
                    });

                let new_program = host.create_or_reuse_program(
                    config.ng_options.ts_options,
                    Some(reuse_candidate),
                    single_changed_owned.as_deref(),
                );
                caching_host.clear_old_program();
                self.register_owned_main_program(new_program);
                self.sync_program_file_versions(new_program);
                let adapter = host.create_adapter(new_program, &config.ng_options);
                let ticket = incremental_from_state_ticket(
                    old_program,
                    old_state,
                    new_program,
                    Box::new(adapter),
                    Some(self.file_versions.clone()),
                    modified_abs_set,
                );
                let mut next_compiler = NgCompiler::from_ticket(ticket, config.ng_options.clone());
                if !needs_config_reload {
                    next_compiler.seed_incremental_diagnostic_caches(
                        old_program,
                        prev_ts_diags,
                        prev_ng_diags,
                    );
                }
                next_compiler
            } else if is_one_shot {
                let program = host.create_program(config.ng_options.ts_options);
                self.register_owned_main_program(program);
                let adapter = host.create_adapter(program, &config.ng_options);
                let ticket = fresh_compilation_ticket(program, Box::new(adapter), None);
                NgCompiler::from_ticket(ticket, config.ng_options.clone())
            } else {
                let caching_host = Arc::new(ProjectSourceFileCacheHost {
                    inner: host.effective_tsrs_host(),
                    cache: Arc::clone(&self.source_file_cache),
                    old_program: Mutex::new(None),
                    fs: Arc::clone(&self.fs_dyn),
                });
                host = host.with_custom_tsrs_host(caching_host);

                let program = host.create_program(config.ng_options.ts_options);
                self.register_owned_main_program(program);
                self.sync_program_file_versions(program);
                let adapter = host.create_adapter(program, &config.ng_options);
                let ticket = fresh_compilation_ticket(
                    program,
                    Box::new(adapter),
                    Some(self.file_versions.clone()),
                );
                NgCompiler::from_ticket(ticket, config.ng_options.clone())
            }
        };

        let emit_dts = self.project_options.emit_dts.unwrap_or_else(|| {
            if self.project_options.hmr == Some(true) {
                false
            } else {
                config.ts_options.get_emit_declarations()
            }
        });

        let skip_typecheck = self.project_options.skip_typecheck == Some(true);
        if self.defer_active || skip_typecheck {
            compiler.analyze_sync();
            let has_failed_sass = !self.failed_external_sass.lock().unwrap().is_empty();
            if !only_resources_changed && (want_resources || has_failed_sass) {
                if is_incremental_build && !needs_config_reload && !changed_ts_files.is_empty() {
                    self.refresh_resource_dependency_caches_incremental(
                        &mut compiler,
                        changed_ts_files,
                    );
                } else {
                    self.refresh_resource_dependency_caches(&mut compiler);
                }
            }
            let mut raw_diags = config.errors.clone();
            let emit_result = compiler.emit_with_options(false, true, emit_dts);
            raw_diags.extend(emit_result.diagnostics.iter().cloned());
            let outputs = if is_one_shot && !has_failed_sass {
                self.update_emitted_caches_one_shot(
                    compiler.program(),
                    &config.ts_options,
                    &emit_result,
                );
                if config.ng_options.enable_hmr {
                    self.refresh_hmr_update_caches(&mut compiler, None);
                }
                Vec::new()
            } else {
                let (outputs, reemitted_sf_names) = self.update_emitted_caches(
                    compiler.program(),
                    &config.ts_options,
                    &emit_result,
                    collect_outputs,
                );
                if config.ng_options.enable_hmr {
                    let hmr_filter = (is_incremental_build && !needs_config_reload)
                        .then_some(&reemitted_sf_names);
                    self.refresh_hmr_update_caches(&mut compiler, hmr_filter);
                }
                outputs
            };
            let mut diagnostics = deduplicate_napi_diagnostics(&raw_diags, &*self.fs_dyn);
            append_unique_sass_warnings(&mut diagnostics, &self.sass_warnings);
            let exit_code = if skip_typecheck {
                i32::from(diagnostics.iter().any(|d| d.category == "error"))
            } else {
                0
            };
            self.diagnostics.clone_from(&diagnostics);
            if !self.defer_active
                && exit_code == 0
                && let Some(pending) = self.prepare_deferred_snapshot(compiler.program())
            {
                finalize_and_persist_snapshot(pending, &diagnostics);
            }
            self.prior_program = (!is_one_shot || has_failed_sass).then(|| compiler.program());
            self.prior_state = None;
            self.live_compiler = Some(compiler);
            self.prune_retired_programs();
            if !is_one_shot {
                mimalloc_tuning::purge_all_threads();
            }
            return RebuildResult {
                emitted_files: outputs,
                diagnostics,
                exit_code,
            };
        }

        let mut raw_diags = config.errors.clone();
        raw_diags.extend(compiler.get_diagnostics());

        let has_failed_sass = !self.failed_external_sass.lock().unwrap().is_empty();
        if !only_resources_changed && (want_resources || has_failed_sass) {
            if is_incremental_build && !needs_config_reload && !changed_ts_files.is_empty() {
                self.refresh_resource_dependency_caches_incremental(
                    &mut compiler,
                    changed_ts_files,
                );
            } else {
                self.refresh_resource_dependency_caches(&mut compiler);
            }
        }

        let allow_emit_on_error = self.project_options.emit_on_error == Some(true)
            && !config.ts_options.no_emit_on_error.is_true();
        let has_blocking_error = config.ng_options.compilation_mode != CompilationMode::Local
            && !allow_emit_on_error
            && raw_diags
                .iter()
                .any(|d| d.category == NgDiagnosticCategory::Error);

        let emitted_this_build = if has_blocking_error {
            Vec::new()
        } else {
            let emit_js = !config.ts_options.emit_declaration_only.is_true();
            let emit_result = compiler.emit_with_options(false, emit_js, emit_dts);
            raw_diags.extend(emit_result.diagnostics.iter().cloned());
            if is_one_shot && !has_failed_sass {
                self.update_emitted_caches_one_shot(
                    compiler.program(),
                    &config.ts_options,
                    &emit_result,
                );
                if config.ng_options.enable_hmr {
                    self.refresh_hmr_update_caches(&mut compiler, None);
                }
                Vec::new()
            } else {
                let (outputs, reemitted_sf_names) = self.update_emitted_caches(
                    compiler.program(),
                    &config.ts_options,
                    &emit_result,
                    collect_outputs,
                );
                if config.ng_options.enable_hmr {
                    let hmr_filter = (is_incremental_build && !needs_config_reload)
                        .then_some(&reemitted_sf_names);
                    self.refresh_hmr_update_caches(&mut compiler, hmr_filter);
                }
                outputs
            }
        };

        // Release the derived `.ngtypecheck.ts` `Program`, `TemplateTypeChecker` state/overlays,
        // and all `CheckerPool` arena regions now that diagnostics and emit have completed!
        compiler.release_type_check_program(true);
        if !is_one_shot {
            mimalloc_tuning::purge_all_threads();
        }

        let has_any_error = raw_diags
            .iter()
            .any(|d| d.category == NgDiagnosticCategory::Error);
        let exit_code = i32::from(has_any_error);
        let mut diagnostics = deduplicate_napi_diagnostics(&raw_diags, &*self.fs_dyn);
        append_unique_sass_warnings(&mut diagnostics, &self.sass_warnings);
        self.diagnostics.clone_from(&diagnostics);
        if exit_code == 0
            && let Some(pending) = self.prepare_deferred_snapshot(compiler.program())
        {
            finalize_and_persist_snapshot(pending, &diagnostics);
        }

        if is_one_shot && !has_failed_sass {
            self.prior_program = None;
            self.prior_state = None;
            self.live_compiler = Some(compiler);
        } else {
            self.prior_program = Some(compiler.program());
            self.prior_state = None;
            self.live_compiler = Some(compiler);
        }
        self.prune_retired_programs();

        RebuildResult {
            emitted_files: emitted_this_build,
            diagnostics,
            exit_code,
        }
    }

    fn refresh_resource_dependency_caches_incremental(
        &mut self,
        compiler: &mut NgCompiler,
        changed_ts_files: &[String],
    ) {
        if self.ts_to_resources.is_empty() || self.source_to_output_path.is_empty() {
            self.refresh_resource_dependency_caches(compiler);
            return;
        }

        let program = compiler.program();
        let mut user_sf_count = 0usize;
        let mut all_known = true;
        for &sf in program.get_source_files() {
            if sf.is_declaration_file()
                || is_dts_file_path(sf.file_name())
                || program.is_source_file_from_external_library(sf)
                || program.is_source_file_default_library(sf.path())
                || sf.file_name().ends_with(".ngtypecheck.ts")
            {
                continue;
            }
            user_sf_count += 1;
            if !self.source_to_output_path.contains_key(sf.file_name()) {
                all_known = false;
                break;
            }
        }

        if !all_known || user_sf_count != self.source_to_output_path.len() {
            self.refresh_resource_dependency_caches(compiler);
            return;
        }

        let mut changed_keys_set: FxHashSet<String> = FxHashSet::default();
        for changed in changed_ts_files {
            for k in self.lookup_keys_for_path(changed) {
                changed_keys_set.insert(k);
            }
        }

        let mut target_sfs: Vec<String> = Vec::new();
        for &sf in program.get_source_files() {
            if sf.is_declaration_file()
                || is_dts_file_path(sf.file_name())
                || program.is_source_file_from_external_library(sf)
                || program.is_source_file_default_library(sf.path())
                || sf.file_name().ends_with(".ngtypecheck.ts")
            {
                continue;
            }
            if changed_keys_set.contains(sf.file_name()) {
                target_sfs.push(sf.file_name().to_owned());
            }
        }

        if target_sfs.is_empty() {
            return;
        }

        for sf_name in target_sfs {
            let sf_keys = self.lookup_keys_for_path(&sf_name);
            let mut old_deps_union: Vec<String> = Vec::new();
            for sf_key in &sf_keys {
                if let Some(old_deps) = self.ts_to_resources.remove(sf_key) {
                    for dep in old_deps {
                        push_unique_string(&mut old_deps_union, dep);
                    }
                }
            }

            for old_dep in &old_deps_union {
                for res_key in self.lookup_keys_for_path(old_dep) {
                    let mut remove_res_entry = false;
                    if let Some(owners) = self.resource_to_owners.get_mut(&res_key) {
                        owners.retain(|o| o != &sf_name && !sf_keys.contains(o));
                        remove_res_entry = owners.is_empty();
                    }
                    if remove_res_entry {
                        self.resource_to_owners.remove(&res_key);
                    }
                }
            }

            let deps = compiler.get_resource_dependencies(&sf_name);
            for sf_key in sf_keys {
                self.ts_to_resources.insert(sf_key, deps.clone());
            }
            for dep in &deps {
                for res_key in self.lookup_keys_for_path(dep) {
                    let owners = self.resource_to_owners.entry(res_key).or_default();
                    push_unique_string(owners, sf_name.clone());
                }
            }
        }
    }

    fn refresh_resource_dependency_caches(&mut self, compiler: &mut NgCompiler) {
        let mut new_ts_to_res: HashMap<String, Vec<String>> = HashMap::new();
        let mut new_res_to_owners: HashMap<String, Vec<String>> = HashMap::new();

        let program = compiler.program();
        let source_files: Vec<String> = program
            .get_source_files()
            .iter()
            .copied()
            .filter(|&sf| {
                !sf.is_declaration_file()
                    && !is_dts_file_path(sf.file_name())
                    && !program.is_source_file_from_external_library(sf)
                    && !program.is_source_file_default_library(sf.path())
                    && !sf.file_name().ends_with(".ngtypecheck.ts")
            })
            .map(|sf| sf.file_name().to_owned())
            .collect();

        for sf_name in source_files {
            let deps = compiler.get_resource_dependencies(&sf_name);
            let sf_keys = self.lookup_keys_for_path(&sf_name);
            for sf_key in sf_keys {
                new_ts_to_res.insert(sf_key, deps.clone());
            }

            for dep in &deps {
                for res_key in self.lookup_keys_for_path(dep) {
                    let owners = new_res_to_owners.entry(res_key).or_default();
                    push_unique_string(owners, sf_name.clone());
                }
            }
        }

        self.ts_to_resources = new_ts_to_res;
        self.resource_to_owners = new_res_to_owners;
    }

    fn refresh_hmr_update_caches(
        &mut self,
        compiler: &mut NgCompiler,
        filter_sf_names: Option<&FxHashSet<String>>,
    ) {
        if let Some(filter) = filter_sf_names
            && filter.is_empty()
        {
            return;
        }

        let program = compiler.program();
        let mut sf_classes: Vec<(String, Vec<(String, ClassDeclaration)>)> = Vec::new();

        for &sf in program.get_source_files() {
            if sf.is_declaration_file()
                || is_dts_file_path(sf.file_name())
                || program.is_source_file_from_external_library(sf)
                || program.is_source_file_default_library(sf.path())
                || sf.file_name().ends_with(".ngtypecheck.ts")
            {
                continue;
            }
            if let Some(filter) = filter_sf_names
                && !filter.contains(sf.file_name())
            {
                continue;
            }
            let mut classes_in_sf = Vec::new();
            for &stmt in sf.statements.nodes() {
                if let Some(class_decl) = ClassDeclaration::try_from_node(stmt) {
                    classes_in_sf.push((class_decl.name.clone(), class_decl));
                }
            }
            if !classes_in_sf.is_empty() || filter_sf_names.is_some() {
                sf_classes.push((sf.file_name().to_owned(), classes_in_sf));
            }
        }

        if filter_sf_names.is_none() {
            self.hmr_updates.clear();
            self.hmr_id_to_class.clear();
            self.file_to_hmr_ids.clear();
        }

        let has_base_alias = self.base_norm != self.canon_base_norm;
        for (sf_name, classes) in sf_classes {
            let norm_sf = normalize_forward_slashes(&sf_name);
            let sf_keys: Vec<String> = if let Some(rest) = norm_sf
                .strip_prefix(self.base_norm.as_str())
                .filter(|r| r.is_empty() || r.starts_with('/'))
            {
                if has_base_alias && rest.starts_with('/') {
                    let alt = format!("{}{rest}", self.canon_base_norm);
                    vec![norm_sf, alt]
                } else {
                    vec![norm_sf]
                }
            } else if let Some(rest) = norm_sf
                .strip_prefix(self.canon_base_norm.as_str())
                .filter(|r| r.is_empty() || r.starts_with('/'))
            {
                if has_base_alias && rest.starts_with('/') {
                    let alt = format!("{}{rest}", self.base_norm);
                    vec![norm_sf, alt]
                } else {
                    vec![norm_sf]
                }
            } else {
                self.lookup_keys_for_path(&sf_name)
            };
            if filter_sf_names.is_some() {
                for key in &sf_keys {
                    if let Some(old_ids) = self.file_to_hmr_ids.remove(key) {
                        for old_id in old_ids {
                            let decoded = percent_decode_str(&old_id);
                            self.hmr_updates.remove(&old_id);
                            self.hmr_updates.remove(&decoded);
                            self.hmr_id_to_class.remove(&old_id);
                            self.hmr_id_to_class.remove(&decoded);
                        }
                    }
                }
            }

            let emitted_js = sf_keys
                .iter()
                .find_map(|k| self.cached_js.get(k))
                .map_or("", std::ops::Deref::deref);

            let mut ids_for_sf = Vec::new();
            for (class_name, class_decl) in classes {
                let Some(encoded_id) = extract_hmr_id_from_emitted_js(emitted_js, &class_name)
                else {
                    continue;
                };
                let decoded_id = percent_decode_str(&encoded_id);
                self.hmr_id_to_class
                    .insert(encoded_id.clone(), class_decl.clone());
                self.hmr_id_to_class.insert(decoded_id, class_decl);
                push_unique_string(&mut ids_for_sf, encoded_id);
            }

            if !ids_for_sf.is_empty() {
                for key in sf_keys {
                    self.file_to_hmr_ids.insert(key, ids_for_sf.clone());
                }
            }
        }
    }

    fn update_emitted_caches(
        &mut self,
        program: &Program,
        ts_options: &CompilerOptions,
        emit_result: &NgEmitResult,
        collect_outputs: bool,
    ) -> (Vec<EmittedFile>, FxHashSet<String>) {
        let attach_inline_sourcemap =
            ts_options.source_map.is_true() || ts_options.inline_source_map.is_true();

        // Incremental $O(\Delta)$ fast path when the project's user `SourceFile` set is unchanged.
        if !self.source_to_output_path.is_empty()
            && emit_result.emitted_files.len() < self.source_to_output_path.len()
        {
            let mut user_sfs: Vec<tsrs_core::P<tsrs_ast::SourceFile>> =
                Vec::with_capacity(self.source_to_output_path.len());
            let mut all_present = true;
            for &sf in program.get_source_files() {
                if sf.is_declaration_file()
                    || is_dts_file_path(sf.file_name())
                    || program.is_source_file_from_external_library(sf)
                    || program.is_source_file_default_library(sf.path())
                    || sf.file_name().ends_with(".ngtypecheck.ts")
                {
                    continue;
                }
                if !self.source_to_output_path.contains_key(sf.file_name()) {
                    all_present = false;
                    break;
                }
                user_sfs.push(sf);
            }

            if all_present && user_sfs.len() == self.source_to_output_path.len() {
                if emit_result.emitted_files.is_empty() {
                    return (Vec::new(), FxHashSet::default());
                }

                let mut build_outputs: IndexMap<String, EmittedFile> =
                    if collect_outputs {
                        IndexMap::with_capacity(emit_result.emitted_files.len())
                    } else {
                        IndexMap::new()
                    };
                let mut seen_out_paths: FxHashSet<String> = FxHashSet::default();
                let mut reemitted_sf_names: FxHashSet<String> = FxHashSet::default();

                for sf in user_sfs {
                    let sf_name = sf.file_name();
                    let Some(js_out_path) = self.source_to_output_path.get(sf_name).cloned() else {
                        continue;
                    };
                    let Some(raw_js) = emit_result.get(&js_out_path) else {
                        continue;
                    };

                    reemitted_sf_names.insert(sf_name.to_owned());
                    let map_json_arc: Option<Arc<str>> =
                        if attach_inline_sourcemap && !raw_js.contains("sourceMappingURL=") {
                            let map_json = emit_result
                                .get(&format!("{js_out_path}.map"))
                                .map(str::to_owned)
                                .unwrap_or_else(|| {
                                    build_source_map_json(raw_js, &js_out_path, sf_name, sf.text())
                                });
                            Some(Arc::from(map_json))
                        } else {
                            None
                        };
                    let clean_js_arc: Arc<str> = Arc::from(raw_js);

                    let dts_path = matching_dts_path(&js_out_path);
                    let dts_code = emit_result.get(&dts_path).map(str::to_owned).or_else(|| {
                        self.emitted_dts_by_output_path
                            .get(&js_out_path)
                            .and_then(Clone::clone)
                    });

                    self.emitted_dts_by_output_path
                        .insert(js_out_path.clone(), dts_code.clone());
                    seen_out_paths.insert(js_out_path.clone());

                    if collect_outputs {
                        let full_js_for_emitted = if let Some(ref map_json) = map_json_arc {
                            attach_inline_source_map_json(raw_js, map_json)
                        } else {
                            raw_js.to_owned()
                        };
                        build_outputs.insert(
                            js_out_path.clone(),
                            EmittedFile {
                                path: js_out_path.clone(),
                                js: full_js_for_emitted,
                                dts: dts_code,
                            },
                        );
                    }

                    let stem_js = default_stem_js_path(sf_name);
                    for key in self
                        .lookup_keys_for_path(sf_name)
                        .into_iter()
                        .chain(self.lookup_keys_for_path(&js_out_path))
                        .chain(self.lookup_keys_for_path(&stem_js))
                    {
                        self.cached_js.insert(key.clone(), Arc::clone(&clean_js_arc));
                        if let Some(ref map_arc) = map_json_arc {
                            self.cached_maps.insert(key, Arc::clone(map_arc));
                        } else {
                            self.cached_maps.remove(&key);
                        }
                    }
                }

                for emitted in collect_emitted_files(emit_result) {
                    if seen_out_paths.contains(&emitted.path) {
                        continue;
                    }
                    if !emitted.js.is_empty() {
                        let js_arc: Arc<str> = Arc::from(emitted.js.as_str());
                        for key in self.lookup_keys_for_path(&emitted.path) {
                            self.cached_js.insert(key.clone(), Arc::clone(&js_arc));
                            self.cached_maps.remove(&key);
                        }
                    }
                    self.emitted_dts_by_output_path
                        .insert(emitted.path.clone(), emitted.dts.clone());
                    if collect_outputs {
                        build_outputs.insert(emitted.path.clone(), emitted);
                    }
                }

                return (build_outputs.into_values().collect(), reemitted_sf_names);
            }
        }
        let mut active_output_paths: HashSet<String> = HashSet::new();
        let mut current_source_to_output: HashMap<String, String> = HashMap::new();
        let mut build_outputs: IndexMap<String, EmittedFile> = IndexMap::new();
        let mut seen_out_paths: FxHashSet<String> = FxHashSet::default();
        let mut reemitted_sf_names: FxHashSet<String> = FxHashSet::default();

        for &sf in program.get_source_files() {
            if sf.is_declaration_file()
                || is_dts_file_path(sf.file_name())
                || program.is_source_file_from_external_library(sf)
                || program.is_source_file_default_library(sf.path())
                || sf.file_name().ends_with(".ngtypecheck.ts")
            {
                continue;
            }

            let sf_name = sf.file_name();
            let js_out_path = compute_source_js_output_path(sf, ts_options, program);
            active_output_paths.insert(js_out_path.clone());
            current_source_to_output.insert(sf_name.to_owned(), js_out_path.clone());

            if let Some(raw_js) = emit_result.get(&js_out_path) {
                reemitted_sf_names.insert(sf_name.to_owned());
                let map_json_arc: Option<Arc<str>> =
                    if attach_inline_sourcemap && !raw_js.contains("sourceMappingURL=") {
                        let map_json = emit_result
                            .get(&format!("{js_out_path}.map"))
                            .map(str::to_owned)
                            .unwrap_or_else(|| {
                                build_source_map_json(raw_js, &js_out_path, sf_name, sf.text())
                            });
                        Some(Arc::from(map_json))
                    } else {
                        None
                    };
                let clean_js_arc: Arc<str> = Arc::from(raw_js);

                let dts_path = matching_dts_path(&js_out_path);
                let dts_code = emit_result.get(&dts_path).map(str::to_owned).or_else(|| {
                    self.emitted_dts_by_output_path
                        .get(&js_out_path)
                        .and_then(Clone::clone)
                });

                self.emitted_dts_by_output_path
                    .insert(js_out_path.clone(), dts_code.clone());
                seen_out_paths.insert(js_out_path.clone());

                if collect_outputs {
                    let full_js_for_emitted = if let Some(ref map_json) = map_json_arc {
                        attach_inline_source_map_json(raw_js, map_json)
                    } else {
                        raw_js.to_owned()
                    };
                    build_outputs.insert(
                        js_out_path.clone(),
                        EmittedFile {
                            path: js_out_path.clone(),
                            js: full_js_for_emitted,
                            dts: dts_code,
                        },
                    );
                }

                let norm_sf = normalize_forward_slashes(sf_name);
                let norm_out = normalize_forward_slashes(&js_out_path);
                let has_base_alias = self.base_norm != self.canon_base_norm;
                let inside_base = norm_sf
                    .strip_prefix(self.base_norm.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                    || norm_sf
                        .strip_prefix(self.canon_base_norm.as_str())
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));

                if inside_base {
                    let base_norm = self.base_norm.as_str();
                    let canon_base_norm = self.canon_base_norm.as_str();
                    let cached_js = &mut self.cached_js;
                    let cached_maps = &mut self.cached_maps;
                    let mut insert_key = |key: String| {
                        cached_js.insert(key.clone(), Arc::clone(&clean_js_arc));
                        if let Some(ref map_arc) = map_json_arc {
                            cached_maps.insert(key, Arc::clone(map_arc));
                        } else {
                            cached_maps.remove(&key);
                        }
                    };
                    insert_key(norm_sf.clone());
                    if norm_out != norm_sf {
                        insert_key(norm_out.clone());
                    }
                    if has_base_alias {
                        for p in [&norm_sf, &norm_out] {
                            if let Some(rest) = p
                                .strip_prefix(base_norm)
                                .filter(|r| r.starts_with('/'))
                            {
                                insert_key(format!("{canon_base_norm}{rest}"));
                            } else if let Some(rest) = p
                                .strip_prefix(canon_base_norm)
                                .filter(|r| r.starts_with('/'))
                            {
                                insert_key(format!("{base_norm}{rest}"));
                            }
                        }
                    }
                } else {
                    let stem_js = default_stem_js_path(sf_name);
                    let keys: Vec<String> = self
                        .lookup_keys_for_path(sf_name)
                        .into_iter()
                        .chain(self.lookup_keys_for_path(&js_out_path))
                        .chain(self.lookup_keys_for_path(&stem_js))
                        .collect();
                    for key in keys {
                        self.cached_js.insert(key.clone(), Arc::clone(&clean_js_arc));
                        if let Some(ref map_arc) = map_json_arc {
                            self.cached_maps.insert(key, Arc::clone(map_arc));
                        } else {
                            self.cached_maps.remove(&key);
                        }
                    }
                }
            }
        }

        // Also capture any synthetic / flat-module outputs emitted directly in `emit_result`.
        for emitted in collect_emitted_files(emit_result) {
            active_output_paths.insert(emitted.path.clone());
            if seen_out_paths.contains(&emitted.path) {
                continue;
            }
            if !emitted.js.is_empty() {
                let js_arc: Arc<str> = Arc::from(emitted.js.as_str());
                for key in self.lookup_keys_for_path(&emitted.path) {
                    self.cached_js.insert(key.clone(), Arc::clone(&js_arc));
                    self.cached_maps.remove(&key);
                }
            }
            self.emitted_dts_by_output_path
                .insert(emitted.path.clone(), emitted.dts.clone());
            if collect_outputs {
                build_outputs.insert(emitted.path.clone(), emitted);
            }
        }

        // Prune removed `.ts` files from caches.
        let prev_map = std::mem::replace(&mut self.source_to_output_path, current_source_to_output);
        for (old_src, old_out) in prev_map {
            if !self.source_to_output_path.contains_key(&old_src)
                && !active_output_paths.contains(&old_out)
            {
                self.emitted_dts_by_output_path.shift_remove(&old_out);
                let stem_js = default_stem_js_path(&old_src);
                for key in self
                    .lookup_keys_for_path(&old_src)
                    .into_iter()
                    .chain(self.lookup_keys_for_path(&old_out))
                    .chain(self.lookup_keys_for_path(&stem_js))
                {
                    self.cached_js.remove(&key);
                    self.cached_maps.remove(&key);
                }
            }
        }

        (build_outputs.into_values().collect(), reemitted_sf_names)
    }

    fn update_emitted_caches_one_shot(
        &mut self,
        program: &Program,
        ts_options: &CompilerOptions,
        emit_result: &NgEmitResult,
    ) {
        let attach_inline_sourcemap =
            ts_options.source_map.is_true() || ts_options.inline_source_map.is_true();

        // Canonicalize `base_path` once (1 syscall total) instead of running `realpath` per `.ts`/`.js` file!
        let base_norm = normalize_forward_slashes(self.base_path.as_str());
        let canon_base_norm = normalize_forward_slashes(
            canonicalize_with_existing_ancestor(&self.base_path, &self.os_fs).as_str(),
        );
        let has_base_alias = base_norm != canon_base_norm;

        let insert_entry = |cached_js: &mut HashMap<String, Arc<str>>,
                            cached_maps: &mut HashMap<String, Arc<str>>,
                            key: String,
                            js_arc: &Arc<str>,
                            map_arc: Option<&Arc<str>>| {
            let bytes = key.as_bytes();
            if bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && bytes[2] == b'/'
            {
                let flipped = if bytes[0].is_ascii_uppercase() {
                    bytes[0].to_ascii_lowercase() as char
                } else {
                    bytes[0].to_ascii_uppercase() as char
                };
                let alt_key = format!("{flipped}{}", &key[1..]);
                if let Some(m) = map_arc {
                    cached_maps.insert(alt_key.clone(), Arc::clone(m));
                }
                cached_js.insert(alt_key, Arc::clone(js_arc));
            }
            if let Some(m) = map_arc {
                cached_maps.insert(key.clone(), Arc::clone(m));
            }
            cached_js.insert(key, Arc::clone(js_arc));
        };

        let user_sfs: Vec<P<SourceFile>> = program
            .get_source_files()
            .iter()
            .copied()
            .filter(|&sf| {
                !sf.is_declaration_file()
                    && !is_dts_file_path(sf.file_name())
                    && !program.is_source_file_from_external_library(sf)
                    && !program.is_source_file_default_library(sf.path())
                    && !sf.file_name().ends_with(".ngtypecheck.ts")
            })
            .collect();

        self.cached_js.reserve(user_sfs.len() * 2);
        if attach_inline_sourcemap {
            self.cached_maps.reserve(user_sfs.len() * 2);
        }
        self.source_to_output_path.clear();
        self.emitted_dts_by_output_path.clear();
        let mut seen_out_paths: FxHashSet<String> = FxHashSet::default();

        for sf in user_sfs {
            let sf_name = sf.file_name();
            let js_out_path = compute_source_js_output_path(sf, ts_options, program);
            self.source_to_output_path
                .insert(sf_name.to_owned(), js_out_path.clone());
            let Some(raw_js) = emit_result.get(&js_out_path) else {
                continue;
            };
            let dts_path = matching_dts_path(&js_out_path);
            let dts_code = emit_result.get(&dts_path).map(str::to_owned);
            self.emitted_dts_by_output_path
                .insert(js_out_path.clone(), dts_code);
            seen_out_paths.insert(js_out_path.clone());

            let map_json_arc: Option<Arc<str>> =
                if attach_inline_sourcemap && !raw_js.contains("sourceMappingURL=") {
                    let map_json = emit_result
                        .get(&format!("{js_out_path}.map"))
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            build_source_map_json(raw_js, &js_out_path, sf_name, sf.text())
                        });
                    Some(Arc::from(map_json))
                } else {
                    None
                };
            let clean_js_arc: Arc<str> = Arc::from(raw_js);
            let map_ref = map_json_arc.as_ref();

            let norm_sf = normalize_forward_slashes(sf_name);
            let norm_out = normalize_forward_slashes(&js_out_path);
            let inside_base = norm_sf
                .strip_prefix(base_norm.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                || norm_sf
                    .strip_prefix(canon_base_norm.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));

            insert_entry(
                &mut self.cached_js,
                &mut self.cached_maps,
                norm_sf.clone(),
                &clean_js_arc,
                map_ref,
            );
            if norm_out != norm_sf {
                insert_entry(
                    &mut self.cached_js,
                    &mut self.cached_maps,
                    norm_out,
                    &clean_js_arc,
                    map_ref,
                );
            }

            if has_base_alias {
                if let Some(rest) = norm_sf
                    .strip_prefix(base_norm.as_str())
                    .filter(|r| r.starts_with('/'))
                {
                    insert_entry(
                        &mut self.cached_js,
                        &mut self.cached_maps,
                        format!("{canon_base_norm}{rest}"),
                        &clean_js_arc,
                        map_ref,
                    );
                } else if let Some(rest) = norm_sf
                    .strip_prefix(canon_base_norm.as_str())
                    .filter(|r| r.starts_with('/'))
                {
                    insert_entry(
                        &mut self.cached_js,
                        &mut self.cached_maps,
                        format!("{base_norm}{rest}"),
                        &clean_js_arc,
                        map_ref,
                    );
                }
            }

            if !inside_base {
                for key in self.lookup_keys_for_path(sf_name) {
                    insert_entry(
                        &mut self.cached_js,
                        &mut self.cached_maps,
                        key,
                        &clean_js_arc,
                        map_ref,
                    );
                }
            }
        }

        for emitted in collect_emitted_files(emit_result) {
            if seen_out_paths.contains(&emitted.path) {
                continue;
            }
            if !emitted.js.is_empty() {
                let js_arc: Arc<str> = Arc::from(emitted.js.as_str());
                for key in self.lookup_keys_for_path(&emitted.path) {
                    insert_entry(
                        &mut self.cached_js,
                        &mut self.cached_maps,
                        key,
                        &js_arc,
                        None,
                    );
                }
            }
            self.emitted_dts_by_output_path
                .insert(emitted.path, emitted.dts);
        }
    }

    fn can_persist_snapshot(&self) -> bool {
        self.disk_cache_enabled
            && !self.program_cache_key.is_empty()
            && self.failed_external_sass.lock().unwrap().is_empty()
            && self.overlay_fs.resource_overrides.lock().unwrap().is_empty()
    }

    fn prepare_deferred_snapshot(&self, program: &Program) -> Option<PendingProgramSnapshot> {
        if !self.can_persist_snapshot() {
            return None;
        }

        let mut candidate_watch_paths: IndexSet<String> = IndexSet::new();
        for &sf in program.get_source_files() {
            let name = sf.file_name();
            if name.starts_with("bundled:///") || name.ends_with(".ngtypecheck.ts") {
                continue;
            }
            let abs = self.os_fs.resolve(&[name]);
            if let Some(with_abs) = self.overlay_fs.replacements.get(&abs) {
                candidate_watch_paths.insert(with_abs.as_str().to_owned());
                if self.os_fs.exists(&abs) {
                    candidate_watch_paths.insert(abs.as_str().to_owned());
                }
            } else {
                candidate_watch_paths.insert(abs.as_str().to_owned());
            }
        }
        for with_abs in self.overlay_fs.replacements.values() {
            candidate_watch_paths.insert(with_abs.as_str().to_owned());
        }
        candidate_watch_paths.insert(self.project_file.as_str().to_owned());

        let mut cursor = self.base_path.as_str().to_owned();
        let stop_root = normalize_forward_slashes(&self.cache_root_dir);
        for _ in 0..8 {
            if cursor.is_empty() || is_os_or_user_home_dir_str(&cursor) {
                break;
            }
            for cfg_name in [
                "tsconfig.json",
                "tsconfig.base.json",
                "tsconfig.app.json",
                "tsconfig.lib.json",
                "tsconfig.spec.json",
                "package.json",
                "angular.json",
                "nx.json",
            ] {
                let p = AbsoluteFsPath::new_unchecked(self.os_fs.join_str(&cursor, &[cfg_name]));
                if self.os_fs.exists(&p) && self.os_fs.stat(&p).is_ok_and(|s| s.is_file()) {
                    candidate_watch_paths.insert(p.into_string());
                }
            }
            if normalize_forward_slashes(&cursor) == stop_root {
                break;
            }
            let parent = self.os_fs.dirname_str(&cursor);
            if parent == cursor {
                break;
            }
            cursor = parent;
        }

        let ng_core_pkg = AbsoluteFsPath::new_unchecked(
            self.os_fs
                .join_str(&self.cache_root_dir, &["node_modules", "@angular", "core", "package.json"]),
        );
        if self.os_fs.exists(&ng_core_pkg) {
            candidate_watch_paths.insert(ng_core_pkg.into_string());
        }

        for res in self.get_all_resources() {
            let abs_res = if self.os_fs.is_rooted(&res) {
                self.os_fs.resolve(&[res.as_str()])
            } else {
                self.os_fs.resolve(&[self.base_path.as_str(), res.as_str()])
            };
            candidate_watch_paths.insert(abs_res.into_string());
        }

        let partials_snapshot: FxHashMap<String, Arc<[String]>> =
            self.sass_partials.lock().unwrap().clone();
        for partials in partials_snapshot.values() {
            for p in partials.iter() {
                candidate_watch_paths.insert(p.clone());
            }
        }

        let mut seen_out_paths: FxHashSet<String> = FxHashSet::default();
        let mut files: Vec<PersistedEmittedSource> =
            Vec::with_capacity(self.source_to_output_path.len());
        let mut sorted_sources: Vec<(&String, &String)> =
            self.source_to_output_path.iter().collect();
        sorted_sources.sort_unstable_by(|a, b| a.0.cmp(b.0));

        for (sf_name, js_out_path) in sorted_sources {
            let norm_sf = normalize_forward_slashes(sf_name);
            let sf_keys = if self.cached_js.contains_key(&norm_sf) {
                vec![norm_sf]
            } else {
                self.lookup_keys_for_path(sf_name)
            };
            let Some(js_arc) = sf_keys.iter().find_map(|k| self.cached_js.get(k)) else {
                continue;
            };
            let map_json = sf_keys
                .iter()
                .find_map(|k| self.cached_maps.get(k))
                .map(ToString::to_string);
            let dts = self
                .emitted_dts_by_output_path
                .get(js_out_path)
                .and_then(Clone::clone);
            let resources = sf_keys
                .iter()
                .find_map(|k| self.ts_to_resources.get(k))
                .cloned()
                .unwrap_or_default();
            let hmr_ids = sf_keys
                .iter()
                .find_map(|k| self.file_to_hmr_ids.get(k))
                .cloned()
                .unwrap_or_default();

            seen_out_paths.insert(js_out_path.clone());
            files.push(PersistedEmittedSource {
                sf_name: sf_name.clone(),
                js_out_path: js_out_path.clone(),
                js: js_arc.to_string(),
                map_json,
                dts,
                resources,
                hmr_ids,
            });
        }

        let mut extra_outputs: Vec<EmittedFile> = Vec::new();
        for (out_path, dts_opt) in &self.emitted_dts_by_output_path {
            if seen_out_paths.contains(out_path) {
                continue;
            }
            let keys = self.lookup_keys_for_path(out_path);
            let raw_js = keys
                .iter()
                .find_map(|k| self.cached_js.get(k))
                .map_or_else(String::new, ToString::to_string);
            extra_outputs.push(EmittedFile {
                path: out_path.clone(),
                js: raw_js,
                dts: dts_opt.clone(),
            });
        }

        let styles_guard = self.compiled_styles.lock().unwrap();
        let mut compiled_styles: Vec<PersistedCompiledStyle> =
            Vec::with_capacity(styles_guard.len());
        for (style_key, css_arc) in &*styles_guard {
            let partials = partials_snapshot
                .get(style_key)
                .map_or_else(Vec::new, |p| p.to_vec());
            compiled_styles.push(PersistedCompiledStyle {
                path: style_key.clone(),
                css: css_arc.to_string(),
                partials,
            });
        }
        drop(styles_guard);

        Some(PendingProgramSnapshot {
            cache_root_dir: self.cache_root_dir.clone(),
            program_cache_key: self.program_cache_key.clone(),
            root_names: self.cached_config.root_names.clone(),
            files,
            extra_outputs,
            compiled_styles,
            candidate_watch_paths: candidate_watch_paths.into_iter().collect(),
        })
    }

    fn try_restore_from_disk_cache(&mut self) -> bool {
        if self.program_cache_key.is_empty() {
            return false;
        }
        let cache = disk_cache::NativeDiskCache::open_for(&self.cache_root_dir);
        let Some(raw_bytes) = cache.get_bytes("program", &self.program_cache_key) else {
            return false;
        };
        let Some(mut snapshot) = decode_persisted_program_snapshot(&raw_bytes) else {
            return false;
        };
        if snapshot.root_names != self.cached_config.root_names {
            return false;
        }

        let healed = std::sync::atomic::AtomicBool::new(false);
        let check_stamp = |stamp: &mut WatchedFileStamp| -> bool {
            let Some((cur_secs, cur_nanos, cur_size)) = stat_mtime_and_size(&stamp.path) else {
                return false;
            };
            if cur_secs == stamp.mtime_secs
                && cur_nanos == stamp.mtime_nanos
                && cur_size == stamp.size
            {
                return true;
            }
            if cur_size == stamp.size
                && let Some(ref expected_hash) = stamp.hash128
                && let Ok(bytes) = std::fs::read(&stamp.path)
                && fnv1a_128_bytes(&bytes) == *expected_hash
            {
                stamp.mtime_secs = cur_secs;
                stamp.mtime_nanos = cur_nanos;
                healed.store(true, std::sync::atomic::Ordering::Relaxed);
                return true;
            }
            false
        };

        let all_valid = if snapshot.watched_files.len() >= 32 {
            use rayon::prelude::*;
            ngrs_ngtsc::worker_pool().install(|| snapshot.watched_files.par_iter_mut().all(check_stamp))
        } else {
            snapshot.watched_files.iter_mut().all(check_stamp)
        };
        if !all_valid {
            return false;
        }

        if healed.load(std::sync::atomic::Ordering::Relaxed) {
            let updated_bytes = encode_persisted_program_snapshot(&snapshot);
            cache.set_bytes("program", &self.program_cache_key, &updated_bytes);
        }

        self.apply_persisted_snapshot(snapshot);
        true
    }

    fn fast_alias_keys_for_path(&self, raw_path: &str) -> Vec<String> {
        let norm = normalize_forward_slashes(raw_path);
        let has_base_alias = self.base_norm != self.canon_base_norm;
        if let Some(rest) = norm
            .strip_prefix(self.base_norm.as_str())
            .filter(|r| r.is_empty() || r.starts_with('/'))
        {
            let mut out = if has_base_alias && rest.starts_with('/') {
                vec![norm.clone(), format!("{}{rest}", self.canon_base_norm)]
            } else {
                vec![norm]
            };
            append_windows_drive_case_variants(&mut out);
            return out;
        }
        if let Some(rest) = norm
            .strip_prefix(self.canon_base_norm.as_str())
            .filter(|r| r.is_empty() || r.starts_with('/'))
        {
            let mut out = if has_base_alias && rest.starts_with('/') {
                vec![norm.clone(), format!("{}{rest}", self.base_norm)]
            } else {
                vec![norm]
            };
            append_windows_drive_case_variants(&mut out);
            return out;
        }
        self.lookup_keys_for_path(raw_path)
    }

    fn apply_persisted_snapshot(&mut self, snapshot: PersistedProgramSnapshot) {
        self.source_to_output_path.clear();
        self.cached_js.clear();
        self.cached_maps.clear();
        self.emitted_dts_by_output_path.clear();
        self.ts_to_resources.clear();
        self.resource_to_owners.clear();
        self.file_to_hmr_ids.clear();
        self.hmr_updates.clear();
        self.hmr_id_to_class.clear();

        self.cached_js.reserve(snapshot.files.len() * 2);
        self.source_to_output_path.reserve(snapshot.files.len());

        for entry in snapshot.files {
            self.source_to_output_path
                .insert(entry.sf_name.clone(), entry.js_out_path.clone());
            self.emitted_dts_by_output_path
                .insert(entry.js_out_path.clone(), entry.dts);

            let js_arc: Arc<str> = Arc::from(entry.js.as_str());
            let map_arc: Option<Arc<str>> = entry.map_json.as_deref().map(Arc::from);

            let sf_keys = self.fast_alias_keys_for_path(&entry.sf_name);
            let out_keys = if entry.js_out_path == entry.sf_name {
                Vec::new()
            } else {
                self.fast_alias_keys_for_path(&entry.js_out_path)
            };
            let stem_js = default_stem_js_path(&entry.sf_name);
            let stem_keys = if stem_js == entry.js_out_path {
                Vec::new()
            } else {
                self.fast_alias_keys_for_path(&stem_js)
            };

            for key in sf_keys
                .iter()
                .chain(out_keys.iter())
                .chain(stem_keys.iter())
            {
                self.cached_js.insert(key.clone(), Arc::clone(&js_arc));
                if let Some(ref m) = map_arc {
                    self.cached_maps.insert(key.clone(), Arc::clone(m));
                }
            }

            if !entry.resources.is_empty() {
                for sf_key in &sf_keys {
                    self.ts_to_resources
                        .insert(sf_key.clone(), entry.resources.clone());
                }
                for dep in &entry.resources {
                    for res_key in self.fast_alias_keys_for_path(dep) {
                        let owners = self.resource_to_owners.entry(res_key).or_default();
                        push_unique_string(owners, entry.sf_name.clone());
                    }
                }
            }

            if !entry.hmr_ids.is_empty() {
                for sf_key in sf_keys {
                    self.file_to_hmr_ids.insert(sf_key, entry.hmr_ids.clone());
                }
            }
        }

        for emitted in snapshot.extra_outputs {
            if !emitted.js.is_empty() {
                let js_arc: Arc<str> = Arc::from(emitted.js.as_str());
                for key in self.fast_alias_keys_for_path(&emitted.path) {
                    self.cached_js.insert(key, Arc::clone(&js_arc));
                }
            }
            self.emitted_dts_by_output_path
                .insert(emitted.path, emitted.dts);
        }

        {
            let mut styles_guard = self.compiled_styles.lock().unwrap();
            let mut partials_guard = self.sass_partials.lock().unwrap();
            styles_guard.clear();
            partials_guard.clear();
            for style in snapshot.compiled_styles {
                let css_arc: Arc<str> = Arc::from(style.css.as_str());
                let partials_arc: Arc<[String]> = Arc::from(style.partials);
                for key in self.fast_alias_keys_for_path(&style.path) {
                    styles_guard.insert(key.clone(), Arc::clone(&css_arc));
                    partials_guard.insert(key, Arc::clone(&partials_arc));
                }
            }
        }

        self.diagnostics = snapshot.diagnostics;
        self.was_restored_from_disk_cache = true;
        self.needs_compiler_hydration = true;
        if self.defer_active {
            self.defer_active = false;
            *self.deferred_outcome.lock().unwrap() =
                Some((None, self.diagnostics.clone(), 0));
        }
    }
}

/// Overlay [`FileSystem`] wrapping [`OsFileSystem`] for [`NgrsProgram`]:
/// 1. Transparently redirects `fileReplacements` (`replace` -> `with`) on file reads/stats while
///    preserving `replace`'s logical path identity.
/// 2. Keeps synthesized `.ts` shims in memory and ignores `.js`/`.d.ts`/`.map` writes so the user's
///    working tree on disk is never polluted by in-memory dev/bundler compilations.
pub(crate) struct ProjectOverlayFileSystem {
    os_fs: Arc<OsFileSystem>,
    replacements: HashMap<AbsoluteFsPath, AbsoluteFsPath>,
    reverse_replacements: HashMap<AbsoluteFsPath, Vec<AbsoluteFsPath>>,
    memory_shims: Mutex<HashMap<AbsoluteFsPath, Vec<u8>>>,
    resource_overrides: Mutex<HashMap<AbsoluteFsPath, Vec<u8>>>,
}

impl ProjectOverlayFileSystem {
    pub(crate) fn new(
        os_fs: Arc<OsFileSystem>,
        base_path: &AbsoluteFsPath,
        file_replacements: &[FileReplacement],
    ) -> Result<Self, String> {
        let mut replacements = HashMap::new();
        let mut reverse_replacements: HashMap<AbsoluteFsPath, Vec<AbsoluteFsPath>> = HashMap::new();

        for entry in file_replacements {
            let with_abs = resolve_project_path(&os_fs, base_path, &entry.with);
            if !os_fs.exists(&with_abs) || !os_fs.stat(&with_abs).is_ok_and(|s| s.is_file()) {
                return Err(format!(
                    "The '{with_abs}' path in file replacements does not exist."
                ));
            }
            let with_canon = canonicalize_with_existing_ancestor(&with_abs, &os_fs);

            let replace_abs = if os_fs.is_rooted(&entry.replace) {
                os_fs.resolve(&[entry.replace.as_str()])
            } else {
                let candidate_base = os_fs.resolve(&[base_path.as_str(), entry.replace.as_str()]);
                if os_fs.exists(&candidate_base) || !os_fs.exists(&os_fs.resolve(&[entry.replace.as_str()])) {
                    candidate_base
                } else {
                    os_fs.resolve(&[entry.replace.as_str()])
                }
            };
            let replace_canon = canonicalize_with_existing_ancestor(&replace_abs, &os_fs);

            replacements.insert(replace_abs.clone(), with_canon.clone());
            replacements.insert(replace_canon.clone(), with_canon.clone());

            for wk in [with_abs, with_canon] {
                let vec = reverse_replacements.entry(wk).or_default();
                if !vec.contains(&replace_abs) {
                    vec.push(replace_abs.clone());
                }
                if !vec.contains(&replace_canon) {
                    vec.push(replace_canon.clone());
                }
            }
        }

        Ok(Self {
            os_fs,
            replacements,
            reverse_replacements,
            memory_shims: Mutex::new(HashMap::new()),
            resource_overrides: Mutex::new(HashMap::new()),
        })
    }

    fn upsert_resource_overrides(&self, base_path: &AbsoluteFsPath, files: &[VirtualFile]) {
        let mut overrides = self.resource_overrides.lock().unwrap();
        for vf in files {
            let abs = resolve_project_path(&self.os_fs, base_path, &vf.path);
            let canon = canonicalize_with_existing_ancestor(&abs, &self.os_fs);
            let bytes = vf.content.as_bytes().to_vec();
            overrides.insert(abs.clone(), bytes.clone());
            if canon != abs {
                overrides.insert(canon, bytes);
            }
        }
    }

    fn clear_resource_overrides(&self) {
        self.resource_overrides.lock().unwrap().clear();
    }

    fn has_resource_override(&self, raw_path: &str) -> bool {
        let abs = self.os_fs.resolve(&[raw_path]);
        let guard = self.resource_overrides.lock().unwrap();
        if guard.contains_key(&abs) {
            return true;
        }
        let target = self.mapped_target(&abs);
        guard.contains_key(target)
    }

    #[inline]
    fn mapped_target<'a>(&'a self, path: &'a AbsoluteFsPath) -> &'a AbsoluteFsPath {
        self.replacements.get(path).unwrap_or(path)
    }

    fn replaces_for_with(&self, with_path: &AbsoluteFsPath) -> Option<&[AbsoluteFsPath]> {
        self.reverse_replacements.get(with_path).map(Vec::as_slice)
    }
}

impl PathManipulation for ProjectOverlayFileSystem {
    fn extname(&self, path: &str) -> String {
        self.os_fs.extname(path)
    }

    fn is_root(&self, path: &AbsoluteFsPath) -> bool {
        self.os_fs.is_root(path)
    }

    fn is_rooted(&self, path: &str) -> bool {
        self.os_fs.is_rooted(path)
    }

    fn dirname_str(&self, file: &str) -> String {
        self.os_fs.dirname_str(file)
    }

    fn join_str(&self, base_path: &str, paths: &[&str]) -> String {
        self.os_fs.join_str(base_path, paths)
    }

    fn relative_str(&self, from: &str, to: &str) -> RelativePath {
        self.os_fs.relative_str(from, to)
    }

    fn basename(&self, file_path: &str, extension: Option<&str>) -> PathSegment {
        self.os_fs.basename(file_path, extension)
    }

    fn normalize_str(&self, path: &str) -> String {
        self.os_fs.normalize_str(path)
    }

    fn resolve(&self, paths: &[&str]) -> AbsoluteFsPath {
        self.os_fs.resolve(paths)
    }

    fn pwd(&self) -> AbsoluteFsPath {
        self.os_fs.pwd()
    }

    fn chdir(&self, path: &AbsoluteFsPath) {
        self.os_fs.chdir(path);
    }
}

impl ReadonlyFileSystem for ProjectOverlayFileSystem {
    fn is_case_sensitive(&self) -> bool {
        self.os_fs.is_case_sensitive()
    }

    fn exists(&self, path: &AbsoluteFsPath) -> bool {
        if self.memory_shims.lock().unwrap().contains_key(path)
            || self.resource_overrides.lock().unwrap().contains_key(path)
        {
            return true;
        }
        let target = self.mapped_target(path);
        if self.resource_overrides.lock().unwrap().contains_key(target) {
            return true;
        }
        self.os_fs.exists(target)
    }

    fn read_file(&self, path: &AbsoluteFsPath) -> FsResult<String> {
        if let Some(bytes) = self.memory_shims.lock().unwrap().get(path).cloned() {
            return String::from_utf8(bytes).map_err(|e| FileSystemError::Io {
                path: path.as_str().to_owned(),
                message: e.to_string(),
            });
        }
        let target = self.mapped_target(path);
        let override_bytes = {
            let guard = self.resource_overrides.lock().unwrap();
            guard.get(path).or_else(|| guard.get(target)).cloned()
        };
        if let Some(bytes) = override_bytes {
            return String::from_utf8(bytes).map_err(|e| FileSystemError::Io {
                path: path.as_str().to_owned(),
                message: e.to_string(),
            });
        }
        self.os_fs.read_file(target)
    }

    fn read_file_buffer(&self, path: &AbsoluteFsPath) -> FsResult<Vec<u8>> {
        if let Some(bytes) = self.memory_shims.lock().unwrap().get(path).cloned() {
            return Ok(bytes);
        }
        let target = self.mapped_target(path);
        let override_bytes = {
            let guard = self.resource_overrides.lock().unwrap();
            guard.get(path).or_else(|| guard.get(target)).cloned()
        };
        if let Some(bytes) = override_bytes {
            return Ok(bytes);
        }
        self.os_fs.read_file_buffer(target)
    }

    fn readdir(&self, path: &AbsoluteFsPath) -> FsResult<Vec<PathSegment>> {
        self.os_fs.readdir(path)
    }

    fn lstat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
        if self.memory_shims.lock().unwrap().contains_key(path)
            || self.resource_overrides.lock().unwrap().contains_key(path)
        {
            return Ok(FileStats::file());
        }
        let target = self.mapped_target(path);
        if self.resource_overrides.lock().unwrap().contains_key(target) {
            return Ok(FileStats::file());
        }
        self.os_fs.lstat(target)
    }

    fn stat(&self, path: &AbsoluteFsPath) -> FsResult<FileStats> {
        if self.memory_shims.lock().unwrap().contains_key(path)
            || self.resource_overrides.lock().unwrap().contains_key(path)
        {
            return Ok(FileStats::file());
        }
        let target = self.mapped_target(path);
        if self.resource_overrides.lock().unwrap().contains_key(target) {
            return Ok(FileStats::file());
        }
        self.os_fs.stat(target)
    }

    fn realpath(&self, file_path: &AbsoluteFsPath) -> FsResult<AbsoluteFsPath> {
        if self.memory_shims.lock().unwrap().contains_key(file_path)
            || self.resource_overrides.lock().unwrap().contains_key(file_path)
            || self.replacements.contains_key(file_path)
        {
            return Ok(canonicalize_with_existing_ancestor(file_path, &self.os_fs));
        }
        self.os_fs.realpath(file_path)
    }

    fn get_default_lib_location(&self) -> AbsoluteFsPath {
        self.os_fs.get_default_lib_location()
    }
}

impl FileSystem for ProjectOverlayFileSystem {
    fn write_file(&self, path: &AbsoluteFsPath, data: &[u8], _exclusive: bool) -> FsResult<()> {
        if is_non_dts_ts_source_path(path.as_str()) {
            let canon = canonicalize_with_existing_ancestor(path, &self.os_fs);
            let mut shims = self.memory_shims.lock().unwrap();
            shims.insert(path.clone(), data.to_vec());
            if canon != *path {
                shims.insert(canon, data.to_vec());
            }
        }
        Ok(())
    }

    fn remove_file(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        self.memory_shims.lock().unwrap().remove(path);
        Ok(())
    }

    fn symlink(&self, _target: &AbsoluteFsPath, _path: &AbsoluteFsPath) -> FsResult<()> {
        Ok(())
    }

    fn copy_file(&self, _from: &AbsoluteFsPath, _to: &AbsoluteFsPath) -> FsResult<()> {
        Ok(())
    }

    fn move_file(&self, _from: &AbsoluteFsPath, _to: &AbsoluteFsPath) -> FsResult<()> {
        Ok(())
    }

    fn ensure_dir(&self, _path: &AbsoluteFsPath) -> FsResult<()> {
        Ok(())
    }

    fn remove_deep(&self, path: &AbsoluteFsPath) -> FsResult<()> {
        let prefix = format!("{}/", path.as_str().trim_end_matches('/'));
        self.memory_shims
            .lock()
            .unwrap()
            .retain(|k, _| k != path && !k.as_str().starts_with(&prefix));
        Ok(())
    }
}

/// `tsrs_compiler::CompilerHost` wrapper caching parsed `P<SourceFile>` ASTs across incremental
/// [`NgrsProgram::rebuild`] runs so unchanged `.ts`, `.d.ts`, and `bundled:///libs/*`
/// files preserve pointer identity for `IncrementalCompilation`.
pub(crate) struct ProjectSourceFileCacheHost {
    inner: Arc<dyn CompilerHost>,
    cache: Arc<Mutex<FxHashMap<String, P<SourceFile>>>>,
    old_program: Mutex<Option<&'static Program>>,
    fs: Arc<dyn FileSystem>,
}

impl ProjectSourceFileCacheHost {
    fn clear_old_program(&self) {
        *self.old_program.lock().unwrap() = None;
    }
}

impl CompilerHost for ProjectSourceFileCacheHost {
    fn fs(&self) -> &dyn tsrs_vfs::FS {
        self.inner.fs()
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
        let norm = normalize_forward_slashes(&opts.file_name);
        if let Some(&cached_sf) = self.cache.lock().unwrap().get(&norm)
            && cached_sf.canonical_source_file().is_none()
        {
            return Some(cached_sf);
        }

        let old_prog_opt = *self.old_program.lock().unwrap();
        if let Some(old_prog) = old_prog_opt
            && let Some(old_sf) = old_prog.get_source_file_by_path(&opts.path)
            && old_sf.canonical_source_file().is_none()
        {
            if opts.file_name.starts_with("bundled:///") {
                self.cache.lock().unwrap().insert(norm, old_sf);
                return Some(old_sf);
            }
            let abs = self.fs.resolve(&[opts.file_name.as_str()]);
            if let Ok(disk_text) = self.fs.read_file(&abs)
                && disk_text == old_sf.text()
            {
                self.cache.lock().unwrap().insert(norm, old_sf);
                return Some(old_sf);
            }
        }

        let parsed = self.inner.get_source_file(opts)?;
        if parsed.canonical_source_file().is_none() {
            self.cache.lock().unwrap().insert(norm, parsed);
        }
        Some(parsed)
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
        path: tspath::Path,
    ) -> Option<P<tsrs_tsoptions::ParsedCommandLine>> {
        self.inner.get_resolved_project_reference(file_name, path)
    }
}

pub(crate) fn is_os_or_user_home_dir_str(path: &str) -> bool {
    let norm = path.replace('\\', "/");
    let trimmed = norm.trim_end_matches('/');
    if trimmed.is_empty() || (trimmed.len() == 2 && trimmed.as_bytes()[1] == b':') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "/users" | "/home" | "/var" | "/private" | "/tmp" | "/private/tmp" | "/private/var"
    ) {
        return true;
    }
    for prefix in ["/users/", "/home/"] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && !rest.is_empty()
            && !rest.contains('/')
        {
            return true;
        }
    }
    for env_key in ["HOME", "USERPROFILE"] {
        if let Ok(home) = std::env::var(env_key) {
            let home_norm = home.replace('\\', "/");
            let home_trimmed = home_norm.trim_end_matches('/');
            if !home_trimmed.is_empty() && trimmed.eq_ignore_ascii_case(home_trimmed) {
                return true;
            }
        }
    }
    false
}

/// Walks upward from `tsconfig_path` to discover the enclosing Angular / Nx / monorepo workspace
/// root (`angular.json`, `nx.json`, `pnpm-workspace.yaml`), or parent `package.json` when the
/// tsconfig resides in a hidden/config subdirectory (`.storybook`, `.angular`, `config`).
/// Strictly stops before the OS root or user home directory so `/Users/<user>` is never chosen.
pub(crate) fn detect_workspace_root_for_tsconfig(tsconfig_path: &str, fs: &dyn FileSystem) -> Option<String> {
    let resolved = calc_project_file_and_base_path(tsconfig_path, fs);
    let base_str = resolved.base_path.as_str().to_owned();
    let mut cur = base_str.clone();
    let mut nearest_pkg_dir: Option<String> = None;

    for _ in 0..12 {
        if cur.is_empty() || is_os_or_user_home_dir_str(&cur) {
            break;
        }
        for ws_marker in ["angular.json", "nx.json", "pnpm-workspace.yaml"] {
            let marker_path = AbsoluteFsPath::new_unchecked(fs.join_str(&cur, &[ws_marker]));
            if fs.exists(&marker_path) {
                return Some(cur);
            }
        }
        if nearest_pkg_dir.is_none() {
            let pkg_path = AbsoluteFsPath::new_unchecked(fs.join_str(&cur, &["package.json"]));
            if fs.exists(&pkg_path) {
                nearest_pkg_dir = Some(cur.clone());
            }
        }
        let parent = fs.dirname_str(&cur);
        if parent == cur {
            break;
        }
        cur = parent;
    }

    nearest_pkg_dir.or_else(|| (!is_os_or_user_home_dir_str(&base_str)).then_some(base_str))
}

pub(crate) fn load_project_configuration(
    tsconfig_path: &str,
    project_options: &NgrsProgramOptions,
    fs: &Arc<dyn FileSystem>,
) -> ParsedConfiguration {
    let mut config = read_configuration_with_fs(tsconfig_path, None, None, fs);

    let effective_ws_root = project_options
        .workspace_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| fs.resolve(&[s]).into_string())
        .or_else(|| detect_workspace_root_for_tsconfig(tsconfig_path, fs.as_ref()));
    if let Some(ref ws_root) = effective_ws_root {
        config.ng_options.workspace_root = Some(ws_root.clone());
    }

    if let Some(ref extras) = project_options.extra_root_names {
        let base_dir = effective_ws_root.as_deref().unwrap_or(".");
        for raw_extra in extras {
            let trimmed = raw_extra.trim();
            if trimmed.is_empty() {
                continue;
            }
            let resolved = if fs.is_rooted(trimmed) {
                fs.resolve(&[trimmed]).into_string()
            } else {
                fs.resolve(&[base_dir, trimmed]).into_string()
            };
            if !config.root_names.contains(&resolved) {
                config.root_names.push(resolved);
            }
        }
    }

    if let Some(mode_str) = project_options.compilation_mode.as_deref() {
        config.ng_options.compilation_mode = parse_compilation_mode(Some(mode_str));
    }
    if let Some(hmr) = project_options.hmr {
        config.ng_options.enable_hmr = hmr;
    }
    if let Some(stb) = project_options.support_test_bed {
        config.ng_options.support_test_bed = stb;
    }
    if let Some(sjm) = project_options.support_jit_mode {
        config.ng_options.support_jit_mode = sjm;
    }
    if let Some(enable_ns) = project_options.enable_css_var_namespacing {
        config.ng_options.enable_css_var_namespacing = Some(enable_ns);
    }
    if let Some(sm) = project_options.source_map {
        config.ts_options.source_map = if sm { Tristate::True } else { Tristate::False };
    }
    if let Some(udfcf) = project_options.use_define_for_class_fields {
        config.ts_options.use_define_for_class_fields = if udfcf {
            Tristate::True
        } else {
            Tristate::False
        };
    }
    if project_options.emit_dts == Some(false)
        || (project_options.emit_dts.is_none() && project_options.hmr == Some(true))
    {
        config.ts_options.declaration = Tristate::False;
        config.ts_options.declaration_map = Tristate::False;
    }

    let fast_mode = project_options.fast.unwrap_or_else(|| {
        std::env::var("NGRS_FAST")
            .ok()
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    });
    if fast_mode {
        tsrs_core::fast::set_enabled(true);
        tsrs_compiler::enable_lazy_dts();
    }

    // Keep `single_threaded = False` even when `skip_typecheck == Some(true)` so `tsrs` parsing,
    // binding, Angular 75-phase template IR compilation, `ShadowCss`, and JS emit stay multi-core.
    // Default `checkers`: `2` in dev/watch mode (`4` when `fast` is enabled), `4` in one-shot prod
    // builds (or `tsrs` auto-scaled fast multi-core count when `fast` is enabled), `1` when
    // `skip_typecheck` is enabled. Configurable via `project_options.checkers`, `tsconfig.json`,
    // or `NGRS_CHECKERS`.
    config.ts_options.single_threaded = if project_options.single_threaded == Some(true) {
        Tristate::True
    } else {
        Tristate::False
    };
    if config.ts_options.single_threaded != Tristate::True {
        let explicit_opt_checkers = project_options
            .checkers
            .filter(|&n| n > 0)
            .map(i64::from);
        if let Some(n) = explicit_opt_checkers {
            config.ts_options.checkers = Some(n);
        } else if config.ts_options.checkers.is_none() {
            let env_checkers = std::env::var("NGRS_CHECKERS")
                .ok()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|&n| n > 0);
            if let Some(n) = env_checkers {
                config.ts_options.checkers = Some(n);
            } else if project_options.skip_typecheck == Some(true) {
                config.ts_options.checkers = Some(1);
            } else if fast_mode && project_options.one_shot == Some(true) {
                // Leave `None` so `tsrs` `--fast` uses its full multi-core `default_checker_count`
                // with FENNEL locality assignment!
                config.ts_options.checkers = None;
            } else if project_options.one_shot == Some(true) || fast_mode {
                config.ts_options.checkers = Some(4);
            } else {
                config.ts_options.checkers = Some(2);
            }
        }
    }
    // Configure optional `tsrs` checker-recycling memory target (`checkerpool.rs`) ONLY when
    // explicitly requested via `TSRS_MAX_MEMORY`, `project_options.max_memory`, or `NGRS_MAX_MEMORY`
    // (disabled by default, matching upstream `tsrs`).
    if std::env::var_os("TSRS_MAX_MEMORY").is_none() {
        let configured_bytes = project_options
            .max_memory
            .as_deref()
            .and_then(tsrs_compiler::parse_memory_size)
            .or_else(|| {
                std::env::var("NGRS_MAX_MEMORY")
                    .ok()
                    .and_then(|v| tsrs_compiler::parse_memory_size(&v))
            });
        if let Some(bytes) = configured_bytes {
            tsrs_compiler::set_max_memory_from_cli(bytes);
        }
    }
    // Ensure in-memory JS emission is never suppressed by `"noEmit": true` or remapped by
    // `"outDir": "./out-tsc/app"` in Angular CLI Vite/bundler tsconfigs.
    config.ts_options.no_emit = Tristate::False;
    config.ts_options.out_dir.clear();
    if config.ng_options.compilation_mode == CompilationMode::Local {
        config.ts_options.no_emit_on_error = Tristate::False;
    }
    config.ng_options.ts_options = P::new(config.ts_options.clone());
    config
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct WatchedFileStamp {
    path: String,
    mtime_secs: u64,
    mtime_nanos: u32,
    size: u64,
    hash128: Option<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct PersistedEmittedSource {
    sf_name: String,
    js_out_path: String,
    js: String,
    map_json: Option<String>,
    dts: Option<String>,
    resources: Vec<String>,
    hmr_ids: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct PersistedCompiledStyle {
    path: String,
    css: String,
    partials: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct PersistedProgramSnapshot {
    root_names: Vec<String>,
    files: Vec<PersistedEmittedSource>,
    extra_outputs: Vec<EmittedFile>,
    compiled_styles: Vec<PersistedCompiledStyle>,
    diagnostics: Vec<NgrsDiagnostic>,
    watched_files: Vec<WatchedFileStamp>,
}

pub(crate) struct PendingProgramSnapshot {
    cache_root_dir: String,
    program_cache_key: String,
    root_names: Vec<String>,
    files: Vec<PersistedEmittedSource>,
    extra_outputs: Vec<EmittedFile>,
    compiled_styles: Vec<PersistedCompiledStyle>,
    candidate_watch_paths: Vec<String>,
}

pub(crate) fn append_windows_drive_case_variants(keys: &mut Vec<String>) {
    let orig_len = keys.len();
    for idx in 0..orig_len {
        let bytes = keys[idx].as_bytes();
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'/'
        {
            let flipped = if bytes[0].is_ascii_uppercase() {
                bytes[0].to_ascii_lowercase() as char
            } else {
                bytes[0].to_ascii_uppercase() as char
            };
            let alt = format!("{flipped}{}", &keys[idx][1..]);
            push_unique_string(keys, alt);
        }
    }
}

pub(crate) fn compute_program_cache_key(
    project_file: &AbsoluteFsPath,
    os_fs: &OsFileSystem,
    base_norm: &str,
    canon_base_norm: &str,
    cache_root_dir: &str,
    project_options: &NgrsProgramOptions,
    cached_config: &ParsedConfiguration,
) -> String {
    let canon_project = normalize_forward_slashes(
        canonicalize_with_existing_ancestor(project_file, os_fs).as_str(),
    );
    let opts_json = serde_json::to_string(project_options).unwrap_or_default();
    let cfg_fingerprint = format!(
        "{:?}|{:?}|{}",
        cached_config.ts_options,
        cached_config.ng_options.compilation_mode,
        cached_config.ng_options.angular_core_version.as_deref().unwrap_or("")
    );
    fnv1a_128_hex(&[
        "ngrs-program-snapshot-v1",
        env!("CARGO_PKG_VERSION"),
        &canon_project,
        base_norm,
        canon_base_norm,
        cache_root_dir,
        &opts_json,
        &cfg_fingerprint,
    ])
}

const SNAPSHOT_BIN_MAGIC: &[u8; 8] = b"NGRSNAP2";

fn bin_put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn bin_put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn bin_put_str(out: &mut Vec<u8>, s: &str) {
    bin_put_u32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

fn bin_put_opt_str(out: &mut Vec<u8>, opt: Option<&str>) {
    match opt {
        Some(s) => {
            out.push(1);
            bin_put_str(out, s);
        }
        None => out.push(0),
    }
}

fn bin_put_str_vec(out: &mut Vec<u8>, list: &[String]) {
    bin_put_u32(out, list.len() as u32);
    for s in list {
        bin_put_str(out, s);
    }
}

struct BinCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> BinCursor<'a> {
    fn new(buf: &'a [u8], pos: usize) -> Self {
        Self { buf, pos }
    }

    fn read_u8(&mut self) -> Option<u8> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u32(&mut self) -> Option<u32> {
        let end = self.pos.checked_add(4)?;
        let s = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_u64(&mut self) -> Option<u64> {
        let end = self.pos.checked_add(8)?;
        let s = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(u64::from_le_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    fn read_bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.read_u32()? as usize;
        let end = self.pos.checked_add(len)?;
        let slice = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn read_str(&mut self) -> Option<String> {
        let bytes = self.read_bytes()?;
        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }

    fn read_opt_str(&mut self) -> Option<Option<String>> {
        match self.read_u8()? {
            0 => Some(None),
            1 => self.read_str().map(Some),
            _ => None,
        }
    }

    fn read_str_vec(&mut self) -> Option<Vec<String>> {
        let count = self.read_u32()? as usize;
        if count > 1_000_000 {
            return None;
        }
        let mut out = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            out.push(self.read_str()?);
        }
        Some(out)
    }
}

pub(crate) fn encode_persisted_program_snapshot(snap: &PersistedProgramSnapshot) -> Vec<u8> {
    let approx_js_bytes: usize = snap
        .files
        .iter()
        .map(|f| {
            64 + f.sf_name.len()
                + f.js_out_path.len()
                + f.js.len()
                + f.map_json.as_ref().map_or(0, String::len)
                + f.dts.as_ref().map_or(0, String::len)
        })
        .sum();
    let mut out = Vec::with_capacity(256 + approx_js_bytes);
    out.extend_from_slice(SNAPSHOT_BIN_MAGIC);

    bin_put_str_vec(&mut out, &snap.root_names);

    bin_put_u32(&mut out, snap.files.len() as u32);
    for f in &snap.files {
        bin_put_str(&mut out, &f.sf_name);
        bin_put_str(&mut out, &f.js_out_path);
        bin_put_str(&mut out, &f.js);
        bin_put_opt_str(&mut out, f.map_json.as_deref());
        bin_put_opt_str(&mut out, f.dts.as_deref());
        bin_put_str_vec(&mut out, &f.resources);
        bin_put_str_vec(&mut out, &f.hmr_ids);
    }

    bin_put_u32(&mut out, snap.extra_outputs.len() as u32);
    for e in &snap.extra_outputs {
        bin_put_str(&mut out, &e.path);
        bin_put_str(&mut out, &e.js);
        bin_put_opt_str(&mut out, e.dts.as_deref());
    }

    bin_put_u32(&mut out, snap.compiled_styles.len() as u32);
    for cs in &snap.compiled_styles {
        bin_put_str(&mut out, &cs.path);
        bin_put_str(&mut out, &cs.css);
        bin_put_str_vec(&mut out, &cs.partials);
    }

    let diag_json = serde_json::to_vec(&snap.diagnostics).unwrap_or_else(|_| b"[]".to_vec());
    bin_put_u32(&mut out, diag_json.len() as u32);
    out.extend_from_slice(&diag_json);

    bin_put_u32(&mut out, snap.watched_files.len() as u32);
    for wf in &snap.watched_files {
        bin_put_str(&mut out, &wf.path);
        bin_put_u64(&mut out, wf.mtime_secs);
        bin_put_u32(&mut out, wf.mtime_nanos);
        bin_put_u64(&mut out, wf.size);
        bin_put_opt_str(&mut out, wf.hash128.as_deref());
    }

    out
}

pub(crate) fn decode_persisted_program_snapshot(raw: &[u8]) -> Option<PersistedProgramSnapshot> {
    if !raw.starts_with(SNAPSHOT_BIN_MAGIC) {
        return serde_json::from_slice::<PersistedProgramSnapshot>(raw).ok();
    }
    let mut cur = BinCursor::new(raw, SNAPSHOT_BIN_MAGIC.len());
    let root_names = cur.read_str_vec()?;

    let files_len = cur.read_u32()? as usize;
    if files_len > 1_000_000 {
        return None;
    }
    let mut files = Vec::with_capacity(files_len.min(4096));
    for _ in 0..files_len {
        files.push(PersistedEmittedSource {
            sf_name: cur.read_str()?,
            js_out_path: cur.read_str()?,
            js: cur.read_str()?,
            map_json: cur.read_opt_str()?,
            dts: cur.read_opt_str()?,
            resources: cur.read_str_vec()?,
            hmr_ids: cur.read_str_vec()?,
        });
    }

    let extra_len = cur.read_u32()? as usize;
    if extra_len > 1_000_000 {
        return None;
    }
    let mut extra_outputs = Vec::with_capacity(extra_len.min(1024));
    for _ in 0..extra_len {
        extra_outputs.push(EmittedFile {
            path: cur.read_str()?,
            js: cur.read_str()?,
            dts: cur.read_opt_str()?,
        });
    }

    let styles_len = cur.read_u32()? as usize;
    if styles_len > 1_000_000 {
        return None;
    }
    let mut compiled_styles = Vec::with_capacity(styles_len.min(1024));
    for _ in 0..styles_len {
        compiled_styles.push(PersistedCompiledStyle {
            path: cur.read_str()?,
            css: cur.read_str()?,
            partials: cur.read_str_vec()?,
        });
    }

    let diag_bytes = cur.read_bytes()?;
    let diagnostics: Vec<NgrsDiagnostic> = serde_json::from_slice(diag_bytes).ok()?;

    let watched_len = cur.read_u32()? as usize;
    if watched_len > 1_000_000 {
        return None;
    }
    let mut watched_files = Vec::with_capacity(watched_len.min(4096));
    for _ in 0..watched_len {
        watched_files.push(WatchedFileStamp {
            path: cur.read_str()?,
            mtime_secs: cur.read_u64()?,
            mtime_nanos: cur.read_u32()?,
            size: cur.read_u64()?,
            hash128: cur.read_opt_str()?,
        });
    }

    Some(PersistedProgramSnapshot {
        root_names,
        files,
        extra_outputs,
        compiled_styles,
        diagnostics,
        watched_files,
    })
}

pub(crate) fn finalize_and_persist_snapshot(
    pending: PendingProgramSnapshot,
    diagnostics: &[NgrsDiagnostic],
) {
    let stamp_one = |raw_p: String| -> Option<WatchedFileStamp> {
        let (mtime_secs, mtime_nanos, size) = stat_mtime_and_size(&raw_p)?;
        let norm_p = normalize_forward_slashes(&raw_p);
        let hash128 = if !norm_p.contains("/node_modules/") && size <= 4 * 1024 * 1024 {
            std::fs::read(&raw_p)
                .ok()
                .map(|bytes| fnv1a_128_bytes(&bytes))
        } else {
            None
        };
        Some(WatchedFileStamp {
            path: raw_p,
            mtime_secs,
            mtime_nanos,
            size,
            hash128,
        })
    };

    let watched_opt: Option<Vec<WatchedFileStamp>> = if pending.candidate_watch_paths.len() >= 32 {
        use rayon::prelude::*;
        ngrs_ngtsc::worker_pool().install(|| {
            pending
                .candidate_watch_paths
                .into_par_iter()
                .map(stamp_one)
                .collect()
        })
    } else {
        pending
            .candidate_watch_paths
            .into_iter()
            .map(stamp_one)
            .collect()
    };
    let Some(watched_files) = watched_opt else {
        return;
    };

    let snapshot = PersistedProgramSnapshot {
        root_names: pending.root_names,
        files: pending.files,
        extra_outputs: pending.extra_outputs,
        compiled_styles: pending.compiled_styles,
        diagnostics: diagnostics.to_vec(),
        watched_files,
    };
    let bytes = encode_persisted_program_snapshot(&snapshot);
    disk_cache::NativeDiskCache::open_for(&pending.cache_root_dir).set_bytes(
        "program",
        &pending.program_cache_key,
        &bytes,
    );
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct DiskSassCacheEntry {
    css: String,
    partials: Vec<(String, u64, u32, u64)>,
}

fn append_unique_sass_warnings(
    diagnostics: &mut Vec<NgrsDiagnostic>,
    sass_warnings: &Mutex<IndexMap<String, Vec<NgrsDiagnostic>>>,
) {
    let sw_guard = sass_warnings.lock().unwrap();
    if sw_guard.is_empty() {
        return;
    }
    let mut seen: FxHashSet<(
        i32,
        String,
        Option<String>,
        Option<u32>,
        Option<u32>,
        Option<Vec<NgrsRelatedInformation>>,
    )> = diagnostics
        .iter()
        .map(|d| {
            (
                d.code,
                d.message.clone(),
                d.file.clone(),
                d.line,
                d.column,
                d.related_information.clone(),
            )
        })
        .collect();
    for sw in sw_guard.values() {
        for w in sw {
            let key = (
                w.code,
                w.message.clone(),
                w.file.clone(),
                w.line,
                w.column,
                w.related_information.clone(),
            );
            if seen.insert(key) {
                diagnostics.push(w.clone());
            }
        }
    }
}

pub(crate) fn fnv1a_128_bytes(bytes: &[u8]) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for &b in bytes {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0100_0000_01b3);
        h2 ^= u64::from(b).rotate_left(3);
        h2 = h2.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h1:016x}{h2:016x}")
}

pub(crate) fn fnv1a_128_hex(parts: &[&str]) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for part in parts {
        for &b in part.as_bytes() {
            h1 ^= u64::from(b);
            h1 = h1.wrapping_mul(0x0100_0000_01b3);
            h2 ^= u64::from(b).rotate_left(3);
            h2 = h2.wrapping_mul(0x0100_0000_01b3);
        }
        h1 ^= 0xff;
        h1 = h1.wrapping_mul(0x0100_0000_01b3);
        h2 ^= 0xfe;
        h2 = h2.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h1:016x}{h2:016x}")
}

pub(crate) fn stat_mtime_and_size(path_str: &str) -> Option<(u64, u32, u64)> {
    let meta = std::fs::metadata(path_str).ok()?;
    let (secs, nanos) = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
    Some((secs, nanos, meta.len()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_native_sass_resource_transform(
    inline_style_language: Option<&str>,
    include_paths: &[String],
    silence_deprecations: &[String],
    base_path: &AbsoluteFsPath,
    cache_root_dir: Option<&str>,
    disable_external_sass: bool,
    track_partials: bool,
    store_compiled_styles: bool,
    overlay_fs: Arc<ProjectOverlayFileSystem>,
    compiled_styles: Arc<Mutex<FxHashMap<String, Arc<str>>>>,
    sass_partials: Arc<Mutex<FxHashMap<String, Arc<[String]>>>>,
    sass_warnings: Arc<Mutex<IndexMap<String, Vec<NgrsDiagnostic>>>>,
    failed_external_sass: Arc<Mutex<FxHashSet<String>>>,
) -> Option<Arc<ngrs_ngtsc::core::ResourceTransformFn>> {
    let silence_owned: Vec<String> = silence_deprecations.to_vec();
    let inline_syntax = inline_style_language
        .map(|s| s.trim().to_ascii_lowercase())
        .and_then(|lang| match lang.as_str() {
            "scss" => Some(grass_compiler::InputSyntax::Scss),
            "sass" => Some(grass_compiler::InputSyntax::Sass),
            _ => None,
        });

    if inline_syntax.is_none() && disable_external_sass {
        return None;
    }

    let mut extra_paths: Vec<std::path::PathBuf> =
        include_paths.iter().map(std::path::PathBuf::from).collect();
    let base_pb = std::path::PathBuf::from(base_path.as_str());
    if !extra_paths.contains(&base_pb) {
        extra_paths.push(base_pb.clone());
    }
    // Walk `base_path` and ancestors to register `node_modules` for `@use '@angular/material'` etc.
    let mut cursor: Option<&Path> = Some(base_pb.as_path());
    while let Some(dir) = cursor {
        let nm = dir.join("node_modules");
        if nm.is_dir() && !extra_paths.contains(&nm) {
            extra_paths.push(nm);
        }
        cursor = dir.parent();
    }

    let shared_sass_cache = Arc::new(SharedSassFsCache::default());
    // Cap concurrent `grass_compiler` invocations (default 4, overridable via
    // `NGRS_SASS_CONCURRENCY`) so 12-16 Rayon threads do not parse 16 full `@use` graphs into RAM
    // simultaneously on cold starts.
    let sass_max_concurrency = std::env::var("NGRS_SASS_CONCURRENCY")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(4);
    let sass_semaphore = Arc::new((Mutex::new(sass_max_concurrency), std::sync::Condvar::new()));
    let sass_disk_cache = cache_root_dir.map(disk_cache::NativeDiskCache::open_for);
    let extra_paths_key: String = extra_paths
        .iter()
        .map(|p| normalize_forward_slashes(&p.to_string_lossy()))
        .collect::<Vec<_>>()
        .join("|");
    let silence_key: String = silence_owned.join("|");

    Some(Arc::new(
        move |data: &str, ctx: &ngrs_ngtsc::resource::ResourceHostContext| {
            if ctx.resource_type != ngrs_ngtsc::resource::ComponentResourceType::Style {
                return Ok(None);
            }

            if let Some(ref res_file) = ctx.resource_file {
                if disable_external_sass || overlay_fs.has_resource_override(res_file) {
                    return Ok(None);
                }
                let ext_opt = Path::new(res_file)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase);
                let is_scss = matches!(ext_opt.as_deref(), Some("scss" | "sass"));
                if !is_scss {
                    return Ok(None);
                }

                let norm_style = normalize_forward_slashes(res_file);
                let canon_style = shared_sass_cache
                    .canonicalize_cached(Path::new(res_file))
                    .map(|p| normalize_forward_slashes(&p.to_string_lossy()))
                    .unwrap_or_else(|_| norm_style.clone());

                let cache_key = fnv1a_128_hex(&[
                    "ngrs-sass-v1",
                    &canon_style,
                    data,
                    &extra_paths_key,
                    &silence_key,
                ]);
                if let Some(ref disk_cache) = sass_disk_cache
                    && let Some(raw_entry) = disk_cache.get_string("sass", &cache_key)
                    && let Ok(cached) = serde_json::from_str::<DiskSassCacheEntry>(&raw_entry)
                    && cached
                        .partials
                        .iter()
                        .all(|(p, saved_secs, saved_nanos, saved_size)| {
                            stat_mtime_and_size(p).is_some_and(|(sec, nan, sz)| {
                                sec == *saved_secs && nan == *saved_nanos && sz == *saved_size
                            })
                        })
                {
                    let partials: Vec<String> =
                        cached.partials.into_iter().map(|(p, _, _, _)| p).collect();
                    sass_warnings.lock().unwrap().shift_remove(&canon_style);
                    if track_partials {
                        let css_arc: Arc<str> = Arc::from(cached.css.as_str());
                        let partials_arc: Arc<[String]> = Arc::from(partials);
                        {
                            let mut styles_guard = compiled_styles.lock().unwrap();
                            styles_guard.insert(norm_style.clone(), Arc::clone(&css_arc));
                            if canon_style != norm_style {
                                styles_guard.insert(canon_style.clone(), css_arc);
                            }
                        }
                        {
                            let mut partials_guard = sass_partials.lock().unwrap();
                            partials_guard.insert(norm_style.clone(), Arc::clone(&partials_arc));
                            if canon_style != norm_style {
                                partials_guard.insert(canon_style, partials_arc);
                            }
                        }
                    } else if store_compiled_styles {
                        compiled_styles
                            .lock()
                            .unwrap()
                            .insert(norm_style, Arc::from(cached.css.as_str()));
                    }
                    return Ok(Some(ngrs_ngtsc::resource::TransformResourceResult::new(
                        cached.css,
                    )));
                }

                let mut file_load_paths = Vec::with_capacity(extra_paths.len() + 1);
                if let Some(parent) = Path::new(res_file).parent() {
                    file_load_paths.push(parent.to_path_buf());
                }
                file_load_paths.extend(extra_paths.iter().cloned());
                let tracking_fs = TrackingSassFs::new_configured(
                    Some(Arc::clone(&shared_sass_cache)),
                    true,
                    Path::new(res_file).parent().map(Path::to_path_buf),
                    file_load_paths.clone(),
                    None,
                );
                let sass_logger = CollectingSassLogger::default();
                let opts = grass_compiler::Options::default()
                    .fs(&tracking_fs)
                    .style(grass_compiler::OutputStyle::Expanded)
                    .logger(&sass_logger)
                    .load_paths(file_load_paths.as_slice());

                let sass_result = {
                    let (lock, cvar) = &*sass_semaphore;
                    {
                        let mut permits = lock.lock().unwrap();
                        while *permits == 0 {
                            permits = cvar.wait(permits).unwrap();
                        }
                        *permits -= 1;
                    }
                    struct PermitGuard<'a>(&'a (Mutex<usize>, std::sync::Condvar));
                    impl Drop for PermitGuard<'_> {
                        fn drop(&mut self) {
                            let (lock, cvar) = self.0;
                            let mut permits = lock.lock().unwrap();
                            *permits += 1;
                            cvar.notify_one();
                        }
                    }
                    let _permit = PermitGuard(&sass_semaphore);
                    grass_compiler::from_path(res_file, &opts)
                };

                match sass_result {
                    Ok(css) => {
                        let partials: Vec<String> = tracking_fs
                            .loaded
                            .into_inner()
                            .unwrap()
                            .into_iter()
                            .filter(|p| p != &norm_style && p != &canon_style)
                            .collect();
                        let style_warnings = collect_all_sass_warnings_for_compilation(
                            res_file,
                            Some(data),
                            &partials,
                            sass_logger.warnings.into_inner().unwrap(),
                            &silence_owned,
                        );
                        let has_warnings = !style_warnings.is_empty();
                        {
                            let mut warn_guard = sass_warnings.lock().unwrap();
                            if !has_warnings {
                                warn_guard.shift_remove(&canon_style);
                            } else {
                                warn_guard.insert(canon_style.clone(), style_warnings);
                            }
                        }
                        if !has_warnings
                            && let Some(ref disk_cache) = sass_disk_cache
                        {
                            let partial_stats: Vec<(String, u64, u32, u64)> = partials
                                .iter()
                                .filter_map(|p| {
                                    stat_mtime_and_size(p)
                                        .map(|(sec, nan, sz)| (p.clone(), sec, nan, sz))
                                })
                                .collect();
                            if partial_stats.len() == partials.len() {
                                let disk_entry = DiskSassCacheEntry {
                                    css: css.clone(),
                                    partials: partial_stats,
                                };
                                if let Ok(json) = serde_json::to_string(&disk_entry) {
                                    disk_cache.set_bytes("sass", &cache_key, json.as_bytes());
                                }
                            }
                        }
                        if track_partials {
                            let css_arc: Arc<str> = Arc::from(css.as_str());
                            let partials_arc: Arc<[String]> = Arc::from(partials);
                            {
                                let mut styles_guard = compiled_styles.lock().unwrap();
                                styles_guard.insert(norm_style.clone(), Arc::clone(&css_arc));
                                if canon_style != norm_style {
                                    styles_guard.insert(canon_style.clone(), css_arc);
                                }
                            }
                            {
                                let mut partials_guard = sass_partials.lock().unwrap();
                                partials_guard
                                    .insert(norm_style.clone(), Arc::clone(&partials_arc));
                                if canon_style != norm_style {
                                    partials_guard.insert(canon_style, partials_arc);
                                }
                            }
                        } else if store_compiled_styles {
                            compiled_styles
                                .lock()
                                .unwrap()
                                .insert(norm_style, Arc::from(css.as_str()));
                        }
                        Ok(Some(ngrs_ngtsc::resource::TransformResourceResult::new(css)))
                    }
                    Err(_) => {
                        failed_external_sass
                            .lock()
                            .unwrap()
                            .insert(normalize_forward_slashes(res_file));
                        Ok(None)
                    }
                }
            } else {
                let Some(syntax) = inline_syntax else {
                    return Ok(None);
                };
                let mut file_load_paths = Vec::with_capacity(extra_paths.len() + 1);
                if let Some(parent) = Path::new(&ctx.containing_file).parent() {
                    file_load_paths.push(parent.to_path_buf());
                }
                file_load_paths.extend(extra_paths.iter().cloned());
                let tracking_fs = TrackingSassFs::new_configured(
                    Some(Arc::clone(&shared_sass_cache)),
                    false,
                    Path::new(&ctx.containing_file)
                        .parent()
                        .map(Path::to_path_buf),
                    file_load_paths.clone(),
                    None,
                );
                let opts = grass_compiler::Options::default()
                    .fs(&tracking_fs)
                    .input_syntax(syntax)
                    .logger(&grass_compiler::NullLogger)
                    .load_paths(file_load_paths.as_slice());
                match grass_compiler::from_string(data.to_owned(), &opts) {
                    Ok(css) => Ok(Some(ngrs_ngtsc::resource::TransformResourceResult::new(css))),
                    Err(err) => Err(err.to_string()),
                }
            }
        },
    ))
}

pub(crate) fn tsconfig_has_explicit_files(project_file: &AbsoluteFsPath, fs: &dyn FileSystem) -> bool {
    let Ok(raw) = fs.read_file(project_file) else {
        return false;
    };
    raw.contains("\"files\"")
}

pub(crate) fn resolve_project_path(
    os_fs: &OsFileSystem,
    base_path: &AbsoluteFsPath,
    raw: &str,
) -> AbsoluteFsPath {
    if os_fs.is_rooted(raw) {
        return os_fs.resolve(&[raw]);
    }
    let from_base = os_fs.resolve(&[base_path.as_str(), raw]);
    if os_fs.exists(&from_base) {
        return from_base;
    }
    let from_pwd = os_fs.resolve(&[raw]);
    if os_fs.exists(&from_pwd) {
        return from_pwd;
    }
    from_base
}

pub(crate) fn canonicalize_with_existing_ancestor(
    path: &AbsoluteFsPath,
    os_fs: &OsFileSystem,
) -> AbsoluteFsPath {
    if let Ok(real_pb) = std::fs::canonicalize(path.as_str()) {
        let clean = crate::strip_windows_verbatim_path(real_pb);
        return os_fs.resolve(&[&clean.to_string_lossy()]);
    }
    if let Ok(real) = os_fs.realpath(path) {
        let clean = crate::strip_windows_verbatim_str(real.as_str());
        return os_fs.resolve(&[clean]);
    }
    let mut current = path.clone();
    let mut tail_segments: Vec<String> = Vec::new();
    while !os_fs.is_root(&current) {
        let base = os_fs.basename(current.as_str(), None).into_string();
        let parent = os_fs.resolve(&[&os_fs.dirname_str(current.as_str())]);
        if parent == current {
            break;
        }
        tail_segments.push(base);
        current = parent;
        if let Ok(real_pb) = std::fs::canonicalize(current.as_str()) {
            let mut rebuilt = crate::strip_windows_verbatim_path(real_pb)
                .to_string_lossy()
                .into_owned();
            for seg in tail_segments.iter().rev() {
                rebuilt = os_fs.join_str(&rebuilt, &[seg.as_str()]);
            }
            return os_fs.resolve(&[rebuilt.as_str()]);
        }
        if let Ok(real_ancestor) = os_fs.realpath(&current) {
            let mut rebuilt =
                crate::strip_windows_verbatim_str(real_ancestor.as_str()).to_owned();
            for seg in tail_segments.iter().rev() {
                rebuilt = os_fs.join_str(&rebuilt, &[seg.as_str()]);
            }
            return os_fs.resolve(&[rebuilt.as_str()]);
        }
    }
    path.clone()
}

pub(crate) fn strip_query_and_hash(raw: &str) -> &str {
    let without_query = raw.split('?').next().unwrap_or(raw);
    without_query
        .split('#')
        .next()
        .unwrap_or(without_query)
        .trim()
}

pub(crate) fn normalize_forward_slashes(path: &str) -> String {
    let stripped = crate::strip_windows_verbatim_str(path);
    let forward = stripped.replace('\\', "/");
    if forward.len() > 1 {
        forward.trim_end_matches('/').to_owned()
    } else {
        forward
    }
}

pub(crate) fn push_unique_string(vec: &mut Vec<String>, item: String) {
    if !vec.contains(&item) {
        vec.push(item);
    }
}

pub(crate) fn extract_hmr_id_from_emitted_js(emitted_js: &str, class_name: &str) -> Option<String> {
    let fn_marker = format!("function {class_name}_HmrLoad(");
    let fn_pos = emitted_js.find(&fn_marker)?;
    let prefix = &emitted_js[..fn_pos];
    let id_decl_pos = prefix.rfind("const id = ")?;
    let after_decl = &prefix[id_decl_pos + "const id = ".len()..];
    let quote = after_decl.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let rest = &after_decl[quote.len_utf8()..];
    let end = rest.find(quote)?;
    Some(rest[..end].to_owned())
}

pub(crate) fn percent_decode_str(encoded: &str) -> String {
    let bytes = encoded.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex_str, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| encoded.to_owned())
}

pub(crate) fn fingerprint_source_text(content: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in content.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{}:{hash:016x}", content.len())
}

pub(crate) fn is_dts_file_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".d.ts") || lower.ends_with(".d.mts") || lower.ends_with(".d.cts")
}

pub(crate) fn is_non_dts_ts_source_path(path: &str) -> bool {
    !is_dts_file_path(path) && is_typescript_source_path(path)
}

pub(crate) fn is_component_resource_path(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("html")
            || ext.eq_ignore_ascii_case("htm")
            || ext.eq_ignore_ascii_case("svg")
            || ext.eq_ignore_ascii_case("css")
            || ext.eq_ignore_ascii_case("scss")
            || ext.eq_ignore_ascii_case("sass")
            || ext.eq_ignore_ascii_case("less")
    })
}

pub(crate) fn default_stem_js_path(ts_path: &str) -> String {
    if let Some(stem) = ts_path.strip_suffix(".tsx") {
        format!("{stem}.js")
    } else if let Some(stem) = ts_path.strip_suffix(".mts") {
        format!("{stem}.mjs")
    } else if let Some(stem) = ts_path.strip_suffix(".cts") {
        format!("{stem}.cjs")
    } else if let Some(stem) = ts_path.strip_suffix(".ts") {
        format!("{stem}.js")
    } else {
        format!("{ts_path}.js")
    }
}

pub(crate) fn compute_source_js_output_path(
    sf: P<SourceFile>,
    ts_options: &CompilerOptions,
    program: &Program,
) -> String {
    let out_paths = outputpaths::get_output_paths_for(
        sf,
        ts_options,
        program,
        ForceEmitPaths::default(),
    );
    let js_path = out_paths.js_file_path();
    if !js_path.is_empty() {
        js_path.to_owned()
    } else {
        default_stem_js_path(sf.file_name())
    }
}

pub(crate) fn build_source_map_json(
    js_code: &str,
    js_out_path: &str,
    source_path: &str,
    source_text: &str,
) -> String {
    let src_line_count = source_text.lines().count().max(1);
    let js_lines: Vec<&str> = js_code.lines().collect();
    let mut line_mappings: Vec<Vec<SourceMapSegment>> = Vec::with_capacity(js_lines.len());
    for (gen_idx, line) in js_lines.iter().enumerate() {
        if line.trim().is_empty() {
            line_mappings.push(Vec::new());
        } else {
            let src_line = gen_idx.min(src_line_count - 1);
            line_mappings.push(vec![SourceMapSegment::mapped(0, 0, src_line, 0)]);
        }
    }
    let file_name = Path::new(js_out_path)
        .file_name()
        .map(|f| f.to_string_lossy().into_owned());
    let map = RawSourceMap {
        version: 3,
        file: file_name,
        source_root: None,
        sources: vec![source_path.to_owned()],
        names: Vec::new(),
        sources_content: Some(vec![Some(source_text.to_owned())]),
        mappings: encode_vlq_mappings(&line_mappings),
    };
    map.to_json()
}

pub(crate) fn attach_inline_source_map_json(js_code: &str, map_json: &str) -> String {
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = map_json.as_bytes();
    let mut b64 = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = (u32::from(bytes[i]) << 16) | (u32::from(bytes[i + 1]) << 8) | u32::from(bytes[i + 2]);
        b64.push(B64[((n >> 18) & 63) as usize] as char);
        b64.push(B64[((n >> 12) & 63) as usize] as char);
        b64.push(B64[((n >> 6) & 63) as usize] as char);
        b64.push(B64[(n & 63) as usize] as char);
        i += 3;
    }
    let rem = bytes.len() - i;
    if rem == 1 {
        let n = u32::from(bytes[i]) << 16;
        b64.push(B64[((n >> 18) & 63) as usize] as char);
        b64.push(B64[((n >> 12) & 63) as usize] as char);
        b64.push('=');
        b64.push('=');
    } else if rem == 2 {
        let n = (u32::from(bytes[i]) << 16) | (u32::from(bytes[i + 1]) << 8);
        b64.push(B64[((n >> 18) & 63) as usize] as char);
        b64.push(B64[((n >> 12) & 63) as usize] as char);
        b64.push(B64[((n >> 6) & 63) as usize] as char);
        b64.push('=');
    }
    let mut out = String::with_capacity(js_code.len() + b64.len() + 64);
    out.push_str(js_code);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("//# sourceMappingURL=data:application/json;base64,");
    out.push_str(&b64);
    out.push('\n');
    out
}
