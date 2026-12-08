//! Native Rust Angular Language Server (`ngrs lsp`), Linter (`ngrs lint`) & Codemod (`ngrs migrate`) N-API Bindings.

use super::*;

// ============================================================================
// Native Rust LSP, Linter & Codemod Migrator N-API Bindings
// ============================================================================

/// Runs the native Rust Angular Language Server (`ngrs lsp`) over JSON-RPC `stdio`.
///
/// Allows `@ngrs/language-server`, `@ngrs/build` (`npx ngrs lsp --stdio`), and the VS Code
/// extension to launch the full 1:1 Rust Angular Language Server directly from the prebuilt
/// N-API `.node` addon without requiring a Rust toolchain or secondary binary download.
#[napi]
pub fn run_lsp_stdio() -> i32 {
    mimalloc_tuning::configure_once();
    ngrs_ngtsc::file_system::set_global_file_system(Arc::new(OsFileSystem::new()));
    ngrs_ngtsc::lsp::run_lsp_stdio()
}

#[napi(object)]
#[derive(Debug, Clone, Default)]
pub struct NapiLintOptions {
    pub workspace_root: Option<String>,
    pub project: Option<String>,
    pub fix: Option<bool>,
    pub cache: Option<bool>,
    pub max_warnings: Option<u32>,
    pub rules: Option<HashMap<String, String>>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiLintDiagnostic {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub severity: String,
    pub rule: String,
    pub message: String,
    pub fixable: Option<bool>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiLintReport {
    pub diagnostics: Vec<NapiLintDiagnostic>,
    pub error_count: u32,
    pub warning_count: u32,
    pub fixed_files: Vec<String>,
    pub checked_files: u32,
    pub cached: Option<bool>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct CachedLintSnapshot {
    sources_digest: u64,
    extra_files: Vec<String>,
    report: ngrs_ngtsc::lint::LintReport,
}

pub(crate) fn collect_lint_source_files_under(dir: &Path, out: &mut std::collections::BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        let name = ent.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if p.is_dir() {
            if name_str.starts_with('.')
                || matches!(
                    name_str,
                    "node_modules" | "dist" | "coverage" | "out-tsc" | "target"
                )
            {
                continue;
            }
            collect_lint_source_files_under(&p, out);
        } else if p.is_file() {
            let lower_name = name_str.to_ascii_lowercase();
            let ext = Path::new(name_str).extension();
            let is_lint_src = (ext.is_some_and(|e| e.eq_ignore_ascii_case("ts"))
                && !lower_name.ends_with(".spec.ts")
                && !lower_name.ends_with(".test.ts"))
                || ext.is_some_and(|e| e.eq_ignore_ascii_case("html"));
            if is_lint_src {
                out.insert(p);
            }
        }
    }
}

pub(crate) fn compute_lint_sources_digest(tsconfigs: &[PathBuf], extra_files: &[String]) -> u64 {
    let mut files = std::collections::BTreeSet::new();
    let mut scanned_roots = std::collections::HashSet::new();
    for ts in tsconfigs {
        files.insert(ts.clone());
        if let Some(parent) = ts.parent()
            && scanned_roots.insert(parent.to_path_buf())
        {
            collect_lint_source_files_under(parent, &mut files);
        }
    }
    for extra in extra_files {
        let ep = PathBuf::from(extra);
        if ep.is_file() {
            files.insert(ep);
        }
    }

    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut h = OFFSET;
    for file in files {
        for &b in file.to_string_lossy().as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(PRIME);
        }
        h ^= 0xff;
        h = h.wrapping_mul(PRIME);
        if let Ok(bytes) = std::fs::read(&file) {
            for &b in &bytes {
                h ^= u64::from(b);
                h = h.wrapping_mul(PRIME);
            }
        }
        h ^= 0xfe;
        h = h.wrapping_mul(PRIME);
    }
    h
}

pub(crate) fn compute_lint_cache_key(
    workspace_root: &Path,
    tsconfigs: &[PathBuf],
    explicit_rules: &HashMap<String, ngrs_ngtsc::lint::RuleSeverity>,
) -> String {
    use std::fmt::Write as _;
    let mut buf = String::with_capacity(256);
    buf.push_str("v1|");
    buf.push_str(&workspace_root.to_string_lossy());
    for ts in tsconfigs {
        buf.push('|');
        buf.push_str(&ts.to_string_lossy());
        let discovered =
            ngrs_ngtsc::lint::discover_eslint_rule_overrides(workspace_root, ts.parent());
        let mut sorted_disc: Vec<_> = discovered.into_iter().collect();
        sorted_disc.sort_by(|a, b| a.0.cmp(&b.0));
        for (rk, rv) in sorted_disc {
            let _ = write!(buf, ";d:{rk}={rv:?}");
        }
    }
    let mut sorted_exp: Vec<_> = explicit_rules.iter().collect();
    sorted_exp.sort_by(|a, b| a.0.cmp(b.0));
    for (rk, rv) in sorted_exp {
        let _ = write!(buf, ";e:{rk}={rv:?}");
    }
    fnv1a_128_bytes(buf.as_bytes())
}

pub(crate) fn map_lint_report_to_napi(
    report: ngrs_ngtsc::lint::LintReport,
    cached: bool,
) -> NapiLintReport {
    NapiLintReport {
        diagnostics: report
            .diagnostics
            .into_iter()
            .map(|d| NapiLintDiagnostic {
                file: d.file,
                line: d.line,
                column: d.column,
                severity: match d.severity {
                    ngrs_ngtsc::lint::RuleSeverity::Error => "error".to_owned(),
                    ngrs_ngtsc::lint::RuleSeverity::Warn => "warning".to_owned(),
                    ngrs_ngtsc::lint::RuleSeverity::Off => "off".to_owned(),
                },
                rule: d.rule,
                message: d.message,
                fixable: d.fixable,
            })
            .collect(),
        error_count: report.error_count as u32,
        warning_count: report.warning_count as u32,
        fixed_files: report.fixed_files,
        checked_files: report.checked_files as u32,
        cached: Some(cached),
    }
}

/// Runs the native Rust Angular Component & Template Linter (`ngrs lint`) in-process.
#[napi]
pub fn lint_project(options: Option<NapiLintOptions>) -> NapiLintReport {
    mimalloc_tuning::configure_once();
    ngrs_ngtsc::file_system::set_file_system(Arc::new(OsFileSystem::new()));
    let opts = options.unwrap_or_default();
    let workspace_root = opts
        .workspace_root.map_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")), PathBuf::from);
    let project_tsconfig = opts.project.map(PathBuf::from);
    let fix = opts.fix.unwrap_or(false);
    let use_cache = opts.cache.unwrap_or(true);

    let mut rule_overrides = HashMap::new();
    if let Some(rules) = opts.rules {
        for (k, v) in rules {
            let sev = match v.as_str() {
                "off" | "0" => ngrs_ngtsc::lint::RuleSeverity::Off,
                "error" | "2" => ngrs_ngtsc::lint::RuleSeverity::Error,
                _ => ngrs_ngtsc::lint::RuleSeverity::Warn,
            };
            rule_overrides.insert(k, sev);
        }
    }

    let tsconfigs =
        ngrs_ngtsc::lint::discover_tsconfigs(&workspace_root, project_tsconfig.as_deref());
    let ws_str = workspace_root.to_string_lossy().into_owned();
    let cache_key = if use_cache && !tsconfigs.is_empty() {
        Some(compute_lint_cache_key(
            &workspace_root,
            &tsconfigs,
            &rule_overrides,
        ))
    } else {
        None
    };

    if !fix
        && let Some(ref key) = cache_key
        && let Some(raw_json) = disk_cache::NativeDiskCache::open_for(&ws_str).get_string("lint", key)
        && let Ok(snapshot) = serde_json::from_str::<CachedLintSnapshot>(&raw_json)
    {
        let current_digest = compute_lint_sources_digest(&tsconfigs, &snapshot.extra_files);
        if current_digest == snapshot.sources_digest {
            return map_lint_report_to_napi(snapshot.report, true);
        }
    }

    let report = ngrs_ngtsc::lint::lint_project(&ngrs_ngtsc::lint::LintOptions {
        workspace_root,
        project_tsconfig,
        fix,
        max_warnings: opts.max_warnings.map(|n| n as usize),
        format: "json".to_owned(),
        rule_overrides,
    });

    if let Some(ref key) = cache_key {
        let extra_files: Vec<String> = report.diagnostics.iter().map(|d| d.file.clone()).collect();
        let digest = compute_lint_sources_digest(&tsconfigs, &extra_files);
        let snap = CachedLintSnapshot {
            sources_digest: digest,
            extra_files,
            report: LintReportForCache::clone_clean(&report),
        };
        if let Ok(encoded) = serde_json::to_vec(&snap) {
            disk_cache::NativeDiskCache::open_for(&ws_str).set_bytes("lint", key, &encoded);
        }
    }

    map_lint_report_to_napi(report, false)
}

pub(crate) struct LintReportForCache;
impl LintReportForCache {
    fn clone_clean(r: &ngrs_ngtsc::lint::LintReport) -> ngrs_ngtsc::lint::LintReport {
        let mut c = r.clone();
        c.fixed_files.clear();
        c
    }
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiMigrateOptions {
    pub schematic: String,
    pub workspace_root: Option<String>,
    pub project: Option<String>,
    pub dry_run: Option<bool>,
    pub force: Option<bool>,
    pub runner: Option<String>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiMigratedFile {
    pub file: String,
    pub edits_applied: u32,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiMigrateReport {
    pub schematic: String,
    pub dry_run: bool,
    pub modified_files: Vec<NapiMigratedFile>,
    pub total_edits: u32,
}

/// Runs native Rust Angular bulk AST codemods (`signal-inputs`, `signal-queries`, `inject`,
/// `control-flow`, `self-closing-tags`, `all`) in-process.
#[napi]
pub fn migrate_project(options: NapiMigrateOptions) -> NapiMigrateReport {
    mimalloc_tuning::configure_once();
    ngrs_ngtsc::file_system::set_file_system(Arc::new(OsFileSystem::new()));
    let workspace_root = options
        .workspace_root.map_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")), PathBuf::from);
    let mut schematic = options.schematic;
    if schematic == "unit-test"
        && let Some(ref r) = options.runner
    {
        if r.eq_ignore_ascii_case("bun") {
            "unit-test-bun".clone_into(&mut schematic);
        } else if r.eq_ignore_ascii_case("vitest") {
            "unit-test-vitest".clone_into(&mut schematic);
        }
    }
    let report = ngrs_ngtsc::migrate::migrate_project(&ngrs_ngtsc::migrate::MigrateOptions {
        workspace_root,
        project_tsconfig: options.project.map(PathBuf::from),
        schematic,
        dry_run: options.dry_run.unwrap_or(false),
        force: options.force.unwrap_or(false),
        format: "json".to_owned(),
    });
    NapiMigrateReport {
        schematic: report.schematic,
        dry_run: report.dry_run,
        modified_files: report
            .modified_files
            .into_iter()
            .map(|f| NapiMigratedFile {
                file: f.file,
                edits_applied: f.edits_applied as u32,
            })
            .collect(),
        total_edits: report.total_edits as u32,
    }
}

#[napi(object)]
#[derive(Debug, Clone, Default)]
pub struct NapiFormatOptions {
    pub print_width: Option<u32>,
    pub tab_width: Option<u32>,
    pub use_tabs: Option<bool>,
    pub single_attribute_per_line: Option<bool>,
}

impl NapiFormatOptions {
    fn into_core(self) -> ngrs_ngtsc::fmt::FormatOptions {
        let mut out = ngrs_ngtsc::fmt::FormatOptions::default();
        if let Some(pw) = self.print_width {
            out.print_width = (pw as usize).max(20);
        }
        if let Some(tw) = self.tab_width {
            out.tab_width = (tw as usize).max(1);
        }
        if let Some(ut) = self.use_tabs {
            out.use_tabs = ut;
        }
        if let Some(sapl) = self.single_attribute_per_line {
            out.single_attribute_per_line = sapl;
        }
        out
    }
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiFormatResult {
    pub formatted: String,
    pub changed: bool,
}

#[napi(object)]
#[derive(Debug, Clone, Default)]
pub struct NapiFormatWorkspaceOptions {
    pub targets: Option<Vec<String>>,
    pub check_only: Option<bool>,
    pub print_width: Option<u32>,
    pub tab_width: Option<u32>,
    pub use_tabs: Option<bool>,
    pub single_attribute_per_line: Option<bool>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiFormatWorkspaceReport {
    pub checked_files: u32,
    pub changed_files: Vec<String>,
}

/// Formats an Angular HTML & Control-Flow template string in-process in Rust.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn format_angular_template(
    source: String,
    options: Option<NapiFormatOptions>,
) -> NapiFormatResult {
    let fmt_opts = options.unwrap_or_default().into_core();
    let res = ngrs_ngtsc::fmt::format_angular_template(&source, &fmt_opts);
    NapiFormatResult {
        formatted: res.formatted,
        changed: res.changed,
    }
}

/// Formats either a standalone `.html` file or inline `@Component({ template: `...` })` regions in a `.ts` file.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn format_angular_file(
    file_path: String,
    source: String,
    options: Option<NapiFormatOptions>,
) -> NapiFormatResult {
    let fmt_opts = options.unwrap_or_default().into_core();
    let res = ngrs_ngtsc::fmt::format_angular_file(&file_path, &source, &fmt_opts);
    NapiFormatResult {
        formatted: res.formatted,
        changed: res.changed,
    }
}

/// Multi-core Rayon workspace formatter for `.html` and `.component.ts` files (`ngrs fmt`).
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn format_workspace(options: Option<NapiFormatWorkspaceOptions>) -> NapiFormatWorkspaceReport {
    mimalloc_tuning::configure_once();
    let opts = options.unwrap_or_default();
    let fmt_opts = NapiFormatOptions {
        print_width: opts.print_width,
        tab_width: opts.tab_width,
        use_tabs: opts.use_tabs,
        single_attribute_per_line: opts.single_attribute_per_line,
    }
    .into_core();
    let targets = opts
        .targets
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let report = ngrs_ngtsc::fmt::format_workspace(&ngrs_ngtsc::fmt::FmtCliOptions {
        targets,
        check_only: opts.check_only.unwrap_or(false),
        format_options: fmt_opts,
    });
    NapiFormatWorkspaceReport {
        checked_files: report.checked_files as u32,
        changed_files: report.changed_files,
    }
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiDtsSkeletonCacheStats {
    pub memory_entries: u32,
    pub memory_hits: f64,
    pub disk_hits: f64,
    pub misses: f64,
    pub bytes_saved: f64,
}

/// Returns cross-project `node_modules/**/*.d.ts` skeleton cache hit/miss & byte-saving telemetry.
#[napi]
pub fn dts_skeleton_cache_stats() -> NapiDtsSkeletonCacheStats {
    let s = crate::dts_skeleton::get_dts_skeleton_stats();
    NapiDtsSkeletonCacheStats {
        memory_entries: s.memory_entries,
        memory_hits: s.memory_hits as f64,
        disk_hits: s.disk_hits as f64,
        misses: s.misses as f64,
        bytes_saved: s.bytes_saved as f64,
    }
}

/// Clears the in-process `node_modules/**/*.d.ts` skeleton memory cache and resets telemetry counters.
#[napi]
pub fn dts_skeleton_cache_clear() {
    crate::dts_skeleton::clear_dts_skeleton_mem_cache();
}
