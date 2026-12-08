//! Live `NgCompiler` + `TemplateTypeChecker` project session & universal Angular package index
//! (1:1 port of `@angular/language-service/src/compiler_factory.ts`).
//!
//! Retains a live [`NgCompiler`] instance per `tsconfig.json` project:
//! - Editing `.html`/`.css`/`.scss` runs `NgCompiler::update_with_changed_resources` in O(1) time
//!   without rebuilding the TypeScript `Program`.
//! - Editing `.ts` builds an incremental successor `NgCompiler` via `incremental_from_state_ticket`
//!   and seeds `seed_incremental_diagnostic_caches`.
//! - Also maintains a universal workspace + `node_modules` (`package.json` entrypoints) +
//!   `tsconfig.paths` Angular export index so out-of-scope packages that have NOT yet been imported
//!   into `Program` are immediately available for auto-import completions, CodeFixes, and
//!   `workspace/symbol`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use indexmap::IndexSet;
use rayon::prelude::*;
use rustc_hash::FxHashSet;
use tsrs_ast::{
    ExternalModuleIndicatorOptions, Kind, Node as TsNode, SourceFileParseOptions,
    is_class_declaration,
};
use tsrs_core::{ScriptKind, tspath};
use tsrs_parser::parse_source_file;

use crate::core::{
    NgCompiler, NgCompilerHost, NgCompilerOptions, incremental_from_state_ticket,
};
use crate::diagnostics::{NgDiagnostic, NgDiagnosticCategory};
use crate::file_system::{AbsoluteFsPath, FileSystem, set_global_file_system};
use crate::metadata::MetadataReader;
use crate::perform_compile::read_configuration_with_fs;
use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use crate::typecheck::api::OptimizeFor;

use super::overlay_fs::{OverlayFileSystem, normalize_key, offset_to_lsp_position};
use super::utils::{extract_symbol_docs_and_deprecated, is_typescript_file};

#[derive(Debug, Clone)]
pub struct MemberInfo {
    pub name: String,
    pub kind: u32,
    pub detail: String,
    pub type_annotation: Option<String>,
    pub params: Vec<String>,
    pub return_type: Option<String>,
    pub is_input: bool,
    pub is_output: bool,
    pub is_model: bool,
    pub is_signal: bool,
    pub is_required: bool,
    pub binding_name: Option<String>,
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone)]
pub struct DirectiveSymbol {
    pub selector: String,
    pub class_name: String,
    pub file_path: String,
    /// NPM package or `tsconfig.paths` alias specifier (e.g. `@angular/router`, `@myorg/ui`).
    pub package_specifier: Option<String>,
    pub ng_module_name: Option<String>,
    pub line: u32,
    pub character: u32,
    pub is_pipe: bool,
    pub is_component: bool,
    pub is_standalone: bool,
    pub is_ng_module: bool,
    pub inputs: Vec<MemberInfo>,
    pub outputs: Vec<MemberInfo>,
    pub models: Vec<MemberInfo>,
}

const DEFAULT_MAX_ACTIVE_LSP_PROJECTS: usize = 4;

fn configured_max_active_lsp_projects() -> usize {
    std::env::var("NGRS_LSP_MAX_PROJECTS")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_MAX_ACTIVE_LSP_PROJECTS)
}

/// Configuration tunable via LSP `initializationOptions` or `workspace/didChangeConfiguration`.
#[derive(Debug, Clone)]
pub struct LspPluginConfig {
    pub force_strict_templates: bool,
    pub suppress_diagnostic_codes: Vec<i32>,
    pub enable_inlay_hints: bool,
    pub enable_code_lens: bool,
    /// Maximum number of inactive sub-project `NgCompiler` instances retained in RAM simultaneously.
    /// Sub-projects that currently have open editor documents in `OverlayFileSystem` are never evicted.
    pub max_active_projects: usize,
}

impl Default for LspPluginConfig {
    fn default() -> Self {
        Self {
            force_strict_templates: false,
            suppress_diagnostic_codes: Vec::new(),
            enable_inlay_hints: true,
            enable_code_lens: true,
            max_active_projects: configured_max_active_lsp_projects(),
        }
    }
}

struct ProjectCompilerSession {
    compiler: NgCompiler,
    root_files: Vec<String>,
    options: NgCompilerOptions,
    last_diagnostics: HashMap<String, Vec<NgDiagnostic>>,
    last_access_tick: u64,
}

pub struct LspWorkspaceSession {
    pub fs: Arc<OverlayFileSystem>,
    pub workspace_root: Option<PathBuf>,
    pub config: RwLock<LspPluginConfig>,
    projects: RefCell<HashMap<String, ProjectCompilerSession>>,
    access_tick: Cell<u64>,
    /// Universal cache of exported Angular symbols from all `node_modules` packages + `tsconfig.paths`.
    external_package_cache: RwLock<Option<Vec<DirectiveSymbol>>>,
}

impl LspWorkspaceSession {
    pub fn new(fs: Arc<OverlayFileSystem>) -> Self {
        let fs_dyn: Arc<dyn FileSystem> = fs.clone();
        set_global_file_system(fs_dyn);
        Self {
            fs,
            workspace_root: None,
            config: RwLock::new(LspPluginConfig::default()),
            projects: RefCell::new(HashMap::new()),
            access_tick: Cell::new(0),
            external_package_cache: RwLock::new(None),
        }
    }

    fn next_access_tick(&self) -> u64 {
        let next = self.access_tick.get().saturating_add(1);
        self.access_tick.set(next);
        next
    }

    pub fn active_project_count(&self) -> usize {
        self.projects.borrow().len()
    }

    /// Evicts least-recently-used sub-project `NgCompiler` sessions that have zero open documents
    /// in `OverlayFileSystem` when loaded project count exceeds `max_active_projects`.
    pub fn prune_inactive_projects(&self) {
        self.evict_inactive_projects_with_protected(None);
    }

    fn evict_inactive_projects_with_protected(&self, protected_tsconfig: Option<&str>) {
        let max_active = self
            .config
            .read()
            .map_or(DEFAULT_MAX_ACTIVE_LSP_PROJECTS, |c| c.max_active_projects);
        if max_active == 0 {
            return;
        }
        let current_len = self.projects.borrow().len();
        if current_len <= max_active {
            return;
        }

        let mut pinned_tsconfigs = FxHashSet::default();
        if let Some(p) = protected_tsconfig {
            pinned_tsconfigs.insert(p.to_owned());
        }
        for open_path in self.fs.open_overlay_paths() {
            if let Some(ts) = self.find_nearest_tsconfig(&open_path) {
                pinned_tsconfigs.insert(normalize_key(&ts.to_string_lossy()));
            }
        }

        let mut projects = self.projects.borrow_mut();
        if projects.len() <= max_active {
            return;
        }

        let mut evictable: Vec<(String, u64)> = projects
            .iter()
            .filter(|(k, _)| !pinned_tsconfigs.contains(*k))
            .map(|(k, v)| (k.clone(), v.last_access_tick))
            .collect();
        evictable.sort_by_key(|(_, tick)| *tick);

        for (tsconfig_key, _) in evictable {
            if projects.len() <= max_active {
                break;
            }
            projects.remove(&tsconfig_key);
        }
    }

    pub fn set_workspace_root(&mut self, root: PathBuf) {
        self.workspace_root = Some(root);
        self.projects.borrow_mut().clear();
        if let Ok(mut ext) = self.external_package_cache.write() {
            *ext = None;
        }
    }

    pub fn update_config(&self, raw: &serde_json::Value) {
        if let Ok(mut cfg) = self.config.write() {
            let lsp_obj = raw.get("ngrs").and_then(|n| n.get("lsp")).unwrap_or(raw);
            if let Some(strict) = lsp_obj
                .get("strictTemplates")
                .or_else(|| lsp_obj.get("forceStrictTemplates"))
                .and_then(serde_json::Value::as_bool)
            {
                cfg.force_strict_templates = strict;
            }
            if let Some(inlay) = lsp_obj
                .get("inlayHints")
                .and_then(|v| v.as_bool().or_else(|| v.get("enabled").and_then(|e| e.as_bool())))
            {
                cfg.enable_inlay_hints = inlay;
            }
            if let Some(lens) = lsp_obj.get("codeLens").and_then(serde_json::Value::as_bool) {
                cfg.enable_code_lens = lens;
            }
            if let Some(arr) = lsp_obj
                .get("suppressDiagnosticCodes")
                .or_else(|| lsp_obj.get("suppressAngularDiagnosticCodes"))
                .and_then(serde_json::Value::as_array)
            {
                cfg.suppress_diagnostic_codes = arr
                    .iter()
                    .filter_map(|v| v.as_i64().map(|n| n as i32))
                    .collect();
            }
            if let Some(max_proj) = lsp_obj
                .get("maxActiveProjects")
                .and_then(serde_json::Value::as_u64)
            {
                cfg.max_active_projects = max_proj as usize;
            }
        }
        self.prune_inactive_projects();
    }

    pub fn find_nearest_tsconfig(&self, file_path: &str) -> Option<PathBuf> {
        let mut cur = Path::new(file_path).parent();
        while let Some(dir) = cur {
            for name in ["tsconfig.app.json", "tsconfig.lib.json", "tsconfig.json"] {
                let cand = dir.join(name);
                if cand.exists() {
                    return Some(cand);
                }
            }
            if let Some(root) = self.workspace_root.as_deref()
                && dir == root
            {
                break;
            }
            cur = dir.parent();
        }
        if let Some(root) = self.workspace_root.as_deref() {
            for name in ["tsconfig.app.json", "tsconfig.lib.json", "tsconfig.json"] {
                let cand = root.join(name);
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
        None
    }

    fn create_fresh_project_session(&self, tsconfig_str: &str) -> Result<ProjectCompilerSession, Vec<NgDiagnostic>> {
        let fs_dyn: Arc<dyn FileSystem> = self.fs.clone();
        let parsed = read_configuration_with_fs(tsconfig_str, None, None, &fs_dyn);
        if !parsed.errors.is_empty() {
            return Err(parsed.errors);
        }

        let mut options = parsed.ng_options.clone();
        options.enable_template_type_checker = true;
        options.use_poisoned_data = true;
        if let Ok(cfg) = self.config.read()
            && cfg.force_strict_templates
        {
            options.strict_templates = true;
        }

        let host = NgCompilerHost::wrap(fs_dyn, parsed.root_names.clone(), &options);
        let mut compiler = NgCompiler::from_host(&host, options.clone());
        compiler.set_one_shot_mode(false);

        Ok(ProjectCompilerSession {
            compiler,
            root_files: parsed.root_names,
            options,
            last_diagnostics: HashMap::new(),
            last_access_tick: self.next_access_tick(),
        })
    }

    /// Notifies the session that `abs_file` was opened or edited, updating the live `NgCompiler`
    /// incrementally (`update_with_changed_resources` for `.html`/`.css` or
    /// `incremental_from_state_ticket` for `.ts`) and returning fresh semantic + suggestion diagnostics.
    pub fn check_file(&self, abs_file: &str) -> Vec<NgDiagnostic> {
        let Some(tsconfig_path) = self.find_nearest_tsconfig(abs_file) else {
            return Vec::new();
        };
        let tsconfig_str = normalize_key(&tsconfig_path.to_string_lossy());
        let norm_file = normalize_key(abs_file);

        let mut created_new_project = false;
        let mut projects = self.projects.borrow_mut();
        if let Some(proj) = projects.get_mut(&tsconfig_str) {
            proj.last_access_tick = self.next_access_tick();
            if is_typescript_file(&norm_file) {
                // Re-read root_names in case a new `.ts` file was added to a globbed tsconfig
                let fs_dyn: Arc<dyn FileSystem> = self.fs.clone();
                let parsed = read_configuration_with_fs(&tsconfig_str, None, None, &fs_dyn);
                if parsed.errors.is_empty() {
                    proj.root_files = parsed.root_names;
                }
                if !proj.root_files.iter().any(|r| normalize_key(r) == norm_file)
                    && !norm_file.contains("/node_modules/")
                {
                    proj.root_files.push(norm_file.clone());
                }

                let old_program = proj.compiler.program();
                let old_state = proj.compiler.incremental_state();
                let (prev_ts, prev_ng) = proj.compiler.take_diagnostic_caches();

                let host = NgCompilerHost::wrap(
                    self.fs.clone() as Arc<dyn FileSystem>,
                    proj.root_files.clone(),
                    &proj.options,
                );
                let new_program = if proj.options.ts_options.single_threaded.is_true() {
                    host.create_single_threaded_program(proj.options.ts_options)
                } else {
                    host.create_program(proj.options.ts_options)
                };
                let adapter = host.create_adapter(new_program, &proj.options);
                let ticket = incremental_from_state_ticket(
                    old_program,
                    old_state,
                    new_program,
                    Box::new(adapter),
                    None,
                    None,
                );
                let mut next_compiler = NgCompiler::from_ticket(ticket, proj.options.clone());
                next_compiler.set_one_shot_mode(false);
                next_compiler.seed_incremental_diagnostic_caches(old_program, prev_ts, prev_ng);
                proj.compiler = next_compiler;
            } else {
                // Fast O(1) resource-only update (`.html`, `.css`, `.scss`) — keeps the TS Program warm!
                let mut changed = IndexSet::new();
                changed.insert(AbsoluteFsPath::new_unchecked(norm_file.clone()));
                proj.compiler.update_with_changed_resources(&changed);
            }
        } else {
            match self.create_fresh_project_session(&tsconfig_str) {
                Ok(proj) => {
                    projects.insert(tsconfig_str.clone(), proj);
                    created_new_project = true;
                }
                Err(errs) => return errs,
            }
        }

        let diags = {
            let Some(proj) = projects.get_mut(&tsconfig_str) else {
                return Vec::new();
            };

            let mut diags = collect_diagnostics_for_active_file(&mut proj.compiler, &norm_file);

            // Append `@deprecated` suggestion diagnostics (`NgDiagnosticCategory::Suggestion`)
            diags.extend(collect_deprecated_template_diagnostics(
                &mut proj.compiler,
                &norm_file,
            ));

            if let Ok(cfg) = self.config.read()
                && !cfg.suppress_diagnostic_codes.is_empty()
            {
                diags.retain(|d| !cfg.suppress_diagnostic_codes.contains(&d.code));
            }

            proj.last_diagnostics
                .insert(norm_file, diags.clone());
            diags
        };
        drop(projects);
        if created_new_project {
            self.evict_inactive_projects_with_protected(Some(&tsconfig_str));
        }
        diags
    }

    pub fn last_diagnostics(&self, abs_file: &str) -> Vec<NgDiagnostic> {
        let Some(tsconfig_path) = self.find_nearest_tsconfig(abs_file) else {
            return Vec::new();
        };
        let tsconfig_str = normalize_key(&tsconfig_path.to_string_lossy());
        let norm_file = normalize_key(abs_file);
        self.projects
            .borrow()
            .get(&tsconfig_str)
            .and_then(|p| p.last_diagnostics.get(&norm_file).cloned())
            .unwrap_or_default()
    }

    /// Borrows the live [`NgCompiler`] owning `abs_file` (creating it on demand if not yet loaded).
    pub fn with_compiler_for_file<R>(
        &self,
        abs_file: &str,
        f: impl FnOnce(&mut NgCompiler) -> R,
    ) -> Option<R> {
        let tsconfig_path = self.find_nearest_tsconfig(abs_file)?;
        let tsconfig_str = normalize_key(&tsconfig_path.to_string_lossy());
        let mut created_new = false;
        let out = {
            let mut projects = self.projects.borrow_mut();
            if !projects.contains_key(&tsconfig_str)
                && let Ok(proj) = self.create_fresh_project_session(&tsconfig_str)
            {
                projects.insert(tsconfig_str.clone(), proj);
                created_new = true;
            }
            let proj = projects.get_mut(&tsconfig_str)?;
            proj.last_access_tick = self.next_access_tick();
            Some(f(&mut proj.compiler))
        };
        if created_new {
            self.evict_inactive_projects_with_protected(Some(&tsconfig_str));
        }
        out
    }

    pub fn find_companion_ts_for_html(&self, html_path: &str) -> Option<String> {
        if let Some(found) = self
            .with_compiler_for_file(html_path, |compiler| {
                let comps = compiler.get_components_with_template_file(html_path);
                comps.into_iter().find_map(|decl| {
                    tsrs_ast::get_source_file_of_node(decl).map(|sf| sf.file_name().to_owned())
                })
            })
            .flatten()
        {
            return Some(found);
        }

        let p = Path::new(html_path);
        let stem = p.file_stem()?.to_str()?;
        let parent = p.parent()?;
        let candidate = parent.join(format!("{stem}.ts"));
        let cand_str = candidate.to_string_lossy().into_owned();
        if self.fs.get_text(&cand_str).is_some() {
            return Some(cand_str);
        }
        None
    }

    pub fn find_companion_html_for_ts(&self, ts_path: &str) -> Option<String> {
        self.with_compiler_for_file(ts_path, |compiler| {
            let prog = compiler.get_current_program();
            let sf = prog.get_source_file(&normalize_key(ts_path))?;
            for cls in super::utils::collect_classes_in_sf(sf) {
                if let Some(res) = compiler.get_directive_resources(&cls)
                    && let Some(tpl) = res.template
                    && let Some(path) = tpl.path
                {
                    return Some(path.into_string());
                }
            }
            None
        })
        .flatten()
    }

    /// Collects all Angular directives, components, pipes, and NgModules across BOTH the live
    /// `NgCompiler` workspace program AND all external `node_modules` / `tsconfig.paths` packages.
    pub fn scan_workspace_directives(&self) -> Vec<DirectiveSymbol> {
        let mut seen = FxHashSet::default();
        let mut all = Vec::new();

        // 1. Live `NgCompiler` local + loaded `.d.ts` directives/pipes/NgModules
        if let Some(root) = self.workspace_root.as_deref() {
            let probe = root.join("src/main.ts").to_string_lossy().into_owned();
            let _ = self.with_compiler_for_file(&probe, |compiler| {
                collect_compiler_symbols(compiler, &self.fs, &mut seen, &mut all);
            });
        }
        // Also collect from any currently loaded project sessions
        {
            let mut projects = self.projects.borrow_mut();
            for proj in projects.values_mut() {
                collect_compiler_symbols(&mut proj.compiler, &self.fs, &mut seen, &mut all);
            }
        }

        // 2. Universal `node_modules` `package.json` + `tsconfig.paths` index (catches unimported packages!)
        self.ensure_external_package_cache();
        if let Ok(ext_guard) = self.external_package_cache.read()
            && let Some(ext_syms) = ext_guard.as_ref()
        {
            for sym in ext_syms {
                let key = format!("{}::{}", sym.file_path, sym.class_name);
                if seen.insert(key) {
                    all.push(sym.clone());
                }
            }
        }

        all
    }

    fn ensure_external_package_cache(&self) {
        if let Ok(guard) = self.external_package_cache.read()
            && guard.is_some()
        {
            return;
        }
        let Some(root) = self.workspace_root.as_deref() else {
            return;
        };

        let mut discovered = Vec::new();

        // A. Scan `tsconfig.json` / `tsconfig.base.json` `compilerOptions.paths`
        for cfg_name in ["tsconfig.base.json", "tsconfig.json", "tsconfig.app.json"] {
            let cfg_path = root.join(cfg_name);
            if let Some(cfg_text) = self.fs.get_text(&cfg_path.to_string_lossy())
                && let Ok(val) = crate::perform_compile::parse_jsonc(&cfg_text)
                && let Some(paths_obj) = val
                    .get("compilerOptions")
                    .and_then(|c| c.get("paths"))
                    .and_then(|p| p.as_object())
            {
                let base_url = val
                    .get("compilerOptions")
                    .and_then(|c| c.get("baseUrl"))
                    .and_then(|b| b.as_str())
                    .map(|b| root.join(b))
                    .unwrap_or_else(|| root.to_path_buf());
                for (alias, targets) in paths_obj {
                    if alias.contains('*') {
                        continue;
                    }
                    if let Some(first_target) = targets.as_array().and_then(|a| a.first()).and_then(|v| v.as_str()) {
                        let resolved = resolve_ts_entry_file(&base_url.join(first_target));
                        if let Some(entry_ts) = resolved {
                            scan_ts_barrel_exports(&entry_ts, alias, &self.fs, &mut discovered, 0);
                        }
                    }
                }
            }
        }

        // B. Universal `node_modules` package entrypoint scanner (parallelized across Rayon cores!)
        let nm_dir = root.join("node_modules");
        if let Ok(entries) = std::fs::read_dir(&nm_dir) {
            let mut candidates: Vec<(PathBuf, String)> = Vec::new();
            for ent in entries.flatten() {
                let name = ent.file_name().to_string_lossy().into_owned();
                if name.starts_with('.')
                    || matches!(
                        name.as_str(),
                        "@types"
                            | "@babel"
                            | "@esbuild"
                            | "@rollup"
                            | "@rolldown"
                            | "@typescript-eslint"
                            | "typescript"
                            | "eslint"
                            | "vite"
                            | "rolldown"
                            | "webpack"
                            | "rxjs"
                            | "zone.js"
                            | "tslib"
                    )
                {
                    continue;
                }
                let path = ent.path();
                if name.starts_with('@') {
                    if let Ok(scoped_entries) = std::fs::read_dir(&path) {
                        for sub in scoped_entries.flatten() {
                            let sub_name = sub.file_name().to_string_lossy().into_owned();
                            if sub_name.starts_with('.') {
                                continue;
                            }
                            let pkg_spec = format!("{name}/{sub_name}");
                            candidates.push((sub.path(), pkg_spec));
                        }
                    }
                } else {
                    candidates.push((path, name));
                }
            }

            if !candidates.is_empty() {
                let scanned_batches: Vec<Vec<DirectiveSymbol>> = crate::worker_pool().install(|| {
                    candidates
                        .par_iter()
                        .map(|(pkg_dir, pkg_spec)| {
                            let _id_guard = tsrs_ast::use_id_blocks();
                            let mut local = Vec::new();
                            scan_npm_package_dir(pkg_dir, pkg_spec, &mut local);
                            tsrs_core::ptr::release_own_arena();
                            local
                        })
                        .collect()
                });
                for batch in scanned_batches {
                    discovered.extend(batch);
                }
            }
        }

        if let Ok(mut guard) = self.external_package_cache.write() {
            *guard = Some(discovered);
        }
    }
}

fn collect_diagnostics_for_active_file(
    compiler: &mut NgCompiler,
    norm_file: &str,
) -> Vec<NgDiagnostic> {
    if is_typescript_file(norm_file) {
        let mut diags = compiler.get_diagnostics_for_file_with_mode(norm_file, OptimizeFor::SingleFile);
        // Also include diagnostics anchored in any companion external template when `.ts` changes
        let prog = compiler.get_current_program();
        if let Some(sf) = prog.get_source_file(norm_file) {
            for cls in super::utils::collect_classes_in_sf(sf) {
                if let Some(res) = compiler.get_directive_resources(&cls)
                    && res.template.as_ref().is_some_and(|t| t.path.is_some())
                {
                    let ttc = compiler.get_template_type_checker();
                    for td in ttc.get_diagnostics_for_component(&cls) {
                        diags.push(td.into_ng_diagnostic());
                    }
                }
            }
        }
        diags
    } else {
        let comps = compiler.get_components_with_template_file(norm_file);
        let mut out = Vec::new();
        for decl in comps {
            if let Some(cls) = ClassDeclaration::try_from_node(decl) {
                for td in compiler
                    .get_template_type_checker()
                    .get_diagnostics_for_component(&cls)
                {
                    out.push(td.into_ng_diagnostic());
                }
            }
        }
        out
    }
}

/// Walks template nodes of components in `norm_file` to surface `@deprecated` suggestion diagnostics
/// (mirrors `getSuggestionDiagnostics` in `@angular/language-service/src/language_service.ts`).
fn collect_deprecated_template_diagnostics(
    compiler: &mut NgCompiler,
    norm_file: &str,
) -> Vec<NgDiagnostic> {
    let infos = super::utils::get_all_type_check_infos_for_file(compiler, norm_file);
    let mut suggestions = Vec::new();

    for info in infos {
        let mut check_spans: Vec<(crate::typecheck::api::SymbolNode, (usize, usize), String)> =
            Vec::new();
        collect_template_symbol_candidates(&info.nodes, &mut check_spans);

        let ttc = compiler.get_template_type_checker();
        for (sym_node, (start, end), label) in check_spans {
            let Some(sym) = ttc.get_symbol_of_node(sym_node, &info.declaration) else {
                continue;
            };
            let ts_sym_opt = match &sym {
                crate::typecheck::api::Symbol::Element(el_sym) => el_sym
                    .directives
                    .first()
                    .and_then(|d| ttc.get_ts_symbol_of_symbol(&crate::typecheck::api::Symbol::Directive(d.clone()))),
                crate::typecheck::api::Symbol::InputBinding(inp) => inp
                    .bindings
                    .first()
                    .and_then(|b| ttc.get_ts_symbol_of_binding(b)),
                crate::typecheck::api::Symbol::OutputBinding(out) => out
                    .bindings
                    .first()
                    .and_then(|b| ttc.get_ts_symbol_of_binding(b)),
                crate::typecheck::api::Symbol::Pipe(pipe_sym) => {
                    ttc.get_ts_symbol_of_class_symbol(&pipe_sym.class_symbol)
                }
                other => ttc.get_ts_symbol_of_symbol(other),
            };
            if let Some(ts_sym) = ts_sym_opt
                && let (_, Some(reason)) = extract_symbol_docs_and_deprecated(ts_sym)
            {
                suggestions.push(NgDiagnostic {
                    category: NgDiagnosticCategory::Suggestion,
                    code: 6385, // TS6385 `@deprecated` suggestion diagnostic
                    file: None,
                    file_name: Some(norm_file.to_owned()),
                    start: Some(start as u32),
                    length: Some((end.saturating_sub(start)).max(1) as u32),
                    message_text: format!("'{label}' is deprecated: {reason}").into(),
                    related_information: Vec::new(),
                    source: "ngtsc",
                    reports_unnecessary: false,
                    reports_deprecated: true,
                });
            }
        }
    }

    suggestions
}

fn collect_template_symbol_candidates(
    nodes: &[ngrs_compiler::render3::r3_ast::Node],
    out: &mut Vec<(crate::typecheck::api::SymbolNode, (usize, usize), String)>,
) {
    use crate::typecheck::api::SymbolNode;
    use ngrs_compiler::expression_parser::ast::AST;
    use ngrs_compiler::render3::r3_ast::Node;

    fn visit_expr_candidates(
        ast: &AST,
        out: &mut Vec<(SymbolNode, (usize, usize), String)>,
    ) {
        match ast {
            AST::PropertyRead(p) => {
                out.push((
                    SymbolNode::from(ast.clone()),
                    (p.name_span.start, p.name_span.end),
                    p.name.clone(),
                ));
                visit_expr_candidates(&p.receiver, out);
            }
            AST::SafePropertyRead(p) => {
                out.push((
                    SymbolNode::from(ast.clone()),
                    (p.name_span.start, p.name_span.end),
                    p.name.clone(),
                ));
                visit_expr_candidates(&p.receiver, out);
            }
            AST::BindingPipe(bp) => {
                out.push((
                    SymbolNode::from(bp.clone()),
                    (bp.name_span.start, bp.name_span.end),
                    bp.name.clone(),
                ));
                visit_expr_candidates(&bp.exp, out);
                for a in &bp.args {
                    visit_expr_candidates(a, out);
                }
            }
            AST::Call(c) => {
                visit_expr_candidates(&c.receiver, out);
                for a in &c.args {
                    visit_expr_candidates(a, out);
                }
            }
            AST::Interpolation(i) => {
                for e in &i.expressions {
                    visit_expr_candidates(e, out);
                }
            }
            AST::Binary(b) => {
                visit_expr_candidates(&b.left, out);
                visit_expr_candidates(&b.right, out);
            }
            AST::Conditional(c) => {
                visit_expr_candidates(&c.condition, out);
                visit_expr_candidates(&c.true_exp, out);
                visit_expr_candidates(&c.false_exp, out);
            }
            _ => {}
        }
    }

    for n in nodes {
        match n {
            Node::BoundText(bt) => visit_expr_candidates(&bt.value.ast, out),
            Node::Element(el) => {
                let s = el.start_source_span.start.offset + 1;
                out.push((SymbolNode::from(n.clone()), (s, s + el.name.len()), el.name.clone()));
                for inp in &el.inputs {
                    out.push((
                        SymbolNode::from(Node::BoundAttribute(inp.clone())),
                        (inp.key_span.start.offset, inp.key_span.end.offset),
                        inp.name.clone(),
                    ));
                    visit_expr_candidates(&inp.value.ast, out);
                }
                for ev in &el.outputs {
                    out.push((
                        SymbolNode::from(Node::BoundEvent(ev.clone())),
                        (ev.key_span.start.offset, ev.key_span.end.offset),
                        ev.name.clone(),
                    ));
                    visit_expr_candidates(&ev.handler.ast, out);
                }
                collect_template_symbol_candidates(&el.children, out);
            }
            Node::ForLoopBlock(fl) => {
                visit_expr_candidates(&fl.expression.ast, out);
                collect_template_symbol_candidates(&fl.children, out);
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    if let Some(e) = &br.expression {
                        visit_expr_candidates(&e.ast, out);
                    }
                    collect_template_symbol_candidates(&br.children, out);
                }
            }
            Node::SwitchBlock(sw) => {
                visit_expr_candidates(&sw.expression.ast, out);
                for grp in &sw.groups {
                    collect_template_symbol_candidates(&grp.children, out);
                }
            }
            Node::DeferredBlock(def) => collect_template_symbol_candidates(&def.children, out),
            Node::LetDeclaration(ld) => visit_expr_candidates(&ld.value.ast, out),
            Node::Template(tpl) => collect_template_symbol_candidates(&tpl.children, out),
            _ => {}
        }
    }
}

fn collect_compiler_symbols(
    compiler: &mut NgCompiler,
    fs: &OverlayFileSystem,
    seen: &mut FxHashSet<String>,
    out: &mut Vec<DirectiveSymbol>,
) {
    let prog = compiler.get_current_program();
    let sfs: Vec<_> = prog
        .get_source_files()
        .iter()
        .copied()
        .filter(|sf| !sf.file_name().ends_with(".ngtypecheck.ts"))
        .collect();

    for sf in sfs {
        let file_path = sf.file_name().to_owned();
        if sf.is_declaration_file()
            && !sf.text().contains("ɵdir")
            && !sf.text().contains("ɵcmp")
            && !sf.text().contains("ɵpipe")
            && !sf.text().contains("ɵmod")
        {
            continue;
        }
        let pkg_spec = infer_package_specifier_from_path(&file_path);
        for cls in super::utils::collect_classes_in_sf(sf) {
            let key = format!("{file_path}::{}", cls.name);
            if !seen.insert(key) {
                continue;
            }
            let pos = crate::util::node_start(cls.name_node, Some(sf)).unwrap_or(0) as usize;
            let (line, character) = offset_to_lsp_position(sf.text(), pos);

            match compiler.get_meta(&cls) {
                Some(crate::core::CompiledClassMetadata::Directive(dir)) => {
                    let Some(selector) = dir.selector.clone() else {
                        continue;
                    };
                    let mut inputs = Vec::new();
                    for prop_val in dir.inputs.iter() {
                        let pub_name = &prop_val.binding_property_name;
                        inputs.push(MemberInfo {
                            name: prop_val.class_property_name.clone(),
                            kind: 5,
                            detail: format!("@Input() {pub_name}"),
                            type_annotation: None,
                            params: Vec::new(),
                            return_type: None,
                            is_input: true,
                            is_output: false,
                            is_model: false,
                            is_signal: prop_val.is_signal,
                            is_required: prop_val.required,
                            binding_name: Some(pub_name.clone()),
                            line,
                            character,
                        });
                    }
                    let mut outputs = Vec::new();
                    for prop_val in dir.outputs.iter() {
                        let pub_name = &prop_val.binding_property_name;
                        outputs.push(MemberInfo {
                            name: prop_val.class_property_name.clone(),
                            kind: 5,
                            detail: format!("@Output() {pub_name}"),
                            type_annotation: None,
                            params: Vec::new(),
                            return_type: None,
                            is_input: false,
                            is_output: true,
                            is_model: false,
                            is_signal: false,
                            is_required: false,
                            binding_name: Some(pub_name.clone()),
                            line,
                            character,
                        });
                    }
                    let ng_mod_name = compiler
                        .get_template_type_checker()
                        .get_owning_ng_module(&cls)
                        .map(|m| m.name.clone());

                    out.push(DirectiveSymbol {
                        selector,
                        class_name: cls.name.clone(),
                        file_path: file_path.clone(),
                        package_specifier: pkg_spec.clone(),
                        ng_module_name: ng_mod_name,
                        line,
                        character,
                        is_pipe: false,
                        is_component: dir.is_component,
                        is_standalone: dir.is_standalone,
                        is_ng_module: false,
                        inputs,
                        outputs,
                        models: Vec::new(),
                    });
                }
                Some(crate::core::CompiledClassMetadata::Pipe(pipe)) => {
                    let Some(pipe_name) = pipe.name.clone() else {
                        continue;
                    };
                    out.push(DirectiveSymbol {
                        selector: pipe_name,
                        class_name: cls.name.clone(),
                        file_path: file_path.clone(),
                        package_specifier: pkg_spec.clone(),
                        ng_module_name: None,
                        line,
                        character,
                        is_pipe: true,
                        is_component: false,
                        is_standalone: pipe.is_standalone,
                        is_ng_module: false,
                        inputs: Vec::new(),
                        outputs: Vec::new(),
                        models: Vec::new(),
                    });
                }
                Some(crate::core::CompiledClassMetadata::NgModule(_)) => {
                    let _ = fs;
                    out.push(DirectiveSymbol {
                        selector: cls.name.clone(),
                        class_name: cls.name.clone(),
                        file_path: file_path.clone(),
                        package_specifier: pkg_spec.clone(),
                        ng_module_name: None,
                        line,
                        character,
                        is_pipe: false,
                        is_component: false,
                        is_standalone: false,
                        is_ng_module: true,
                        inputs: Vec::new(),
                        outputs: Vec::new(),
                        models: Vec::new(),
                    });
                }
                None => {}
            }
        }
    }
}

fn infer_package_specifier_from_path(file_path: &str) -> Option<String> {
    let norm = file_path.replace('\\', "/");
    let idx = norm.rfind("/node_modules/")?;
    let after = &norm[idx + "/node_modules/".len()..];
    let parts: Vec<&str> = after.split('/').collect();
    if parts.is_empty() {
        return None;
    }
    if parts[0].starts_with('@') && parts.len() >= 2 {
        Some(format!("{}/{}", parts[0], parts[1]))
    } else {
        Some(parts[0].to_owned())
    }
}

fn resolve_ts_entry_file(cand: &Path) -> Option<PathBuf> {
    if cand.is_file() {
        return Some(cand.to_path_buf());
    }
    for ext in ["ts", "d.ts"] {
        let with_ext = cand.with_extension(ext);
        if with_ext.is_file() {
            return Some(with_ext);
        }
    }
    for idx in ["index.ts", "public-api.ts", "src/index.ts", "index.d.ts"] {
        let joined = cand.join(idx);
        if joined.is_file() {
            return Some(joined);
        }
    }
    None
}

fn scan_ts_barrel_exports(
    ts_file: &Path,
    alias_specifier: &str,
    fs: &OverlayFileSystem,
    out: &mut Vec<DirectiveSymbol>,
    depth: usize,
) {
    if depth > 4 {
        return;
    }
    let path_str = ts_file.to_string_lossy().into_owned();
    let Some(text) = fs.get_text(&path_str) else {
        return;
    };
    let sf = parse_source_file(
        SourceFileParseOptions {
            file_name: path_str.clone(),
            path: tspath::Path::new(&path_str),
            external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
        },
        &text,
        ScriptKind::TS,
    );
    if path_str.ends_with(".d.ts") {
        sf.is_declaration_file.set(true);
        extract_dts_ivy_symbols_ast(sf, &path_str, alias_specifier, out);
        return;
    }

    for &stmt in sf.statements().nodes() {
        if stmt.kind() == Kind::ExportDeclaration
            && let Some(spec) = stmt.module_specifier()
            && let Some(parent) = ts_file.parent()
            && let Some(next_file) = resolve_ts_entry_file(&parent.join(spec.text()))
        {
            scan_ts_barrel_exports(&next_file, alias_specifier, fs, out, depth + 1);
        }
        if is_class_declaration(stmt)
            && let Some(cls) = ClassDeclaration::try_from_node(stmt)
        {
            extract_ts_decorator_symbol_ast(sf, &cls, &path_str, Some(alias_specifier), out);
        }
    }
}

fn scan_npm_package_dir(pkg_dir: &Path, pkg_spec: &str, out: &mut Vec<DirectiveSymbol>) {
    let mut visited_dts: FxHashSet<PathBuf> = FxHashSet::default();
    // Check root `package.json` + secondary entry points (e.g. `@angular/common/http`, `@angular/material/button`)
    let root_pkg_json = pkg_dir.join("package.json");
    if let Ok(raw) = std::fs::read_to_string(&root_pkg_json) {
        // Fast pre-filter: skip full npm packages whose `package.json` has dependency blocks
        // without any Angular / APF / FESM markers (while still scanning minimal synthetic test fixtures).
        let has_dep_blocks = raw.contains("\"dependencies\"")
            || raw.contains("\"peerDependencies\"")
            || raw.contains("\"devDependencies\"");
        if has_dep_blocks
            && !pkg_spec.starts_with("@angular/")
            && !raw.contains("@angular/")
            && !raw.contains("fesm20")
            && !raw.contains("esm20")
            && !raw.contains("ng-packagr")
            && !raw.contains("ngPackage")
        {
            return;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(dts_rel) = val
                .get("typings")
                .or_else(|| val.get("types"))
                .and_then(|v| v.as_str())
            {
                let dts_path = pkg_dir.join(dts_rel);
                scan_dts_file_with_ast(&dts_path, pkg_spec, out, &mut visited_dts, 0);
            } else if pkg_dir.join("index.d.ts").is_file() {
                scan_dts_file_with_ast(&pkg_dir.join("index.d.ts"), pkg_spec, out, &mut visited_dts, 0);
            }

            // Also check `exports` map for secondary entry points (`./http`, `./testing`, etc.)
            if let Some(exports_obj) = val.get("exports").and_then(|e| e.as_object()) {
                for (subkey, subval) in exports_obj {
                    if subkey == "." || subkey == "./package.json" || subkey.contains('*') {
                        continue;
                    }
                    let types_rel = subval
                        .get("types")
                        .or_else(|| subval.get("typings"))
                        .and_then(|v| v.as_str());
                    if let Some(rel) = types_rel
                        && let Some(sub_suffix) = subkey.strip_prefix("./")
                    {
                        let sub_spec = format!("{pkg_spec}/{sub_suffix}");
                        scan_dts_file_with_ast(&pkg_dir.join(rel), &sub_spec, out, &mut visited_dts, 0);
                    }
                }
            }
            return;
        }
    }
    if pkg_dir.join("index.d.ts").is_file() {
        scan_dts_file_with_ast(&pkg_dir.join("index.d.ts"), pkg_spec, out, &mut visited_dts, 0);
    }
}

fn scan_dts_file_with_ast(
    dts_path: &Path,
    pkg_spec: &str,
    out: &mut Vec<DirectiveSymbol>,
    visited_dts: &mut FxHashSet<PathBuf>,
    depth: usize,
) {
    if depth > 3 || !visited_dts.insert(dts_path.to_path_buf()) {
        return;
    }
    let Ok(text) = std::fs::read_to_string(dts_path) else {
        return;
    };
    let has_ivy_defs = text.contains("ɵdir")
        || text.contains("ɵcmp")
        || text.contains("ɵpipe")
        || text.contains("ɵmod");
    if !has_ivy_defs && !text.contains("export *") && !text.contains("export {") {
        return;
    }
    let path_str = dts_path.to_string_lossy().into_owned();
    let sf = parse_source_file(
        SourceFileParseOptions {
            file_name: path_str.clone(),
            path: tspath::Path::new(&path_str),
            external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
        },
        &text,
        ScriptKind::TS,
    );
    sf.is_declaration_file.set(true);

    if has_ivy_defs {
        extract_dts_ivy_symbols_ast(sf, &path_str, pkg_spec, out);
    }

    // Follow `export * from './...'` or `export { ... } from './...'` inside `.d.ts` barrels
    if let Some(parent) = dts_path.parent() {
        for &stmt in sf.statements().nodes() {
            if stmt.kind() == Kind::ExportDeclaration
                && let Some(spec) = stmt.module_specifier()
                && spec.text().starts_with('.')
                && let Some(next_dts) = resolve_ts_entry_file(&parent.join(spec.text()))
                && next_dts.to_string_lossy().ends_with(".d.ts")
            {
                scan_dts_file_with_ast(&next_dts, pkg_spec, out, visited_dts, depth + 1);
            }
        }
    }
}

/// Uses `TypeScriptReflectionHost` + `DtsMetadataReader` directly on parsed `.d.ts` ASTs!
fn extract_dts_ivy_symbols_ast(
    sf: tsrs_core::P<tsrs_ast::SourceFile>,
    file_path: &str,
    pkg_spec: &str,
    out: &mut Vec<DirectiveSymbol>,
) {
    let reflector = TypeScriptReflectionHost::syntactic();
    let dts_reader = crate::metadata::DtsMetadataReader::new(&reflector);

    for &stmt in sf.statements().nodes() {
        if !is_class_declaration(stmt) {
            continue;
        }
        let Some(cls) = ClassDeclaration::try_from_node(stmt) else {
            continue;
        };
        let pos = crate::util::node_start(cls.name_node, Some(sf)).unwrap_or(0) as usize;
        let (line, character) = offset_to_lsp_position(sf.text(), pos);
        let ref_ = crate::imports::Reference::new(cls.clone());

        if let Some(dir) = dts_reader.get_directive_metadata(&ref_) {
            let Some(selector) = dir.selector.clone() else {
                continue;
            };
            let inputs = dir
                .inputs
                .iter()
                .map(|prop_val| {
                    let pub_name = &prop_val.binding_property_name;
                    MemberInfo {
                        name: prop_val.class_property_name.clone(),
                        kind: 5,
                        detail: format!("@Input() {pub_name} ({pkg_spec})"),
                        type_annotation: None,
                        params: Vec::new(),
                        return_type: None,
                        is_input: true,
                        is_output: false,
                        is_model: false,
                        is_signal: prop_val.is_signal,
                        is_required: prop_val.required,
                        binding_name: Some(pub_name.clone()),
                        line,
                        character,
                    }
                })
                .collect();
            let outputs = dir
                .outputs
                .iter()
                .map(|prop_val| {
                    let pub_name = &prop_val.binding_property_name;
                    MemberInfo {
                        name: prop_val.class_property_name.clone(),
                        kind: 5,
                        detail: format!("@Output() {pub_name} ({pkg_spec})"),
                        type_annotation: None,
                        params: Vec::new(),
                        return_type: None,
                        is_input: false,
                        is_output: true,
                        is_model: false,
                        is_signal: false,
                        is_required: false,
                        binding_name: Some(pub_name.clone()),
                        line,
                        character,
                    }
                })
                .collect();

            out.push(DirectiveSymbol {
                selector,
                class_name: cls.name.clone(),
                file_path: file_path.to_owned(),
                package_specifier: Some(pkg_spec.to_owned()),
                ng_module_name: None,
                line,
                character,
                is_pipe: false,
                is_component: dir.is_component,
                is_standalone: dir.is_standalone,
                is_ng_module: false,
                inputs,
                outputs,
                models: Vec::new(),
            });
        } else if let Some(pipe) = dts_reader.get_pipe_metadata(&ref_)
            && let Some(pipe_name) = pipe.name.clone()
        {
            out.push(DirectiveSymbol {
                selector: pipe_name,
                class_name: cls.name.clone(),
                file_path: file_path.to_owned(),
                package_specifier: Some(pkg_spec.to_owned()),
                ng_module_name: None,
                line,
                character,
                is_pipe: true,
                is_component: false,
                is_standalone: pipe.is_standalone,
                is_ng_module: false,
                inputs: Vec::new(),
                outputs: Vec::new(),
                models: Vec::new(),
            });
        } else if dts_reader.get_ng_module_metadata(&ref_).is_some() {
            out.push(DirectiveSymbol {
                selector: cls.name.clone(),
                class_name: cls.name.clone(),
                file_path: file_path.to_owned(),
                package_specifier: Some(pkg_spec.to_owned()),
                ng_module_name: None,
                line,
                character,
                is_pipe: false,
                is_component: false,
                is_standalone: false,
                is_ng_module: true,
                inputs: Vec::new(),
                outputs: Vec::new(),
                models: Vec::new(),
            });
        }
    }
}

fn extract_ts_decorator_symbol_ast(
    sf: tsrs_core::P<tsrs_ast::SourceFile>,
    cls: &ClassDeclaration,
    file_path: &str,
    pkg_spec: Option<&str>,
    out: &mut Vec<DirectiveSymbol>,
) {
    let reflector = TypeScriptReflectionHost::syntactic();
    let Some(decorators) = reflector.get_decorators_of_declaration(cls.node) else {
        return;
    };
    let pos = crate::util::node_start(cls.name_node, Some(sf)).unwrap_or(0) as usize;
    let (line, character) = offset_to_lsp_position(sf.text(), pos);

    for dec in decorators {
        if (dec.name == "Component" || dec.name == "Directive" || dec.name == "Pipe")
            && let Some(args) = &dec.args
            && let Some(&first_arg) = args.first()
            && first_arg.kind() == Kind::ObjectLiteralExpression
        {
            let mut selector = None;
            let mut pipe_name = None;
            let mut is_standalone = true;
            for &prop in first_arg.properties() {
                if prop.kind() == Kind::PropertyAssignment {
                    let pname = prop.name().map(|n| n.text()).unwrap_or("");
                    let init: Option<tsrs_core::P<TsNode>> = prop.initializer();
                    if pname == "selector"
                        && let Some(v) = init
                        && v.kind() == Kind::StringLiteral
                    {
                        selector = Some(v.text().to_owned());
                    } else if pname == "name"
                        && let Some(v) = init
                        && v.kind() == Kind::StringLiteral
                    {
                        pipe_name = Some(v.text().to_owned());
                    } else if pname == "standalone"
                        && let Some(v) = init
                    {
                        is_standalone = v.kind() != Kind::FalseKeyword;
                    }
                }
            }
            if dec.name == "Pipe" {
                if let Some(pn) = pipe_name {
                    out.push(DirectiveSymbol {
                        selector: pn,
                        class_name: cls.name.clone(),
                        file_path: file_path.to_owned(),
                        package_specifier: pkg_spec.map(str::to_owned),
                        ng_module_name: None,
                        line,
                        character,
                        is_pipe: true,
                        is_component: false,
                        is_standalone,
                        is_ng_module: false,
                        inputs: Vec::new(),
                        outputs: Vec::new(),
                        models: Vec::new(),
                    });
                }
            } else if let Some(sel) = selector {
                out.push(DirectiveSymbol {
                    selector: sel,
                    class_name: cls.name.clone(),
                    file_path: file_path.to_owned(),
                    package_specifier: pkg_spec.map(str::to_owned),
                    ng_module_name: None,
                    line,
                    character,
                    is_pipe: false,
                    is_component: dec.name == "Component",
                    is_standalone,
                    is_ng_module: false,
                    inputs: Vec::new(),
                    outputs: Vec::new(),
                    models: Vec::new(),
                });
            }
        }
    }
}
