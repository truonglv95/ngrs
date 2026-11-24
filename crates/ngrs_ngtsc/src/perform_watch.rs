//! Watch-mode incremental compilation orchestrator (`perform_watch`).
//!
//! 1:1 port of `@angular/compiler-cli/src/perform_watch.ts`, backed by `notify::RecommendedWatcher`
//! in [`FsPerformWatchHost`] and pluggable via [`PerformWatchHost`] for deterministic unit testing.

use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use notify::event::{CreateKind, ModifyKind, RemoveKind};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rustc_hash::FxHashSet;
use tsrs_core::CompilerOptions;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{NgDiagnostic, NgDiagnosticCategory};
use crate::file_system::{AbsoluteFsPath, FileSystem};
use crate::perform_compile::{
    DEFAULT_ERROR_CODE, ParsedConfiguration, PerformCompilationOptions, PriorCompilationState,
    active_file_system, calc_project_file_and_base_path, create_cli_diagnostic,
    create_message_diagnostic, exit_code_from_result, infer_base_path, perform_compilation,
    read_configuration_with_fs,
};

/// Default debounce window (`250ms`) after detecting a file system event before kicking off an
/// incremental rebuild, matching `perform_watch.ts`.
pub const DEFAULT_WATCH_DEBOUNCE_MS: u64 = 250;

/// Kind of filesystem mutation observed by [`PerformWatchHost`].
///
/// Mirrors `FileChangeEvent` in `@angular/compiler-cli/src/perform_watch.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileChangeEvent {
    Change,
    CreateDelete,
    CreateDeleteDir,
}

/// Active directory watch subscription returned by [`PerformWatchHost::watch_directory`].
pub trait WatchSubscription: Send {
    fn close(&mut self);
}

struct NoopWatchSubscription;

impl WatchSubscription for NoopWatchSubscription {
    fn close(&mut self) {}
}

struct NotifyWatchSubscription {
    watcher: Option<RecommendedWatcher>,
    watched_root: std::path::PathBuf,
}

impl WatchSubscription for NotifyWatchSubscription {
    fn close(&mut self) {
        if let Some(mut w) = self.watcher.take() {
            let _ = w.unwatch(&self.watched_root);
        }
    }
}

/// Pluggable host interface driving [`perform_watch_compilation`].
///
/// Mirrors `PerformWatchHost` in `@angular/compiler-cli/src/perform_watch.ts`.
pub trait PerformWatchHost: Send + Sync + 'static {
    /// Reports diagnostics and watch lifecycle status messages (`"Compilation complete..."`, etc.).
    fn report_diagnostics(&self, diagnostics: &[NgDiagnostic]);

    /// Reads the current `tsconfig.json` project configuration.
    fn read_configuration(&self) -> ParsedConfiguration;

    /// Underlying [`FileSystem`] used for reading sources and writing outputs.
    fn file_system(&self) -> Arc<dyn FileSystem>;

    /// Debounce interval coalescing bursts of file modifications (`250ms` by default).
    fn debounce_duration(&self) -> Duration {
        Duration::from_millis(DEFAULT_WATCH_DEBOUNCE_MS)
    }

    /// Optional hook invoked whenever the underlying uncached host reads a `SourceFile` or checks
    /// `file_exists` on disk (used by `perform_watch_spec` to verify file caching across rebuilds).
    fn on_uncached_source_file_read(&self, _file_name: &str) {}

    /// Optional hook invoked whenever the underlying uncached host checks `file_exists` on disk.
    fn on_uncached_file_exists(&self, _file_name: &str) {}

    /// Starts watching `root_dir` recursively and invokes `listener(event, path)` for relevant
    /// file changes.
    fn watch_directory(
        &self,
        root_dir: &AbsoluteFsPath,
        out_dir: Option<&AbsoluteFsPath>,
        listener: Box<dyn Fn(FileChangeEvent, String) + Send + Sync>,
    ) -> Result<Box<dyn WatchSubscription>, String>;
}

/// Production [`PerformWatchHost`] backed by `notify::RecommendedWatcher` and [`FileSystem`].
///
/// Mirrors `createPerformWatchHost` in `@angular/compiler-cli/src/perform_watch.ts`.
pub struct FsPerformWatchHost {
    config_file_name: String,
    existing_ts_options: Option<CompilerOptions>,
    existing_ng_options: Option<NgCompilerOptions>,
    fs: Arc<dyn FileSystem>,
    report_fn: Arc<dyn Fn(&[NgDiagnostic]) + Send + Sync>,
    debounce: Duration,
}

impl FsPerformWatchHost {
    /// Creates a new [`FsPerformWatchHost`] watching the project at `config_file_name`.
    pub fn new(
        config_file_name: impl Into<String>,
        report_fn: impl Fn(&[NgDiagnostic]) + Send + Sync + 'static,
        existing_ts_options: Option<CompilerOptions>,
        existing_ng_options: Option<NgCompilerOptions>,
    ) -> Self {
        Self {
            config_file_name: config_file_name.into(),
            existing_ts_options,
            existing_ng_options,
            fs: active_file_system(),
            report_fn: Arc::new(report_fn),
            debounce: Duration::from_millis(DEFAULT_WATCH_DEBOUNCE_MS),
        }
    }

    /// Overrides the [`FileSystem`] used by this watch host.
    #[must_use]
    pub fn with_fs(mut self, fs: Arc<dyn FileSystem>) -> Self {
        self.fs = fs;
        self
    }

    /// Overrides the debounce duration (default `250ms`).
    #[must_use]
    pub fn with_debounce(mut self, debounce: Duration) -> Self {
        self.debounce = debounce;
        self
    }
}

impl PerformWatchHost for FsPerformWatchHost {
    fn report_diagnostics(&self, diagnostics: &[NgDiagnostic]) {
        (self.report_fn)(diagnostics);
    }

    fn read_configuration(&self) -> ParsedConfiguration {
        read_configuration_with_fs(
            &self.config_file_name,
            self.existing_ts_options.as_ref(),
            self.existing_ng_options.as_ref(),
            &self.fs,
        )
    }

    fn file_system(&self) -> Arc<dyn FileSystem> {
        Arc::clone(&self.fs)
    }

    fn debounce_duration(&self) -> Duration {
        self.debounce
    }

    fn watch_directory(
        &self,
        root_dir: &AbsoluteFsPath,
        out_dir: Option<&AbsoluteFsPath>,
        listener: Box<dyn Fn(FileChangeEvent, String) + Send + Sync>,
    ) -> Result<Box<dyn WatchSubscription>, String> {
        let root_norm = normalize_watch_path(root_dir.as_str());
        let watched_root = Path::new(root_dir.as_str()).to_path_buf();
        let canonical_root_norm = std::fs::canonicalize(&watched_root)
            .ok()
            .map(|p| normalize_watch_path(&p.to_string_lossy()))
            .filter(|canon| canon != &root_norm);
        let out_dir_prefix = out_dir.map(|p| normalize_watch_path(p.as_str()));
        let listener = Arc::new(listener);

        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else {
                return;
            };
            let Some(watch_event) = classify_notify_event(event.kind) else {
                return;
            };
            for path_buf in &event.paths {
                let raw_path = path_buf.to_string_lossy();
                let mut normalized = normalize_watch_path(&raw_path);
                if let Some(canon_root) = &canonical_root_norm {
                    if normalized == *canon_root {
                        normalized.clone_from(&root_norm);
                    } else if let Some(rest) = normalized
                        .strip_prefix(canon_root.as_str())
                        .filter(|r| r.starts_with('/'))
                    {
                        normalized = format!("{root_norm}{rest}");
                    }
                }
                if should_ignore_watch_path(&normalized, out_dir_prefix.as_deref()) {
                    continue;
                }
                listener(watch_event, normalized);
            }
        })
        .map_err(|e| format!("Failed to initialize file watcher: {e}"))?;

        watcher
            .watch(&watched_root, RecursiveMode::Recursive)
            .map_err(|e| format!("Failed to watch directory '{root_dir}': {e}"))?;

        Ok(Box::new(NotifyWatchSubscription {
            watcher: Some(watcher),
            watched_root,
        }))
    }
}

/// Returns `true` if `path` should be ignored by the file watcher:
/// - hidden `.` files or directories (e.g. `.git`, `.angular`, `.DS_Store`, `.swp`)
/// - `node_modules`
/// - emitted `.js`, `.mjs`, `.cjs`, `.d.ts`, `.d.mts`, `.d.cts`, `.map`, `.metadata.json`, `.tsbuildinfo`
/// - files inside `out_dir` (when `out_dir` is distinct from `root_dir`)
pub fn should_ignore_watch_path(path: &str, out_dir_prefix: Option<&str>) -> bool {
    let normalized = normalize_watch_path(path);

    if let Some(out_dir) = out_dir_prefix
        && !out_dir.is_empty()
        && (normalized == out_dir
            || normalized
                .strip_prefix(out_dir)
                .is_some_and(|rest| rest.starts_with('/')))
    {
        return true;
    }

    for segment in normalized.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            continue;
        }
        if segment.starts_with('.') || segment == "node_modules" {
            return true;
        }
    }

    let lower = normalized.to_ascii_lowercase();
    lower.ends_with(".d.ts")
        || lower.ends_with(".d.mts")
        || lower.ends_with(".d.cts")
        || lower.ends_with(".metadata.json")
        || lower.ends_with(".tsbuildinfo")
        || has_extension_ci(&normalized, &["js", "mjs", "cjs", "map"])
}

fn classify_notify_event(kind: EventKind) -> Option<FileChangeEvent> {
    match kind {
        EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder) => {
            Some(FileChangeEvent::CreateDeleteDir)
        }
        EventKind::Create(_)
        | EventKind::Remove(_)
        | EventKind::Modify(ModifyKind::Name(_)) => Some(FileChangeEvent::CreateDelete),
        EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Any | ModifyKind::Other)
        | EventKind::Any => Some(FileChangeEvent::Change),
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_)) | EventKind::Other => {
            None
        }
    }
}

fn normalize_watch_path(path: &str) -> String {
    let forward = path.replace('\\', "/");
    if forward.len() > 1 {
        forward.trim_end_matches('/').to_owned()
    } else {
        forward
    }
}

fn has_extension_ci(path: &str, candidates: &[&str]) -> bool {
    Path::new(path).extension().is_some_and(|ext| {
        candidates
            .iter()
            .any(|candidate| ext.eq_ignore_ascii_case(candidate))
    })
}

fn is_resource_path(path: &str) -> bool {
    has_extension_ci(path, &["html", "svg", "css", "scss", "sass", "less"])
}

fn is_ts_source_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    !lower.ends_with(".d.ts")
        && !lower.ends_with(".d.mts")
        && !lower.ends_with(".d.cts")
        && has_extension_ci(path, &["ts", "tsx", "mts", "cts"])
}

fn total_compilation_time_diagnostic(elapsed: Duration) -> NgDiagnostic {
    let millis = elapsed.as_millis();
    let duration = if millis > 1000 {
        format!("{:.2}s", elapsed.as_secs_f64())
    } else {
        format!("{millis}ms")
    };
    create_cli_diagnostic(
        NgDiagnosticCategory::Message,
        DEFAULT_ERROR_CODE,
        format!("Total time: {duration}"),
    )
}

enum WatchLoopMessage {
    FileEvent(FileChangeEvent, String),
    Shutdown,
}

/// Handle returned by [`perform_watch_compilation`] controlling the active watch session.
pub struct WatchHandle {
    first_compile_result: Vec<NgDiagnostic>,
    tx: Option<Sender<WatchLoopMessage>>,
    subscription: Mutex<Option<Box<dyn WatchSubscription>>>,
    worker_thread: Option<JoinHandle<()>>,
    compilation_count: Arc<Mutex<usize>>,
}

impl WatchHandle {
    /// Diagnostics produced during the initial synchronous compilation.
    #[inline]
    pub fn first_compile_result(&self) -> &[NgDiagnostic] {
        &self.first_compile_result
    }

    /// Total number of compilations completed so far (starts at `1` after initial compile).
    pub fn compilation_count(&self) -> usize {
        *self.compilation_count.lock().unwrap()
    }

    /// Stops watching for file changes and joins the background incremental compiler thread.
    pub fn stop(&mut self) {
        if let Some(mut sub) = self.subscription.lock().unwrap().take() {
            sub.close();
        }
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(WatchLoopMessage::Shutdown);
        }
        if let Some(handle) = self.worker_thread.take() {
            let _ = handle.join();
        }
    }

    /// Consumes and closes this watch session.
    pub fn close(mut self) {
        self.stop();
    }

    /// Blocks the current thread until the watch loop exits (used by CLI `ngrs --watch`).
    pub fn wait(mut self) {
        if let Some(handle) = self.worker_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for WatchHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Default)]
struct WatchFileCache {
    source_files: rustc_hash::FxHashMap<String, tsrs_core::P<tsrs_ast::SourceFile>>,
    exists: rustc_hash::FxHashMap<String, bool>,
}

struct WatchCachingVfs {
    inner: Arc<dyn tsrs_vfs::FS>,
    cache: Arc<Mutex<WatchFileCache>>,
    watch_host: Arc<dyn PerformWatchHost>,
}

impl tsrs_vfs::FS for WatchCachingVfs {
    fn use_case_sensitive_file_names(&self) -> bool {
        self.inner.use_case_sensitive_file_names()
    }

    fn file_exists(&self, path: &str) -> bool {
        let norm = normalize_watch_path(path);
        if let Some(&cached) = self.cache.lock().unwrap().exists.get(&norm) {
            return cached;
        }
        self.watch_host.on_uncached_file_exists(&norm);
        let exists = self.inner.file_exists(path);
        self.cache.lock().unwrap().exists.insert(norm, exists);
        exists
    }

    fn read_file(&self, path: &str) -> Option<String> {
        self.inner.read_file(path)
    }

    fn write_file(&self, path: &str, data: &str) -> Result<(), String> {
        self.inner.write_file(path, data)
    }

    fn append_file(&self, path: &str, data: &str) -> Result<(), String> {
        self.inner.append_file(path, data)
    }

    fn remove(&self, path: &str) -> Result<(), String> {
        self.inner.remove(path)
    }

    fn chtimes(
        &self,
        path: &str,
        a_time: std::time::SystemTime,
        m_time: std::time::SystemTime,
    ) -> Result<(), String> {
        self.inner.chtimes(path, a_time, m_time)
    }

    fn directory_exists(&self, path: &str) -> bool {
        self.inner.directory_exists(path)
    }

    fn get_accessible_entries(&self, path: &str) -> tsrs_vfs::Entries {
        self.inner.get_accessible_entries(path)
    }

    fn stat(&self, path: &str) -> Option<tsrs_vfs::FileInfo> {
        self.inner.stat(path)
    }

    fn realpath(&self, path: &str) -> String {
        self.inner.realpath(path)
    }
}

struct WatchCachingTsrsHost {
    inner: Arc<dyn tsrs_compiler::CompilerHost>,
    vfs: WatchCachingVfs,
    cache: Arc<Mutex<WatchFileCache>>,
    watch_host: Arc<dyn PerformWatchHost>,
}

impl tsrs_compiler::CompilerHost for WatchCachingTsrsHost {
    fn fs(&self) -> &dyn tsrs_vfs::FS {
        &self.vfs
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

    fn get_source_file(
        &self,
        opts: tsrs_ast::SourceFileParseOptions,
    ) -> Option<tsrs_core::P<tsrs_ast::SourceFile>> {
        let norm = normalize_watch_path(&opts.file_name);
        if let Some(&sf) = self.cache.lock().unwrap().source_files.get(&norm)
            && sf.canonical_source_file().is_none()
        {
            return Some(sf);
        }
        self.watch_host.on_uncached_source_file_read(&norm);
        let sf = self.inner.get_source_file(opts)?;
        if sf.canonical_source_file().is_none() {
            self.cache.lock().unwrap().source_files.insert(norm, sf);
        }
        Some(sf)
    }

    fn get_content_mapped_source_files(
        &self,
        parse_options: tsrs_ast::SourceFileParseOptions,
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
        path: tsrs_core::tspath::Path,
    ) -> Option<tsrs_core::P<tsrs_tsoptions::ParsedCommandLine>> {
        self.inner.get_resolved_project_reference(file_name, path)
    }
}

struct WatchSessionState {
    host: Arc<dyn PerformWatchHost>,
    fs: Arc<dyn FileSystem>,
    cached_config: Option<ParsedConfiguration>,
    prior_state: Option<PriorCompilationState>,
    file_versions: IndexMap<AbsoluteFsPath, String>,
    file_cache: Arc<Mutex<WatchFileCache>>,
    ignore_files_for_watch: FxHashSet<String>,
    compilation_count: Arc<Mutex<usize>>,
}

impl WatchSessionState {
    fn new(host: Arc<dyn PerformWatchHost>) -> Self {
        let fs = host.file_system();
        Self {
            host,
            fs,
            cached_config: None,
            prior_state: None,
            file_versions: IndexMap::new(),
            file_cache: Arc::new(Mutex::new(WatchFileCache::default())),
            ignore_files_for_watch: FxHashSet::default(),
            compilation_count: Arc::new(Mutex::new(0)),
        }
    }

    fn refresh_file_versions(&mut self, root_names: &[String]) {
        for name in root_names {
            let abs = self.fs.resolve(&[name.as_str()]);
            if !self.file_versions.contains_key(&abs)
                && let Ok(content) = self.fs.read_file(&abs)
            {
                self.file_versions
                    .insert(abs, compute_version_fingerprint(&content));
            }
        }
    }

    fn update_version_for_path(&mut self, path: &str) {
        let abs = self.fs.resolve(&[path]);
        match self.fs.read_file(&abs) {
            Ok(content) => {
                self.file_versions
                    .insert(abs, compute_version_fingerprint(&content));
            }
            Err(_) => {
                self.file_versions.shift_remove(&abs);
            }
        }
    }

    fn do_compilation(
        &mut self,
        modified_resources: Option<FxHashSet<String>>,
        only_resources_changed: bool,
    ) -> Vec<NgDiagnostic> {
        if self.cached_config.is_none() {
            self.cached_config = Some(self.host.read_configuration());
        }
        let config = self.cached_config.as_ref().unwrap().clone();
        if !config.errors.is_empty() {
            self.host.report_diagnostics(&config.errors);
            *self.compilation_count.lock().unwrap() += 1;
            return config.errors;
        }

        let start_time = Instant::now();
        self.ignore_files_for_watch.clear();
        self.refresh_file_versions(&config.root_names);

        let base_ng_host = crate::core::NgCompilerHost::wrap_with_resources(
            Arc::clone(&self.fs),
            config.root_names.iter().cloned(),
            &config.ng_options,
            modified_resources.clone(),
            None,
        );
        let caching_tsrs_host = Arc::new(WatchCachingTsrsHost {
            inner: base_ng_host.delegate().tsrs_host(),
            vfs: WatchCachingVfs {
                inner: crate::file_system::into_tsrs_vfs(Arc::clone(&self.fs)),
                cache: Arc::clone(&self.file_cache),
                watch_host: Arc::clone(&self.host),
            },
            cache: Arc::clone(&self.file_cache),
            watch_host: Arc::clone(&self.host),
        });
        let ng_host = base_ng_host.with_custom_tsrs_host(caching_tsrs_host);

        let mut compile_opts = PerformCompilationOptions::from_config(&config)
            .with_fs(Arc::clone(&self.fs))
            .with_host(ng_host)
            .with_versions(self.file_versions.clone());

        if let Some(mod_res) = modified_resources {
            compile_opts = compile_opts.with_modified_resource_files(mod_res);
        }

        if let Some(mut prior) = self.prior_state.take() {
            prior.reuse_program = only_resources_changed;
            prior.versions = Some(self.file_versions.clone());
            compile_opts = compile_opts.with_prior_state(prior);
        }

        let result = perform_compilation(compile_opts);

        // Track every output file written by this compilation so self-triggered watcher events are ignored!
        if let Some(emit_res) = &result.emit_result {
            for emitted_path in emit_res.emitted_files.keys() {
                let abs = self.fs.resolve(&[emitted_path.as_str()]);
                self.ignore_files_for_watch
                    .insert(normalize_watch_path(abs.as_str()));
            }
        }

        if !result.diagnostics.is_empty() {
            self.host.report_diagnostics(&result.diagnostics);
        }

        if config.ts_options.diagnostics.is_true() {
            self.host
                .report_diagnostics(&[total_compilation_time_diagnostic(start_time.elapsed())]);
        }

        let exit_code = exit_code_from_result(&result.diagnostics);
        if let Some(compiler) = result.compiler {
            // Persist incremental state even across recoverable semantic errors, matching `DeltaIncrementalState`!
            self.prior_state = Some(PriorCompilationState {
                program: compiler.program(),
                state: compiler.incremental_state(),
                versions: Some(self.file_versions.clone()),
                reuse_program: false,
            });
        }

        if exit_code == 0 {
            self.host.report_diagnostics(&[create_message_diagnostic(
                "Compilation complete. Watching for file changes.",
            )]);
        } else {
            self.host.report_diagnostics(&[create_message_diagnostic(
                "Compilation failed. Watching for file changes.",
            )]);
        }

        *self.compilation_count.lock().unwrap() += 1;
        result.diagnostics
    }

    fn handle_batch(&mut self, events: Vec<(FileChangeEvent, String)>) {
        let mut should_recompile = false;
        let mut modified_resources = FxHashSet::default();
        let mut any_ts_or_config_change = false;

        let config_project_norm = self
            .cached_config
            .as_ref()
            .map(|c| normalize_watch_path(c.project.as_str()));

        for (event, raw_path) in events {
            let abs = self.fs.resolve(&[raw_path.as_str()]);
            let norm = normalize_watch_path(abs.as_str());

            if self.ignore_files_for_watch.contains(&norm) {
                continue;
            }

            should_recompile = true;

            if config_project_norm.as_deref() == Some(norm.as_str())
                || norm.ends_with("/tsconfig.json")
                || (has_extension_ci(&norm, &["json"]) && norm.contains("tsconfig"))
            {
                // Full reload when `tsconfig.json` changes!
                self.cached_config = None;
                self.prior_state = None;
                self.file_versions.clear();
                {
                    let mut cache = self.file_cache.lock().unwrap();
                    cache.source_files.clear();
                    cache.exists.clear();
                }
                any_ts_or_config_change = true;
                continue;
            }

            match event {
                FileChangeEvent::CreateDeleteDir => {
                    self.cached_config = None;
                    self.file_versions.clear();
                    {
                        let mut cache = self.file_cache.lock().unwrap();
                        cache.source_files.clear();
                        cache.exists.clear();
                    }
                    any_ts_or_config_change = true;
                }
                FileChangeEvent::CreateDelete => {
                    self.cached_config = None;
                    self.update_version_for_path(&norm);
                    {
                        let mut cache = self.file_cache.lock().unwrap();
                        cache.source_files.remove(&norm);
                        cache.exists.remove(&norm);
                    }
                    any_ts_or_config_change = true;
                }
                FileChangeEvent::Change => {
                    {
                        let mut cache = self.file_cache.lock().unwrap();
                        cache.source_files.remove(&norm);
                        cache.exists.remove(&norm);
                    }
                    if is_ts_source_path(&norm) {
                        self.update_version_for_path(&norm);
                        any_ts_or_config_change = true;
                    }
                }
            }

            if is_resource_path(&norm) || is_ts_source_path(&norm) {
                modified_resources.insert(norm);
            } else {
                any_ts_or_config_change = true;
            }
        }

        if !should_recompile {
            return;
        }

        self.host.report_diagnostics(&[create_message_diagnostic(
            "File change detected. Starting incremental compilation.",
        )]);

        let only_resources = !any_ts_or_config_change && !modified_resources.is_empty();
        let mod_opt = (!modified_resources.is_empty()).then_some(modified_resources);
        let _ = self.do_compilation(mod_opt, only_resources);
    }
}

fn compute_version_fingerprint(content: &str) -> String {
    // Fast FNV-1a 64-bit fingerprint + byte length for reliable change detection
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in content.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{}:{hash:016x}", content.len())
}

/// Runs the initial compilation synchronously, installs the recursive file watcher on the project
/// directory, and processes subsequent file modifications with a 250ms debounce and incremental
/// `NgCompiler` state reuse!
///
/// Mirrors `performWatchCompilation` in `@angular/compiler-cli/src/perform_watch.ts`.
pub fn perform_watch_compilation(host: &Arc<dyn PerformWatchHost>) -> WatchHandle {
    let compilation_count = Arc::new(Mutex::new(0usize));
    let count_for_thread = Arc::clone(&compilation_count);

    let (tx, rx): (Sender<WatchLoopMessage>, Receiver<WatchLoopMessage>) = mpsc::channel();
    let (init_tx, init_rx) = mpsc::sync_channel::<(
        Vec<NgDiagnostic>,
        AbsoluteFsPath,
        Option<AbsoluteFsPath>,
    )>(1);

    let host_for_thread = Arc::clone(host);
    let debounce = host.debounce_duration();

    // Run `WatchSessionState` (including initial compilation and `NgIncrementalState` holding `Rc`
    // AST/TCB structures) entirely on the dedicated watch worker thread, waiting synchronously on
    // `init_rx` before installing the directory watcher and returning `WatchHandle`!
    let worker_thread = thread::Builder::new()
        .name("ngrs-watch-loop".to_owned())
        .spawn(move || {
            let mut session = WatchSessionState::new(host_for_thread);
            session.compilation_count = count_for_thread;
            crate::file_system::set_file_system(Arc::clone(&session.fs));

            let first_diags = session.do_compilation(None, false);
            let (watch_root, out_dir_abs) = if let Some(cfg) = &session.cached_config {
                let base = infer_base_path(&cfg.ts_options, &*session.fs);
                let root_abs = session.fs.resolve(&[&base]);
                let out_abs = (!cfg.ts_options.out_dir.is_empty())
                    .then(|| session.fs.resolve(&[&cfg.ts_options.out_dir]))
                    .filter(|out| out != &root_abs);
                (root_abs, out_abs)
            } else {
                let p = calc_project_file_and_base_path(".", &*session.fs);
                (p.base_path, None)
            };

            let _ = init_tx.send((first_diags, watch_root, out_dir_abs));
            run_watch_event_loop(&mut session, &rx, debounce);
        })
        .expect("failed to spawn ngrs-watch-loop thread");

    let (first_compile_result, watch_root, out_dir_abs) = init_rx
        .recv()
        .expect("ngrs-watch-loop exited before initial compilation");

    let event_tx = tx.clone();
    let subscription: Box<dyn WatchSubscription> = match host.watch_directory(
        &watch_root,
        out_dir_abs.as_ref(),
        Box::new(move |event, path| {
            let _ = event_tx.send(WatchLoopMessage::FileEvent(event, path));
        }),
    ) {
        Ok(sub) => sub,
        Err(err) => {
            host.report_diagnostics(&[create_cli_diagnostic(
                NgDiagnosticCategory::Error,
                DEFAULT_ERROR_CODE,
                err,
            )]);
            Box::new(NoopWatchSubscription)
        }
    };

    WatchHandle {
        first_compile_result,
        tx: Some(tx),
        subscription: Mutex::new(Some(subscription)),
        worker_thread: Some(worker_thread),
        compilation_count,
    }
}

fn run_watch_event_loop(
    session: &mut WatchSessionState,
    rx: &Receiver<WatchLoopMessage>,
    debounce: Duration,
) {
    while let Ok(first_msg) = rx.recv() {
        let mut batch = Vec::new();
        match first_msg {
            WatchLoopMessage::Shutdown => return,
            WatchLoopMessage::FileEvent(ev, path) => batch.push((ev, path)),
        }

        // Coalesce bursts of file events until `debounce` elapses with no new events (matching
        // `clearTimeout` + `setTimeout(recompile, 250)` in `perform_watch.ts`!).
        loop {
            match rx.recv_timeout(debounce) {
                Ok(WatchLoopMessage::FileEvent(ev, path)) => {
                    batch.push((ev, path));
                }
                Ok(WatchLoopMessage::Shutdown) | Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => break,
            }
        }

        session.handle_batch(batch);
    }
}

/// Convenience constructor creating an [`FsPerformWatchHost`] and starting
/// [`perform_watch_compilation`].
pub fn watch_project(
    project: &str,
    existing_ts_options: Option<CompilerOptions>,
    existing_ng_options: Option<NgCompilerOptions>,
    report_fn: impl Fn(&[NgDiagnostic]) + Send + Sync + 'static,
) -> WatchHandle {
    let host: Arc<dyn PerformWatchHost> = Arc::new(FsPerformWatchHost::new(
        project,
        report_fn,
        existing_ts_options,
        existing_ng_options,
    ));
    perform_watch_compilation(&host)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::core::DEFAULT_ANGULAR_CORE_DTS;
    use crate::file_system::testing::MockFileSystemPosix;
    use crate::file_system::with_file_system;

    struct ChannelMockWatchHost {
        project: String,
        fs: Arc<dyn FileSystem>,
        diagnostics: Mutex<Vec<NgDiagnostic>>,
        listeners: Mutex<Vec<Box<dyn Fn(FileChangeEvent, String) + Send + Sync>>>,
    }

    impl ChannelMockWatchHost {
        fn new(project: &str, fs: Arc<dyn FileSystem>) -> Arc<Self> {
            Arc::new(Self {
                project: project.to_owned(),
                fs,
                diagnostics: Mutex::new(Vec::new()),
                listeners: Mutex::new(Vec::new()),
            })
        }

        fn trigger(&self, event: FileChangeEvent, path: &str) {
            let guard = self.listeners.lock().unwrap();
            for listener in guard.iter() {
                listener(event, path.to_owned());
            }
        }

        fn take_diagnostics(&self) -> Vec<NgDiagnostic> {
            std::mem::take(&mut *self.diagnostics.lock().unwrap())
        }
    }

    impl PerformWatchHost for ChannelMockWatchHost {
        fn report_diagnostics(&self, diagnostics: &[NgDiagnostic]) {
            self.diagnostics
                .lock()
                .unwrap()
                .extend_from_slice(diagnostics);
        }

        fn read_configuration(&self) -> ParsedConfiguration {
            read_configuration_with_fs(&self.project, None, None, &self.fs)
        }

        fn file_system(&self) -> Arc<dyn FileSystem> {
            Arc::clone(&self.fs)
        }

        fn debounce_duration(&self) -> Duration {
            Duration::from_millis(20)
        }

        fn watch_directory(
            &self,
            _root_dir: &AbsoluteFsPath,
            _out_dir: Option<&AbsoluteFsPath>,
            listener: Box<dyn Fn(FileChangeEvent, String) + Send + Sync>,
        ) -> Result<Box<dyn WatchSubscription>, String> {
            self.listeners.lock().unwrap().push(listener);
            Ok(Box::new(NoopWatchSubscription))
        }
    }

    fn wait_for_compilations(handle: &WatchHandle, expected: usize) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while handle.compilation_count() < expected {
            assert!(
                Instant::now() < deadline,
                "Timed out waiting for compilation #{expected} (at {})",
                handle.compilation_count()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn should_ignore_dotfiles_node_modules_js_dts_and_maps() {
        assert!(should_ignore_watch_path("/app/.git/config", None));
        assert!(should_ignore_watch_path("/app/src/.hidden.ts", None));
        assert!(should_ignore_watch_path(
            "/app/node_modules/@angular/core/index.d.ts",
            None
        ));
        assert!(should_ignore_watch_path("/app/dist/main.js", None));
        assert!(should_ignore_watch_path("/app/dist/main.d.ts", None));
        assert!(should_ignore_watch_path("/app/dist/main.js.map", None));
        assert!(should_ignore_watch_path(
            "/app/out/template.html",
            Some("/app/out")
        ));

        assert!(!should_ignore_watch_path("/app/src/app.component.ts", None));
        assert!(!should_ignore_watch_path(
            "/app/src/app.component.html",
            None
        ));
        assert!(!should_ignore_watch_path(
            "/app/src/app.component.css",
            None
        ));
        assert!(!should_ignore_watch_path("/app/tsconfig.json", None));
    }

    #[test]
    fn watch_compiles_initial_debounces_html_and_ts_changes_and_reloads_on_create_or_tsconfig() {
        let mock = MockFileSystemPosix::with_files(
            true,
            [
                (
                    "/project/node_modules/@angular/core/index.d.ts",
                    DEFAULT_ANGULAR_CORE_DTS,
                ),
                (
                    "/project/tsconfig.json",
                    r#"{
                        "compilerOptions": {
                            "target": "es2022",
                            "module": "esnext",
                            "moduleResolution": "bundler",
                            "experimentalDecorators": true,
                            "noLib": true,
                            "rootDir": "./src",
                            "outDir": "./dist"
                        },
                        "include": ["src/**/*.ts"]
                    }"#,
                ),
                ("/project/src/banner.html", "<p>Initial Banner</p>"),
                (
                    "/project/src/banner.component.ts",
                    r"
                    import { Component } from '@angular/core';

                    @Component({
                        selector: 'app-banner',
                        templateUrl: './banner.html',
                    })
                    export class BannerComponent {}
                    ",
                ),
            ],
        )
        .unwrap();
        let fs: Arc<dyn FileSystem> = Arc::new(mock);
        fs.chdir(&AbsoluteFsPath::new_unchecked("/project"));

        with_file_system(Arc::clone(&fs), || {
            let host = ChannelMockWatchHost::new("/project/tsconfig.json", Arc::clone(&fs));
            let host_dyn: Arc<dyn PerformWatchHost> = Arc::clone(&host) as Arc<dyn PerformWatchHost>;
            let handle = perform_watch_compilation(&host_dyn);

            // 1. Initial compilation succeeds and writes `/project/dist/banner.component.js`!
            let init_errors: Vec<_> = handle
                .first_compile_result()
                .iter()
                .filter(|d| d.category == NgDiagnosticCategory::Error)
                .collect();
            assert!(init_errors.is_empty(), "init errors: {init_errors:#?}");
            assert_eq!(handle.compilation_count(), 1);

            let out_js_path = fs.resolve(&["/project/dist/banner.component.js"]);
            let initial_js = fs.read_file(&out_js_path).expect("emitted banner js");
            assert!(initial_js.contains("Initial Banner"));

            // Self-emitted output file change MUST be ignored!
            host.trigger(FileChangeEvent::Change, out_js_path.as_str());
            std::thread::sleep(Duration::from_millis(45));
            assert_eq!(handle.compilation_count(), 1);

            // 2. Modify external `.html` resource twice within debounce window -> single incremental ResourceChange rebuild!
            let html_path = fs.resolve(&["/project/src/banner.html"]);
            fs.write_file(&html_path, b"<p>Intermediate</p>", false)
                .unwrap();
            host.trigger(FileChangeEvent::Change, html_path.as_str());
            fs.write_file(&html_path, b"<p>Updated From Watch</p>", false)
                .unwrap();
            host.trigger(FileChangeEvent::Change, html_path.as_str());

            wait_for_compilations(&handle, 2);
            let updated_js = fs.read_file(&out_js_path).unwrap();
            assert!(
                updated_js.contains("Updated From Watch"),
                "updated_js:\n{updated_js}"
            );

            // 3. Create a brand new `.ts` file -> reloads `tsconfig.json` `include` globs and emits it!
            let _ = host.take_diagnostics();
            let extra_ts = fs.resolve(&["/project/src/extra.component.ts"]);
            fs.write_file(
                &extra_ts,
                br"
                import { Component } from '@angular/core';
                @Component({ selector: 'app-extra', template: '<span>Extra!</span>' })
                export class ExtraComponent {}
                ",
                false,
            )
            .unwrap();
            host.trigger(FileChangeEvent::CreateDelete, extra_ts.as_str());

            wait_for_compilations(&handle, 3);
            let extra_js_path = fs.resolve(&["/project/dist/extra.component.js"]);
            assert!(fs.exists(&extra_js_path));
            assert!(fs.read_file(&extra_js_path).unwrap().contains("Extra!"));

            // 4. Modify `tsconfig.json` to enable `declaration: true` -> reloads config and emits `.d.ts`!
            let tsconfig_path = fs.resolve(&["/project/tsconfig.json"]);
            fs.write_file(
                &tsconfig_path,
                br#"{
                    "compilerOptions": {
                        "target": "es2022",
                        "module": "esnext",
                        "moduleResolution": "bundler",
                        "experimentalDecorators": true,
                        "declaration": true,
                        "noLib": true,
                        "rootDir": "./src",
                        "outDir": "./dist"
                    },
                    "include": ["src/**/*.ts"]
                }"#,
                false,
            )
            .unwrap();
            host.trigger(FileChangeEvent::Change, tsconfig_path.as_str());

            wait_for_compilations(&handle, 4);
            assert!(fs.exists(&fs.resolve(&["/project/dist/banner.component.d.ts"])));
            assert!(fs.exists(&fs.resolve(&["/project/dist/extra.component.d.ts"])));

            handle.close();
        });
    }
}
