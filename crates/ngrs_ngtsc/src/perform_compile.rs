//! Top-level configuration loading, diagnostic formatting, exit-code calculation, and
//! compilation orchestration (`perform_compile`).
//!
//! 1:1 port of `@angular/compiler-cli/src/perform_compile.ts` and `EmitFlags` from
//! `@angular/compiler-cli/src/transformers/api.ts`.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, Not, Sub};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::str::FromStr;
use std::sync::Arc;
use crate::perf::recorder::ClockInstant as Instant;

use indexmap::{IndexMap, IndexSet};
#[cfg(not(target_arch = "wasm32"))]
use ngrs_compiler::i18n::MessageBundle;
#[cfg(not(target_arch = "wasm32"))]
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use rustc_hash::FxHashSet;
use serde_json::{Map as JsonMap, Value as JsonValue};
use tsrs_compiler::Program;
use tsrs_core::{
    CompilerOptions, ModuleResolutionKind, P, ProjectReference, Tristate, compute_ecma_line_starts,
    position_to_line_and_byte_offset, tspath,
};
use tsrs_tsoptions::{
    new_tsconfig_source_file_from_file_path, parse_json_source_file_config_file_content,
};

pub use crate::core::{
    DEFAULT_TS_VERSION, MAX_TS_VERSION, MIN_TS_VERSION, NgCustomTransformers, check_version,
    compare_numbers, compare_versions, current_type_script_version, is_version_between,
    restore_type_script_version_for_testing, set_type_script_version_for_testing, to_numbers,
    verify_supported_type_script_version,
};
use crate::core::{
    CompilationTicket, DiagnosticCategoryLabel, ExtendedDiagnosticsChecks,
    ExtendedDiagnosticsConfig, I18nTranslationAction, NgCompiler, NgCompilerHost,
    NgCompilerOptions, NgEmitResult, NgIncrementalState, incremental_from_state_ticket,
};
use crate::cycles::CycleHandlingStrategy;
use crate::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnostic, NgDiagnosticCategory,
    NgDiagnosticMessageChain, NgDiagnosticMessageText, NgRelatedInformation,
    absolute_error_code_from_diagnostic_code, ng_error_code, replace_ts_with_ng_in_errors,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::extract_i18n::i18n_extract;
use crate::file_system::{
    AbsoluteFsPath, FileSystem, NgtscCompilerHost, OsFileSystem, get_file_system,
    is_file_system_configured,
};
use crate::incremental::path_str_to_abs_path;
use crate::transform::CompilationMode;

/// Default Angular CLI diagnostic code (`api.DEFAULT_ERROR_CODE`).
pub const DEFAULT_ERROR_CODE: i32 = 100;

/// Unknown/internal fatal Angular CLI diagnostic code (`api.UNKNOWN_ERROR_CODE`).
pub const UNKNOWN_ERROR_CODE: i32 = 500;

/// Diagnostic `source` tag for Angular CLI-level diagnostics (`api.SOURCE`).
pub const SOURCE: &str = "angular";

// ============================================================================
// EmitFlags (1:1 with `api.EmitFlags`)
// ============================================================================

/// Bitflags controlling which outputs [`perform_compilation`] emits.
///
/// Mirrors `EmitFlags` in `@angular/compiler-cli/src/transformers/api.ts`.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EmitFlags(u32);

#[allow(non_upper_case_globals)]
impl EmitFlags {
    pub const NONE: Self = Self(0);
    pub const DTS: Self = Self(1 << 0);
    pub const JS: Self = Self(1 << 1);
    pub const Metadata: Self = Self(1 << 2);
    pub const I18nBundle: Self = Self(1 << 3);
    pub const Codegen: Self = Self(1 << 4);

    pub const Default: Self = Self(Self::DTS.0 | Self::JS.0 | Self::Codegen.0);
    pub const All: Self = Self(
        Self::DTS.0 | Self::JS.0 | Self::Metadata.0 | Self::I18nBundle.0 | Self::Codegen.0,
    );

    #[inline]
    pub const fn empty() -> Self {
        Self::NONE
    }

    #[inline]
    pub const fn all() -> Self {
        Self::All
    }

    #[inline]
    pub const fn bits(self) -> u32 {
        self.0
    }

    #[inline]
    pub const fn from_bits_truncate(bits: u32) -> Self {
        Self(bits & Self::All.0)
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    #[inline]
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    #[inline]
    pub fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }
}

impl Default for EmitFlags {
    fn default() -> Self {
        Self::Default
    }
}

impl BitOr for EmitFlags {
    type Output = Self;

    #[inline]
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for EmitFlags {
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for EmitFlags {
    type Output = Self;

    #[inline]
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for EmitFlags {
    #[inline]
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

impl BitXor for EmitFlags {
    type Output = Self;

    #[inline]
    fn bitxor(self, rhs: Self) -> Self {
        Self(self.0 ^ rhs.0)
    }
}

impl Not for EmitFlags {
    type Output = Self;

    #[inline]
    fn not(self) -> Self {
        Self(!self.0 & Self::All.0)
    }
}

impl Sub for EmitFlags {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

// ============================================================================
// ParsedConfiguration & calc_project_file_and_base_path
// ============================================================================

/// Resolved `project_file` (`tsconfig.json` path) and `base_path` (project directory).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFileAndBasePath {
    pub project_file: AbsoluteFsPath,
    pub base_path: AbsoluteFsPath,
}

/// Resolves `project` (either a directory like `"."` or a config file path like
/// `"./tsconfig.app.json"`) to its concrete `tsconfig.json` file path and base directory.
///
/// Mirrors `calcProjectFileAndBasePath` in `@angular/compiler-cli/src/perform_compile.ts`.
pub fn calc_project_file_and_base_path(
    project: &str,
    fs: &dyn FileSystem,
) -> ProjectFileAndBasePath {
    let abs_project = fs.resolve(&[project]);
    let project_is_dir = fs.lstat(&abs_project).is_ok_and(|st| {
        st.is_directory()
            || (st.is_symbolic_link()
                && fs.stat(&abs_project).is_ok_and(|target| target.is_directory()))
    });

    let project_file = if project_is_dir {
        AbsoluteFsPath::new_unchecked(fs.join_str(abs_project.as_str(), &["tsconfig.json"]))
    } else {
        abs_project.clone()
    };
    let project_dir = if project_is_dir {
        abs_project.into_string()
    } else {
        fs.dirname_str(abs_project.as_str())
    };
    let base_path = fs.resolve(&[&project_dir]);

    ProjectFileAndBasePath {
        project_file,
        base_path,
    }
}

/// Complete TypeScript + Angular configuration parsed from `tsconfig.json` (and any `"extends"`
/// chain).
///
/// Mirrors `ParsedConfiguration` in `@angular/compiler-cli/src/perform_compile.ts`.
#[derive(Debug, Clone)]
pub struct ParsedConfiguration {
    pub project: AbsoluteFsPath,
    pub root_names: Vec<String>,
    pub ts_options: CompilerOptions,
    pub ng_options: NgCompilerOptions,
    pub emit_flags: EmitFlags,
    pub errors: Vec<NgDiagnostic>,
    pub project_references: Vec<ProjectReference>,
}

impl ParsedConfiguration {
    /// Creates an error [`ParsedConfiguration`] when reading or parsing fails.
    pub fn from_errors(project: AbsoluteFsPath, errors: Vec<NgDiagnostic>) -> Self {
        let ts_options = CompilerOptions::default();
        let ng_options = NgCompilerOptions::with_ts_options(P::new(ts_options.clone()));
        Self {
            project,
            root_names: Vec::new(),
            ts_options,
            ng_options,
            emit_flags: EmitFlags::Default,
            errors,
            project_references: Vec::new(),
        }
    }
}

/// Resolves the active [`FileSystem`], falling back to [`OsFileSystem`] when no global/thread-local
/// filesystem has been configured yet.
pub(crate) fn active_file_system() -> Arc<dyn FileSystem> {
    if is_file_system_configured() {
        get_file_system()
    } else {
        Arc::new(OsFileSystem::new())
    }
}

/// Cache storing parsed `"angularCompilerOptions"` maps for extended `tsconfig` files across
/// [`read_configuration_with_cache`] calls, mirroring TypeScript's `extendedConfigCache: ts.MapLike<ts.ExtendedConfigCacheEntry>`.
#[derive(Debug, Clone, Default)]
pub struct ExtendedConfigCache {
    entries: Arc<std::sync::Mutex<rustc_hash::FxHashMap<AbsoluteFsPath, JsonMap<String, JsonValue>>>>,
}

impl ExtendedConfigCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }

    pub fn invalidate(&self, path: &AbsoluteFsPath) {
        self.entries.lock().unwrap().remove(path);
    }

    pub fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.lock().unwrap().is_empty()
    }
}

/// Reads and parses `tsconfig.json` (supporting JSONC comments & trailing commas, single and array
/// `"extends"` chains, `compilerOptions`, and `"angularCompilerOptions"` /
/// `"bazelOptions.angularCompilerOptions"`) using the active [`FileSystem`].
///
/// Mirrors `readConfiguration` in `@angular/compiler-cli/src/perform_compile.ts`.
pub fn read_configuration(
    project: &str,
    existing_ts_options: Option<&CompilerOptions>,
    existing_ng_options: Option<&NgCompilerOptions>,
) -> ParsedConfiguration {
    let fs = active_file_system();
    read_configuration_with_fs(project, existing_ts_options, existing_ng_options, &fs)
}

/// Variant of [`read_configuration`] accepting an explicit [`FileSystem`].
pub fn read_configuration_with_fs(
    project: &str,
    existing_ts_options: Option<&CompilerOptions>,
    existing_ng_options: Option<&NgCompilerOptions>,
    fs: &Arc<dyn FileSystem>,
) -> ParsedConfiguration {
    read_configuration_with_cache_and_overrides(
        project,
        existing_ts_options,
        existing_ng_options,
        None,
        fs,
        None,
    )
}

/// Variant of [`read_configuration`] accepting an [`ExtendedConfigCache`] and optional explicit
/// JSON key-value overrides (`existingOptions` in TypeScript, including explicit `false` booleans).
pub fn read_configuration_with_cache(
    project: &str,
    existing_ts_options: Option<&CompilerOptions>,
    existing_ng_options: Option<&NgCompilerOptions>,
    fs: &Arc<dyn FileSystem>,
    extended_config_cache: Option<&ExtendedConfigCache>,
) -> ParsedConfiguration {
    read_configuration_with_cache_and_overrides(
        project,
        existing_ts_options,
        existing_ng_options,
        None,
        fs,
        extended_config_cache,
    )
}

/// Full-featured variant of [`read_configuration`] supporting both [`ExtendedConfigCache`] and an
/// explicit JSON override map (`existingOptions` in `readConfiguration(project, existingOptions)`).
pub fn read_configuration_with_cache_and_overrides(
    project: &str,
    existing_ts_options: Option<&CompilerOptions>,
    existing_ng_options: Option<&NgCompilerOptions>,
    existing_ng_json_overrides: Option<&JsonMap<String, JsonValue>>,
    fs: &Arc<dyn FileSystem>,
    extended_config_cache: Option<&ExtendedConfigCache>,
) -> ParsedConfiguration {
    let ProjectFileAndBasePath {
        project_file,
        base_path,
    } = calc_project_file_and_base_path(project, &**fs);

    if !fs.exists(&project_file) || !fs.stat(&project_file).is_ok_and(|s| s.is_file()) {
        let diag = create_cli_diagnostic(
            NgDiagnosticCategory::Error,
            5083,
            format!("Cannot read file '{project_file}'."),
        );
        return ParsedConfiguration::from_errors(project_file, vec![diag]);
    }

    let raw_text = match fs.read_file(&project_file) {
        Ok(t) => t,
        Err(err) => {
            let diag = create_cli_diagnostic(
                NgDiagnosticCategory::Error,
                5083,
                format!("Cannot read file '{project_file}': {err}"),
            );
            return ParsedConfiguration::from_errors(project_file, vec![diag]);
        }
    };

    let ng_host = NgtscCompilerHost::with_defaults(Arc::clone(fs));
    let cwd = ng_host.get_current_directory();
    let case_sensitive = ng_host.use_case_sensitive_file_names();

    let tsconfig_sf = new_tsconfig_source_file_from_file_path(
        project_file.as_str(),
        tspath::to_path(project_file.as_str(), &cwd, case_sensitive),
        &raw_text,
    );
    let parsed_cmd = parse_json_source_file_config_file_content(
        tsconfig_sf,
        &ng_host,
        base_path.as_str(),
        existing_ts_options,
        None,
        project_file.as_str(),
        &[],
        None,
    );

    let mut errors: Vec<NgDiagnostic> = parsed_cmd
        .errors
        .iter()
        .copied()
        .map(NgDiagnostic::from_ts_diagnostic)
        .collect();

    let mut ts_options = parsed_cmd
        .compiler_options()
        .map_or_else(CompilerOptions::default, |p| (*p).clone());
    if ts_options.config_file_path.is_empty() {
        project_file
            .as_str()
            .clone_into(&mut ts_options.config_file_path);
    }
    normalize_legacy_ts5_base_url_and_paths(
        &mut ts_options,
        &mut errors,
        &**fs,
        case_sensitive,
        base_path.as_str(),
    );

    // Parse JSONC and recursively merge `"angularCompilerOptions"` from base -> leaf!
    let mut visited = FxHashSet::default();
    let mut has_explicit_files_list = false;
    let merged_ng_json = match parse_jsonc(&raw_text) {
        Ok(root_val) => {
            has_explicit_files_list = root_val.get("files").is_some();
            read_angular_compiler_options_map(
                &project_file,
                &root_val,
                &**fs,
                &mut visited,
                extended_config_cache,
                false,
            )
        }
        Err(json_err) => {
            if errors.is_empty() {
                errors.push(create_cli_diagnostic(
                    NgDiagnosticCategory::Error,
                    1005,
                    format!("Failed to parse '{project_file}': {json_err}"),
                ));
            }
            JsonMap::new()
        }
    };

    let mut flags_meta = ExtraEmitFlagsConfig::default();
    let mut ng_options = NgCompilerOptions::with_ts_options(P::new(ts_options.clone()));
    // In `@angular/compiler-cli` (`compiler.ts:1066`: `options.strictTemplates !== false`),
    // `strictTemplates` defaults to `true` unless explicitly set to `false` in `tsconfig`.
    ng_options.strict_templates = true;
    apply_angular_compiler_options_json(
        &merged_ng_json,
        &mut ng_options,
        &mut ts_options,
        &mut flags_meta,
        &mut errors,
        &base_path,
        &**fs,
    );

    if let Some(existing_ng) = existing_ng_options {
        overlay_existing_ng_options(&mut ng_options, existing_ng);
    }
    if let Some(json_overrides) = existing_ng_json_overrides {
        apply_angular_compiler_options_json(
            json_overrides,
            &mut ng_options,
            &mut ts_options,
            &mut flags_meta,
            &mut errors,
            &base_path,
            &**fs,
        );
    }

    // Re-apply explicit CLI `existing_ts_options` over any TS keys inside `angularCompilerOptions`.
    if let Some(existing_ts) = existing_ts_options {
        if existing_ts.no_emit != Tristate::Unknown {
            ts_options.no_emit = existing_ts.no_emit;
        }
        if !existing_ts.out_dir.is_empty() {
            ts_options.out_dir.clone_from(&existing_ts.out_dir);
        }
        if !existing_ts.root_dir.is_empty() {
            ts_options.root_dir.clone_from(&existing_ts.root_dir);
        }
        if existing_ts.declaration != Tristate::Unknown {
            ts_options.declaration = existing_ts.declaration;
        }
        if existing_ts.emit_declaration_only != Tristate::Unknown {
            ts_options.emit_declaration_only = existing_ts.emit_declaration_only;
        }
        if existing_ts.source_map != Tristate::Unknown {
            ts_options.source_map = existing_ts.source_map;
        }
        if existing_ts.no_lib != Tristate::Unknown {
            ts_options.no_lib = existing_ts.no_lib;
        }
        if existing_ts.single_threaded != Tristate::Unknown {
            ts_options.single_threaded = existing_ts.single_threaded;
        }
    }

    // Keep `ng_options.ts_options` synchronized with the final `ts_options`.
    if ts_options.single_threaded.is_unknown()
        && existing_ng_options.is_some_and(|o| !o.ts_options.single_threaded.is_unknown())
    {
        ts_options.single_threaded = existing_ng_options.unwrap().ts_options.single_threaded;
    }
    if ng_options.angular_core_version.is_none() {
        ng_options.angular_core_version = detect_angular_core_version(&base_path, fs.as_ref());
    }
    if ng_options.enable_css_var_namespacing.is_none() {
        ng_options.enable_css_var_namespacing = Some(detect_css_var_namespacing_support(
            &base_path,
            fs.as_ref(),
            ng_options.angular_core_version.as_deref(),
        ));
    }
    ng_options.skip_metadata_emit = flags_meta.skip_metadata_emit;
    ng_options.skip_template_codegen = flags_meta.skip_template_codegen;
    ng_options.ts_options = P::new(ts_options.clone());

    let mut emit_flags = EmitFlags::Default;
    if !flags_meta.skip_metadata_emit && ng_options.flat_module_out_file.is_none() {
        emit_flags |= EmitFlags::Metadata;
    }
    if flags_meta.skip_template_codegen {
        emit_flags.remove(EmitFlags::Codegen);
    }

    let mut root_names = parsed_cmd.file_names().to_vec();
    if !has_explicit_files_list {
        root_names.sort();
    }

    ParsedConfiguration {
        project: project_file,
        root_names,
        ts_options,
        ng_options,
        emit_flags,
        errors,
        project_references: parsed_cmd.project_references().to_vec(),
    }
}

#[derive(Debug, Default)]
struct ExtraEmitFlagsConfig {
    skip_metadata_emit: bool,
    skip_template_codegen: bool,
}

/// Translates legacy TypeScript 4/5 compiler options (`baseUrl`, non-relative `paths`,
/// `downlevelIteration`, `moduleResolution: "node"`, `ignoreDeprecations`, etc.) into
/// TypeScript 7 semantics while preserving inherited `tsconfig.base.json` wildcard `paths` (`/*`)
/// across multi-level `extends` chains.
fn normalize_legacy_ts5_base_url_and_paths(
    ts_options: &mut CompilerOptions,
    errors: &mut Vec<NgDiagnostic>,
    fs: &dyn FileSystem,
    case_sensitive: bool,
    default_base_path: &str,
) {
    // Normalize legacy TS 4/5 options removed in TS 7 (`program.rs:1730-1798`)
    ts_options.downlevel_iteration = Tristate::Unknown;
    ts_options.ignore_deprecations.clear();
    if matches!(
        ts_options.module_resolution,
        ModuleResolutionKind::NODE10 | ModuleResolutionKind::CLASSIC
    ) {
        ts_options.module_resolution = ModuleResolutionKind::BUNDLER;
    }
    if ts_options.es_module_interop.is_false() {
        ts_options.es_module_interop = Tristate::Unknown;
    }
    if ts_options.allow_synthetic_default_imports.is_false() {
        ts_options.allow_synthetic_default_imports = Tristate::Unknown;
    }
    if ts_options.always_strict.is_false() {
        ts_options.always_strict = Tristate::Unknown;
    }
    if !ts_options.out_file.is_empty() {
        ts_options.out_file.clear();
    }

    let orig_paths_base = ts_options.paths_base_path.clone();
    if !ts_options.base_url.is_empty() {
        let base_url = std::mem::take(&mut ts_options.base_url);
        ts_options.paths_base_path.clone_from(&base_url);

        let compare_opts = tspath::ComparePathsOptions {
            use_case_sensitive_file_names: case_sensitive,
            current_directory: base_url.clone(),
        };

        let mut next_paths = ts_options
            .paths
            .as_deref()
            .cloned()
            .unwrap_or_else(|| tsrs_core::collections::new_ordered_map_with_size_hint(4));

        for (_pattern, targets_opt) in &mut next_paths {
            let Some(targets) = targets_opt else {
                continue;
            };
            for subst in targets.iter_mut() {
                let norm = subst.replace('\\', "/");
                if tspath::path_is_relative(&norm) {
                    if !orig_paths_base.is_empty() && orig_paths_base != base_url {
                        let abs_target =
                            tspath::get_normalized_absolute_path(&norm, &orig_paths_base);
                        let mut rel = tspath::get_relative_path_from_directory(
                            &base_url,
                            &abs_target,
                            &compare_opts,
                        );
                        if !tspath::path_is_relative(&rel) {
                            rel = format!("./{rel}");
                        }
                        *subst = rel;
                    } else if norm != *subst {
                        *subst = norm;
                    }
                } else if !tspath::path_is_absolute(&norm) {
                    if !orig_paths_base.is_empty() && orig_paths_base != base_url {
                        let probe = norm.split('*').next().unwrap_or(&norm).trim_end_matches('/');
                        if !probe.is_empty() {
                            let in_base = AbsoluteFsPath::new_unchecked(
                                tspath::get_normalized_absolute_path(probe, &base_url),
                            );
                            let in_orig = AbsoluteFsPath::new_unchecked(
                                tspath::get_normalized_absolute_path(probe, &orig_paths_base),
                            );
                            if !fs.exists(&in_base) && fs.exists(&in_orig) {
                                let abs_target =
                                    tspath::get_normalized_absolute_path(&norm, &orig_paths_base);
                                let mut rel = tspath::get_relative_path_from_directory(
                                    &base_url,
                                    &abs_target,
                                    &compare_opts,
                                );
                                if !tspath::path_is_relative(&rel) {
                                    rel = format!("./{rel}");
                                }
                                *subst = rel;
                                continue;
                            }
                        }
                    }
                    *subst = format!("./{}", norm.trim_start_matches('/'));
                }
            }
        }

        if !next_paths.contains_key("*") {
            next_paths.insert("*".to_owned(), Some(vec!["./*".to_owned()]));
        }

        ts_options.paths = Some(Arc::new(next_paths));
    } else if let Some(existing_paths) = ts_options.paths.as_deref() {
        let mut changed = false;
        let mut next_paths = existing_paths.clone();
        for (_pattern, targets_opt) in &mut next_paths {
            let Some(targets) = targets_opt else {
                continue;
            };
            for subst in targets.iter_mut() {
                let norm = subst.replace('\\', "/");
                if !tspath::path_is_relative(&norm) && !tspath::path_is_absolute(&norm) {
                    *subst = format!("./{}", norm.trim_start_matches('/'));
                    changed = true;
                } else if norm != *subst {
                    *subst = norm;
                    changed = true;
                }
            }
        }
        if ts_options.paths_base_path.is_empty() {
            default_base_path.clone_into(&mut ts_options.paths_base_path);
        }
        if changed {
            ts_options.paths = Some(Arc::new(next_paths));
        }
    }

    // Legacy TypeScript 5 parity: when `typeRoots` (e.g. `["node_modules/@types"]`) AND `types`
    // (e.g. `["@angular/localize"]`, `["vitest/globals"]`) are both explicitly configured, TS 5
    // falls back to resolving non-`@types/*` entries from `node_modules/<pkg>`, whereas TS 7
    // strictly searches only `typeRoots` (`TS2688`). Because `types` is explicitly `Some(...)`,
    // appending enclosing `node_modules` directories after `typeRoots` only resolves the explicitly
    // requested `types` entries without auto-scanning all packages in `node_modules`.
    if let (Some(roots), Some(types)) = (&mut ts_options.type_roots, &ts_options.types)
        && !types.is_empty()
    {
        let mut extra_at_types_roots: Vec<String> = Vec::new();
        let mut extra_nm_roots: Vec<String> = Vec::new();
        for root in roots.iter() {
            let norm = root.replace('\\', "/");
            let trimmed = norm.trim_end_matches('/');
            if let Some(parent_nm) = trimmed.strip_suffix("/@types")
                && !parent_nm.is_empty()
                && !roots
                    .iter()
                    .any(|r| r.replace('\\', "/").trim_end_matches('/') == parent_nm)
                && !extra_nm_roots.iter().any(|r| r == parent_nm)
            {
                extra_nm_roots.push(parent_nm.to_owned());
            }
        }
        let mut cur = AbsoluteFsPath::new_unchecked(default_base_path.to_owned());
        loop {
            let cand_at_types = fs.resolve(&[cur.as_str(), "node_modules/@types"]);
            let cand_at_norm = cand_at_types.as_str().replace('\\', "/");
            let cand_at_trimmed = cand_at_norm.trim_end_matches('/');
            if fs.exists(&cand_at_types)
                && !roots
                    .iter()
                    .any(|r| r.replace('\\', "/").trim_end_matches('/') == cand_at_trimmed)
                && !extra_at_types_roots.iter().any(|r| r == cand_at_trimmed)
            {
                extra_at_types_roots.push(cand_at_trimmed.to_owned());
            }

            let cand_nm = fs.resolve(&[cur.as_str(), "node_modules"]);
            let cand_norm = cand_nm.as_str().replace('\\', "/");
            let cand_trimmed = cand_norm.trim_end_matches('/');
            if fs.exists(&cand_nm)
                && !roots
                    .iter()
                    .any(|r| r.replace('\\', "/").trim_end_matches('/') == cand_trimmed)
                && !extra_nm_roots.iter().any(|r| r == cand_trimmed)
            {
                extra_nm_roots.push(cand_trimmed.to_owned());
            }
            let parent = fs.dirname_str(cur.as_str());
            if parent.is_empty() || parent == cur.as_str() {
                break;
            }
            cur = AbsoluteFsPath::new_unchecked(parent);
        }
        roots.extend(extra_at_types_roots);
        roots.extend(extra_nm_roots);
    }

    errors.retain(|d| {
        if matches!(d.code, 5090 | 5101 | 5102 | 5103 | 5107 | 5108) {
            return false;
        }
        if d.code == 5023 {
            let msg = d.flatten_message();
            if msg.contains("suppressImplicitAnyIndexErrors")
                || msg.contains("importsNotUsedAsValues")
                || msg.contains("preserveValueImports")
                || msg.contains("keyofStringsOnly")
                || msg.contains("noImplicitUseStrict")
                || msg.contains("charset")
            {
                return false;
            }
        }
        true
    });
}

/// Auto-detects the installed `@angular/core` package version by walking `start_dir` and its
/// ancestor directories looking for `node_modules/@angular/core/package.json`.
///
/// Stops at the nearest `node_modules/@angular/core` directory and treats `"0.0.0-PLACEHOLDER"`
/// (used by Angular's internal conformance test harness) or missing `package.json` as `None`
/// (latest unversioned Angular).
pub(crate) fn detect_angular_core_version(
    start_dir: &AbsoluteFsPath,
    fs: &dyn FileSystem,
) -> Option<String> {
    let mut cur = start_dir.clone();
    loop {
        let pkg_path = fs.resolve(&[cur.as_str(), "node_modules/@angular/core/package.json"]);
        if let Ok(raw) = fs.read_file(&pkg_path) {
            let parsed: JsonValue = serde_json::from_str(&raw).ok()?;
            let ver = parsed.get("version").and_then(JsonValue::as_str)?.trim();
            if ver.is_empty() || ver.starts_with("0.0.0") {
                return None;
            }
            return Some(ver.to_owned());
        }
        let dts_path = fs.resolve(&[cur.as_str(), "node_modules/@angular/core/index.d.ts"]);
        if fs.exists(&dts_path) {
            return None;
        }
        let parent_str = fs.dirname_str(cur.as_str());
        if parent_str.is_empty() || parent_str == cur.as_str() {
            break;
        }
        cur = AbsoluteFsPath::new_unchecked(parent_str);
    }
    None
}

/// Detects whether the workspace's installed `@angular/platform-browser` runtime supports Angular
/// 22+ `%NS%` CSS custom property namespacing (`provideCssVarNamespacing` / `CSS_VAR_NAMESPACE`).
///
/// Returns `false` on all Angular `<= 21` runtimes (and when `@angular/platform-browser` is absent
/// or older than Angular 22.4), preventing `%NS%` from leaking into rendered component `<style>`
/// tags or `renderer.setStyle('--%NS%...')` calls.
pub(crate) fn detect_css_var_namespacing_support(
    start_dir: &AbsoluteFsPath,
    fs: &dyn crate::file_system::ReadonlyFileSystem,
    angular_core_version: Option<&str>,
) -> bool {
    use crate::core::feature_detection::core_version_supports_feature;

    if let Some(core_ver) = angular_core_version
        && !core_ver.starts_with("0.0.0")
        && !core_version_supports_feature(core_ver, ">= 22.0.0-0")
    {
        return false;
    }

    let mut cur = start_dir.clone();
    loop {
        let pb_pkg_path =
            fs.resolve(&[cur.as_str(), "node_modules/@angular/platform-browser/package.json"]);
        if let Ok(raw) = fs.read_file(&pb_pkg_path) {
            let ver_opt = serde_json::from_str::<JsonValue>(&raw)
                .ok()
                .and_then(|v| v.get("version").and_then(JsonValue::as_str).map(str::to_owned));
            if let Some(ver) = ver_opt.as_deref() {
                let trimmed = ver.trim();
                if !trimmed.is_empty()
                    && !trimmed.starts_with("0.0.0")
                    && !core_version_supports_feature(trimmed, ">= 22.0.0-0")
                {
                    return false;
                }
                for rel in [
                    "node_modules/@angular/platform-browser/types/platform-browser.d.ts",
                    "node_modules/@angular/platform-browser/index.d.ts",
                    "node_modules/@angular/platform-browser/fesm2022/platform-browser.mjs",
                ] {
                    let candidate = fs.resolve(&[cur.as_str(), rel]);
                    if let Ok(contents) = fs.read_file(&candidate) {
                        return contents.contains("provideCssVarNamespacing")
                            || contents.contains("CSS_VAR_NAMESPACE");
                    }
                }
                return !trimmed.is_empty()
                    && !trimmed.starts_with("0.0.0")
                    && core_version_supports_feature(trimmed, ">= 22.4.0-0");
            }
            return false;
        }

        let core_pkg_path = fs.resolve(&[cur.as_str(), "node_modules/@angular/core/package.json"]);
        if let Ok(raw) = fs.read_file(&core_pkg_path) {
            let ver_opt = serde_json::from_str::<JsonValue>(&raw)
                .ok()
                .and_then(|v| v.get("version").and_then(JsonValue::as_str).map(str::to_owned));
            return ver_opt.as_deref().is_some_and(|ver| {
                let trimmed = ver.trim();
                !trimmed.is_empty()
                    && !trimmed.starts_with("0.0.0")
                    && core_version_supports_feature(trimmed, ">= 22.4.0-0")
            });
        }

        let parent_str = fs.dirname_str(cur.as_str());
        if parent_str.is_empty() || parent_str == cur.as_str() {
            break;
        }
        cur = AbsoluteFsPath::new_unchecked(parent_str);
    }
    false
}

/// Resolves `%NS%` CSS variable namespacing support for a file path being linked by the Ivy Linker.
pub(crate) fn detect_css_var_namespacing_for_path(
    file_path: &AbsoluteFsPath,
    fs: &dyn crate::file_system::ReadonlyFileSystem,
) -> bool {
    let dir_str = fs.dirname_str(file_path.as_str());
    if dir_str.is_empty() {
        return false;
    }
    let start_dir = AbsoluteFsPath::new_unchecked(dir_str);
    detect_css_var_namespacing_support(&start_dir, fs, None)
}

/// Resolves Angular 20.1+ DOM-only instruction support (`ɵɵdomElementStart`, `ɵɵdomElement`, etc.)
/// for a file path being linked by the Ivy Linker. Returns `false` when the nearest installed
/// `node_modules/@angular/core/package.json` reports a version older than `20.1.0-0`.
pub(crate) fn detect_dom_only_support_for_path(
    file_path: &AbsoluteFsPath,
    fs: &dyn crate::file_system::ReadonlyFileSystem,
) -> bool {
    use crate::core::feature_detection::core_version_supports_feature;

    let dir_str = fs.dirname_str(file_path.as_str());
    if dir_str.is_empty() {
        return true;
    }
    let mut cur = AbsoluteFsPath::new_unchecked(dir_str);
    loop {
        let core_pkg_path = fs.resolve(&[cur.as_str(), "node_modules/@angular/core/package.json"]);
        if let Ok(raw) = fs.read_file(&core_pkg_path) {
            let ver_opt = serde_json::from_str::<JsonValue>(&raw)
                .ok()
                .and_then(|v| v.get("version").and_then(JsonValue::as_str).map(str::to_owned));
            return ver_opt.as_deref().is_none_or(|ver| {
                let trimmed = ver.trim();
                trimmed.is_empty()
                    || trimmed.starts_with("0.0.0")
                    || core_version_supports_feature(trimmed, ">= 20.1.0-0")
            });
        }
        let parent_str = fs.dirname_str(cur.as_str());
        if parent_str.is_empty() || parent_str == cur.as_str() {
            break;
        }
        cur = AbsoluteFsPath::new_unchecked(parent_str);
    }
    true
}

/// Recursively merges `"angularCompilerOptions"` (or `"bazelOptions.angularCompilerOptions"`)
/// across `"extends"` (single string or array of strings) from base -> leaf!
///
/// Mirrors `readAngularCompilerOptions` in `@angular/compiler-cli/src/perform_compile.ts`.
fn read_angular_compiler_options_map(
    config_file: &AbsoluteFsPath,
    config: &JsonValue,
    fs: &dyn FileSystem,
    visited: &mut FxHashSet<AbsoluteFsPath>,
    extended_config_cache: Option<&ExtendedConfigCache>,
    is_extended_file: bool,
) -> JsonMap<String, JsonValue> {
    if is_extended_file
        && let Some(cache) = extended_config_cache
        && let Some(cached_map) = cache.entries.lock().unwrap().get(config_file).cloned()
    {
        return cached_map;
    }

    if !visited.insert(config_file.clone()) {
        return JsonMap::new();
    }

    let own_ng_opts = config
        .get("angularCompilerOptions")
        .and_then(JsonValue::as_object)
        .or_else(|| {
            config
                .get("bazelOptions")
                .and_then(|b| b.get("angularCompilerOptions"))
                .and_then(JsonValue::as_object)
        });

    let extends_paths: Vec<&str> = match config.get("extends") {
        Some(JsonValue::String(s)) => vec![s.as_str()],
        Some(JsonValue::Array(arr)) => arr.iter().filter_map(JsonValue::as_str).collect(),
        _ => Vec::new(),
    };

    let mut merged = JsonMap::new();
    for ext_spec in extends_paths {
        let Some(ext_path) = resolve_extended_config_path(config_file, ext_spec, fs) else {
            continue;
        };
        if let Some(cache) = extended_config_cache
            && let Some(cached_ext) = cache.entries.lock().unwrap().get(&ext_path).cloned()
        {
            for (k, v) in cached_ext {
                merged.insert(k, v);
            }
            continue;
        }
        let Ok(ext_text) = fs.read_file(&ext_path) else {
            continue;
        };
        let Ok(ext_json) = parse_jsonc(&ext_text) else {
            continue;
        };
        let inherited = read_angular_compiler_options_map(
            &ext_path,
            &ext_json,
            fs,
            visited,
            extended_config_cache,
            true,
        );
        // Shallow top-level key merge from base -> leaf (matching `{...prevOptions, ...options}` in `perform_compile.ts`!).
        for (k, v) in inherited {
            merged.insert(k, v);
        }
    }

    if let Some(own) = own_ng_opts {
        for (k, v) in own {
            merged.insert(k.clone(), v.clone());
        }
    }

    if is_extended_file && let Some(cache) = extended_config_cache {
        cache
            .entries
            .lock()
            .unwrap()
            .insert(config_file.clone(), merged.clone());
    }

    visited.remove(config_file);
    merged
}

/// Resolves an `"extends"` specifier relative to `config_file` (handling `./...`, `/...`, missing
/// `.json` extension, directory `tsconfig.json`, and `node_modules` packages).
///
/// Mirrors `getExtendedConfigPath` in `@angular/compiler-cli/src/perform_compile.ts`.
fn resolve_extended_config_path(
    config_file: &AbsoluteFsPath,
    extends_value: &str,
    fs: &dyn FileSystem,
) -> Option<AbsoluteFsPath> {
    let config_dir = fs.dirname_str(config_file.as_str());
    let is_relative_or_rooted =
        extends_value.starts_with('.') || fs.is_rooted(extends_value);

    if is_relative_or_rooted {
        for candidate in [extends_value.to_owned(), format!("{extends_value}.json")] {
            let resolved = fs.resolve(&[&config_dir, &candidate]);
            if fs.exists(&resolved)
                && let Ok(st) = fs.stat(&resolved)
            {
                if st.is_file() {
                    return Some(resolved);
                }
                if st.is_directory() {
                    let dir_tsconfig = AbsoluteFsPath::new_unchecked(
                        fs.join_str(resolved.as_str(), &["tsconfig.json"]),
                    );
                    if fs.exists(&dir_tsconfig)
                        && fs.stat(&dir_tsconfig).is_ok_and(|s| s.is_file())
                    {
                        return Some(dir_tsconfig);
                    }
                }
            }
        }
        return None;
    }

    // Bare package specifier: walk ancestor `node_modules` directories from `config_dir` up to root.
    let mut current_dir = fs.resolve(&[&config_dir]);
    loop {
        let nm_dir = fs.join_str(current_dir.as_str(), &["node_modules"]);
        for candidate in [extends_value.to_owned(), format!("{extends_value}.json")] {
            let target = fs.resolve(&[&nm_dir, &candidate]);
            if fs.exists(&target)
                && let Ok(st) = fs.stat(&target)
            {
                if st.is_file() {
                    return Some(target);
                }
                if st.is_directory() {
                    // Check `package.json` `"tsconfig"` or `"main"`, then fallback to `tsconfig.json`.
                    let pkg_json_path = AbsoluteFsPath::new_unchecked(
                        fs.join_str(target.as_str(), &["package.json"]),
                    );
                    if fs.exists(&pkg_json_path)
                        && let Ok(pkg_text) = fs.read_file(&pkg_json_path)
                        && let Ok(pkg_val) = parse_jsonc(&pkg_text)
                    {
                        for field in ["tsconfig", "main"] {
                            if let Some(rel_entry) = pkg_val.get(field).and_then(JsonValue::as_str)
                            {
                                let entry_path = fs.resolve(&[target.as_str(), rel_entry]);
                                if fs.exists(&entry_path)
                                    && fs.stat(&entry_path).is_ok_and(|s| s.is_file())
                                {
                                    return Some(entry_path);
                                }
                            }
                        }
                    }
                    let fallback = AbsoluteFsPath::new_unchecked(
                        fs.join_str(target.as_str(), &["tsconfig.json"]),
                    );
                    if fs.exists(&fallback) && fs.stat(&fallback).is_ok_and(|s| s.is_file()) {
                        return Some(fallback);
                    }
                }
            }
        }

        if fs.is_root(&current_dir) {
            break;
        }
        let parent = fs.resolve(&[&fs.dirname_str(current_dir.as_str())]);
        if parent == current_dir {
            break;
        }
        current_dir = parent;
    }

    None
}

/// Deserializes all standard `"angularCompilerOptions"` JSON keys into [`NgCompilerOptions`] (and
/// mirrors any TypeScript compiler option keys into `ts_options` to match Angular's flat
/// `{...config.options, ...angularCompilerOptions}` merge!).
fn apply_angular_compiler_options_json(
    map: &JsonMap<String, JsonValue>,
    opts: &mut NgCompilerOptions,
    ts_opts: &mut CompilerOptions,
    flags_meta: &mut ExtraEmitFlagsConfig,
    errors: &mut Vec<NgDiagnostic>,
    base_path: &AbsoluteFsPath,
    fs: &dyn FileSystem,
) {
    let bool_to_tristate = |b: bool| if b { Tristate::True } else { Tristate::False };

    for (key, value) in map {
        match key.as_str() {
            "compilationMode" => {
                if let Some(mode_str) = value.as_str() {
                    match mode_str.trim() {
                        "full" => opts.compilation_mode = CompilationMode::Full,
                        "partial" => opts.compilation_mode = CompilationMode::Partial,
                        "experimental-local" | "local" => {
                            opts.compilation_mode = CompilationMode::Local;
                        }
                        _ => {}
                    }
                }
            }
            "annotationsAs" => {
                if let Some(s) = value.as_str() {
                    opts.annotations_as = Some(s.to_owned());
                }
            }
            "annotateForClosureCompiler" => {
                if let Some(b) = value.as_bool() {
                    opts.annotate_for_closure_compiler = b;
                }
            }
            "flatModuleOutFile" => {
                if value.is_null() {
                    opts.flat_module_out_file = None;
                } else if let Some(s) = value.as_str() {
                    opts.flat_module_out_file = (!s.is_empty()).then(|| s.to_owned());
                }
            }
            "flatModuleId" => {
                if value.is_null() {
                    opts.flat_module_id = None;
                } else if let Some(s) = value.as_str() {
                    opts.flat_module_id = (!s.is_empty()).then(|| s.to_owned());
                }
            }
            "flatModulePrivateSymbolPrefix" => {
                if let Some(s) = value.as_str() {
                    opts.flat_module_private_symbol_prefix = Some(s.to_owned());
                }
            }
            "generateDeepReexports" => {
                if let Some(b) = value.as_bool() {
                    opts.generate_deep_reexports = b;
                }
            }
            "_useHostForImportGeneration" => {
                if let Some(b) = value.as_bool() {
                    opts.use_host_for_import_generation = b;
                }
            }
            "_useHostForImportAndAliasGeneration" => {
                if let Some(b) = value.as_bool() {
                    opts.use_host_for_import_and_alias_generation = b;
                }
            }
            "generateExtraImportsInLocalMode" | "_generateExtraImportsInLocalMode" => {
                if let Some(b) = value.as_bool() {
                    opts.generate_extra_imports_in_local_mode = b;
                }
            }
            "onlyPublishPublicTypingsForNgModules" => {
                if let Some(b) = value.as_bool() {
                    opts.only_publish_public_typings_for_ng_modules = b;
                }
            }
            "supportTestBed" => {
                if let Some(b) = value.as_bool() {
                    opts.support_test_bed = b;
                }
            }
            "supportJitMode" => {
                if let Some(b) = value.as_bool() {
                    opts.support_jit_mode = b;
                }
            }
            "enableHmr" | "_enableHmr" => {
                if let Some(b) = value.as_bool() {
                    opts.enable_hmr = b;
                }
            }
            "compileNonExportedClasses" => {
                if let Some(b) = value.as_bool() {
                    opts.compile_non_exported_classes = b;
                }
            }
            "cycleHandlingStrategy" => {
                if let Some(s) = value.as_str() {
                    opts.cycle_handling_strategy = match s {
                        "error" => Some(CycleHandlingStrategy::Error),
                        "useRemoteScoping" => Some(CycleHandlingStrategy::UseRemoteScoping),
                        _ => None,
                    };
                }
            }
            "strictTemplates" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_templates = b;
                    opts.strict_templates_explicit = Some(b);
                }
            }
            "fullTemplateTypeCheck" => {
                if let Some(b) = value.as_bool() {
                    opts.full_template_type_check = b;
                }
            }
            "strictInjectionParameters" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_injection_parameters = b;
                }
            }
            "strictStandalone" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_standalone = b;
                }
            }
            "strictNullInputTypes" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_null_input_types = Some(b);
                }
            }
            "strictAttributeTypes" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_attribute_types = Some(b);
                }
            }
            "strictSafeNavigationTypes" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_safe_navigation_types = Some(b);
                }
            }
            "strictDomLocalRefTypes" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_dom_local_ref_types = Some(b);
                }
            }
            "strictOutputEventTypes" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_output_event_types = Some(b);
                }
            }
            "strictDomEventTypes" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_dom_event_types = Some(b);
                }
            }
            "strictContextGenerics" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_context_generics = Some(b);
                }
            }
            "strictLiteralTypes" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_literal_types = Some(b);
                }
            }
            "strictInputTypes" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_input_types = Some(b);
                }
            }
            "strictInputAccessModifiers" => {
                if let Some(b) = value.as_bool() {
                    opts.strict_input_access_modifiers = b;
                }
            }
            "typeCheckHostBindings" => {
                if let Some(b) = value.as_bool() {
                    opts.type_check_host_bindings = Some(b);
                }
            }
            "preserveWhitespaces" => {
                if let Some(b) = value.as_bool() {
                    opts.preserve_whitespaces = b;
                }
            }
            "enableBlockSyntax" | "_enableBlockSyntax" => {
                if let Some(b) = value.as_bool() {
                    opts.enable_block_syntax = b;
                }
            }
            "enableLetSyntax" | "_enableLetSyntax" => {
                if let Some(b) = value.as_bool() {
                    opts.enable_let_syntax = b;
                }
            }
            "implicitStandaloneValue" | "_implicitStandaloneValue" => {
                if let Some(b) = value.as_bool() {
                    opts.implicit_standalone_value = Some(b);
                }
            }
            "forbidOrphanRendering" | "forbidOrphanComponents" => {
                if let Some(b) = value.as_bool() {
                    opts.forbid_orphan_rendering = b;
                }
            }
            "externalRuntimeStyles" => {
                if let Some(b) = value.as_bool() {
                    opts.external_runtime_styles = b;
                }
            }
            "stripStyles" => {
                if let Some(b) = value.as_bool() {
                    opts.strip_styles = b;
                }
            }
            "legacyOptionalChaining" => {
                if let Some(b) = value.as_bool() {
                    opts.legacy_optional_chaining = b;
                }
            }
            "enableCssVarNamespacing" => {
                if let Some(b) = value.as_bool() {
                    opts.enable_css_var_namespacing = Some(b);
                }
            }
            "enableTemplateSourceLocations" => {
                if let Some(b) = value.as_bool() {
                    opts.enable_template_source_locations = b;
                }
            }
            "enableTemplateTypeChecker" | "_enableTemplateTypeChecker" => {
                if let Some(b) = value.as_bool() {
                    opts.enable_template_type_checker = b;
                }
            }
            "_experimentalAllowEmitDeclarationOnly" => {
                if let Some(b) = value.as_bool() {
                    opts.experimental_allow_emit_declaration_only = b;
                }
            }
            "enableI18nLegacyMessageIdFormat" => {
                if let Some(b) = value.as_bool() {
                    opts.enable_i18n_legacy_message_id_format = b;
                }
            }
            "i18nUseExternalIds" => {
                if let Some(b) = value.as_bool() {
                    opts.i18n_use_external_ids = b;
                }
            }
            "i18nInLocale" | "locale" => {
                if let Some(s) = value.as_str() {
                    opts.i18n_in_locale = Some(s.to_owned());
                }
            }
            "i18nInFormat" | "i18nFormatIn" => {
                if let Some(s) = value.as_str() {
                    opts.i18n_in_format = Some(s.to_owned());
                }
            }
            "i18nInFile" => {
                if let Some(s) = value.as_str() {
                    opts.i18n_in_file = Some(s.to_owned());
                }
            }
            "i18nInMissingTranslations" | "i18nInMissingDependencies" => {
                if let Some(s) = value.as_str() {
                    opts.i18n_in_missing_dependencies = parse_i18n_translation_action(s);
                }
            }
            "i18nOutLocale" => {
                if let Some(s) = value.as_str() {
                    opts.i18n_out_locale = Some(s.to_owned());
                }
            }
            "i18nOutFormat" => {
                if let Some(s) = value.as_str() {
                    opts.i18n_out_format = Some(s.to_owned());
                }
            }
            "i18nOutFile" => {
                if let Some(s) = value.as_str() {
                    opts.i18n_out_file = Some(s.to_owned());
                }
            }
            "i18nNormalizeLineEndingsInICUs" | "i18nNormalizeLineEndingsInIcus" => {
                if let Some(b) = value.as_bool() {
                    opts.i18n_normalize_line_endings_in_icus = b;
                }
            }
            "i18nPreserveSignificantWhitespace" | "i18nPreserveWhitespaceForLegacyExtraction" => {
                if let Some(b) = value.as_bool() {
                    opts.i18n_preserve_significant_whitespace = b;
                }
            }
            "extendedDiagnostics" => {
                if let Some(ext_obj) = value.as_object() {
                    opts.extended_diagnostics =
                        Some(parse_extended_diagnostics_config(ext_obj, errors));
                }
            }
            "disableTypeScriptVersionCheck" => {
                if let Some(b) = value.as_bool() {
                    opts.disable_type_script_version_check = b;
                }
            }
            "tracePerformance" => {
                if let Some(s) = value.as_str() {
                    opts.trace_performance = Some(s.to_owned());
                }
            }
            "_angularCoreVersion" => {
                if let Some(s) = value.as_str() {
                    opts.angular_core_version = Some(s.to_owned());
                }
            }
            "debug" => {
                if let Some(b) = value.as_bool() {
                    opts.debug = Some(b);
                }
            }
            "isCore" | "_isCore" | "_isAngularCoreCompilation" => {
                if let Some(b) = value.as_bool() {
                    opts.is_core = Some(b);
                }
            }
            "usePoisonedData" | "_compilePoisonedComponents" => {
                if let Some(b) = value.as_bool() {
                    opts.use_poisoned_data = b;
                }
            }
            "skipMetadataEmit" => {
                if let Some(b) = value.as_bool() {
                    flags_meta.skip_metadata_emit = b;
                }
            }
            "skipTemplateCodegen" => {
                if let Some(b) = value.as_bool() {
                    flags_meta.skip_template_codegen = b;
                }
            }
            // Mirror TS compiler options placed inside `angularCompilerOptions` (`{...config.options, ...angularCompilerOptions}`)
            "noImplicitAny" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.no_implicit_any = bool_to_tristate(b);
                }
            }
            "strictNullChecks" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.strict_null_checks = bool_to_tristate(b);
                }
            }
            "strict" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.strict = bool_to_tristate(b);
                }
            }
            "noImplicitReturns" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.no_implicit_returns = bool_to_tristate(b);
                }
            }
            "noFallthroughCasesInSwitch" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.no_fallthrough_cases_in_switch = bool_to_tristate(b);
                }
            }
            "declaration" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.declaration = bool_to_tristate(b);
                }
            }
            "emitDeclarationOnly" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.emit_declaration_only = bool_to_tristate(b);
                }
            }
            "sourceMap" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.source_map = bool_to_tristate(b);
                }
            }
            "inlineSources" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.inline_sources = bool_to_tristate(b);
                }
            }
            "inlineSourceMap" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.inline_source_map = bool_to_tristate(b);
                }
            }
            "importHelpers" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.import_helpers = bool_to_tristate(b);
                }
            }
            "experimentalDecorators" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.experimental_decorators = bool_to_tristate(b);
                }
            }
            "emitDecoratorMetadata" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.emit_decorator_metadata = bool_to_tristate(b);
                }
            }
            "useDefineForClassFields" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.use_define_for_class_fields = bool_to_tristate(b);
                }
            }
            "preserveSymlinks" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.preserve_symlinks = bool_to_tristate(b);
                }
            }
            "skipLibCheck" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.skip_lib_check = bool_to_tristate(b);
                }
            }
            "noEmit" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.no_emit = bool_to_tristate(b);
                }
            }
            "diagnostics" => {
                if let Some(b) = value.as_bool() {
                    ts_opts.diagnostics = bool_to_tristate(b);
                }
            }
            "rootDir" => {
                if let Some(s) = value.as_str() {
                    ts_opts.root_dir = fs.resolve(&[base_path.as_str(), s]).into_string();
                }
            }
            "outDir" => {
                if let Some(s) = value.as_str() {
                    ts_opts.out_dir = fs.resolve(&[base_path.as_str(), s]).into_string();
                }
            }
            "rootDirs" => {
                if let Some(arr) = value.as_array() {
                    ts_opts.root_dirs = Some(
                        arr.iter()
                            .filter_map(JsonValue::as_str)
                            .map(|s| fs.resolve(&[base_path.as_str(), s]).into_string())
                            .collect(),
                    );
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn parse_i18n_translation_action(value: &str) -> Option<I18nTranslationAction> {
    match value.trim().to_ascii_lowercase().as_str() {
        "error" => Some(I18nTranslationAction::Error),
        "warning" => Some(I18nTranslationAction::Warning),
        "ignore" => Some(I18nTranslationAction::Ignore),
        _ => None,
    }
}

fn parse_extended_diagnostics_config(
    ext_obj: &JsonMap<String, JsonValue>,
    errors: &mut Vec<NgDiagnostic>,
) -> ExtendedDiagnosticsConfig {
    let mut default_category = DiagnosticCategoryLabel::Warning;
    if let Some(def_val) = ext_obj.get("defaultCategory")
        && let Some(s) = def_val.as_str()
    {
        if let Some(cat) = DiagnosticCategoryLabel::parse(s) {
            default_category = cat;
        } else {
            errors.push(create_ng_config_diagnostic(
                ErrorCode::ConfigExtendedDiagnosticsUnknownCategoryLabel,
                format!(
                    "Category '{s}' is not supported. Must be one of: warning, error, suppress"
                ),
            ));
        }
    }

    let mut checks = ExtendedDiagnosticsChecks::default();
    if let Some(checks_obj) = ext_obj.get("checks").and_then(JsonValue::as_object) {
        for (check_name, label_val) in checks_obj {
            let Some(label_str) = label_val.as_str() else {
                continue;
            };
            let Some(label) = DiagnosticCategoryLabel::parse(label_str) else {
                errors.push(create_ng_config_diagnostic(
                    ErrorCode::ConfigExtendedDiagnosticsUnknownCategoryLabel,
                    format!(
                        "Category '{label_str}' for extended diagnostic '{check_name}' is not supported. Must be one of: warning, error, suppress"
                    ),
                ));
                continue;
            };

            if let Ok(known) = ExtendedTemplateDiagnosticName::from_str(check_name) {
                assign_extended_check(&mut checks, known, label);
            } else {
                checks.extra.insert(check_name.clone(), label);
                errors.push(create_ng_config_diagnostic(
                    ErrorCode::ConfigExtendedDiagnosticsUnknownCheck,
                    format!("Extended diagnostic check '{check_name}' does not exist."),
                ));
            }
        }
    }

    ExtendedDiagnosticsConfig {
        default_category,
        checks,
    }
}

fn assign_extended_check(
    checks: &mut ExtendedDiagnosticsChecks,
    name: ExtendedTemplateDiagnosticName,
    label: DiagnosticCategoryLabel,
) {
    match name {
        ExtendedTemplateDiagnosticName::InvalidBananaInBox => {
            checks.invalid_banana_in_box = Some(label);
        }
        ExtendedTemplateDiagnosticName::NullishCoalescingNotNullable => {
            checks.nullish_coalescing_not_nullable = Some(label);
        }
        ExtendedTemplateDiagnosticName::OptionalChainNotNullable => {
            checks.optional_chain_not_nullable = Some(label);
        }
        ExtendedTemplateDiagnosticName::MissingControlFlowDirective => {
            checks.missing_control_flow_directive = Some(label);
        }
        ExtendedTemplateDiagnosticName::MissingStructuralDirective => {
            checks.missing_structural_directive = Some(label);
        }
        ExtendedTemplateDiagnosticName::MissingNgForOfLet => {
            checks.missing_ng_for_of_let = Some(label);
        }
        ExtendedTemplateDiagnosticName::TextAttributeNotBinding => {
            checks.text_attribute_not_binding = Some(label);
        }
        ExtendedTemplateDiagnosticName::SuffixNotSupported => {
            checks.suffix_not_supported = Some(label);
        }
        ExtendedTemplateDiagnosticName::InterpolatedSignalNotInvoked => {
            checks.interpolated_signal_not_invoked = Some(label);
        }
        ExtendedTemplateDiagnosticName::UninvokedFunctionInEventBinding => {
            checks.uninvoked_function_in_event_binding = Some(label);
        }
        ExtendedTemplateDiagnosticName::UnusedLetDeclaration => {
            checks.unused_let_declaration = Some(label);
        }
        ExtendedTemplateDiagnosticName::SkipHydrationNotStatic => {
            checks.skip_hydration_not_static = Some(label);
        }
        ExtendedTemplateDiagnosticName::UninvokedTrackFunction => {
            checks.uninvoked_track_function = Some(label);
        }
        ExtendedTemplateDiagnosticName::UnusedStandaloneImports => {
            checks.unused_standalone_imports = Some(label);
        }
        ExtendedTemplateDiagnosticName::ControlFlowPreventingContentProjection => {
            checks.control_flow_preventing_content_projection = Some(label);
        }
        ExtendedTemplateDiagnosticName::UnparenthesizedNullishCoalescing => {
            checks.unparenthesized_nullish_coalescing = Some(label);
        }
        ExtendedTemplateDiagnosticName::UninvokedFunctionInTextInterpolation => {
            checks.uninvoked_function_in_text_interpolation = Some(label);
        }
        ExtendedTemplateDiagnosticName::DeferTriggerMisconfiguration => {
            checks.defer_trigger_misconfiguration = Some(label);
        }
        ExtendedTemplateDiagnosticName::NumericCssPropertyRequiresUnit => {
            checks.numeric_css_property_requires_unit = Some(label);
        }
    }
}

/// Overlays non-default values from `existing` onto `target` so CLI / programmatic overrides take
/// precedence without wiping out unrelated `tsconfig.json` `angularCompilerOptions`.
fn overlay_existing_ng_options(target: &mut NgCompilerOptions, existing: &NgCompilerOptions) {
    let defaults = NgCompilerOptions::default();

    if existing.compilation_mode != defaults.compilation_mode {
        target.compilation_mode = existing.compilation_mode;
    }
    if existing.annotations_as.is_some() {
        target.annotations_as.clone_from(&existing.annotations_as);
    }
    if existing.annotate_for_closure_compiler != defaults.annotate_for_closure_compiler {
        target.annotate_for_closure_compiler = existing.annotate_for_closure_compiler;
    }
    if existing.flat_module_out_file.is_some() {
        target
            .flat_module_out_file
            .clone_from(&existing.flat_module_out_file);
    }
    if existing.flat_module_id.is_some() {
        target.flat_module_id.clone_from(&existing.flat_module_id);
    }
    if existing.workspace_root.is_some() {
        target.workspace_root.clone_from(&existing.workspace_root);
    }
    if existing.generate_extra_imports_in_local_mode
        != defaults.generate_extra_imports_in_local_mode
    {
        target.generate_extra_imports_in_local_mode =
            existing.generate_extra_imports_in_local_mode;
    }
    if existing.only_publish_public_typings_for_ng_modules
        != defaults.only_publish_public_typings_for_ng_modules
    {
        target.only_publish_public_typings_for_ng_modules =
            existing.only_publish_public_typings_for_ng_modules;
    }
    if existing.support_test_bed != defaults.support_test_bed {
        target.support_test_bed = existing.support_test_bed;
    }
    if existing.support_jit_mode != defaults.support_jit_mode {
        target.support_jit_mode = existing.support_jit_mode;
    }
    if existing.enable_hmr != defaults.enable_hmr {
        target.enable_hmr = existing.enable_hmr;
    }
    if existing.compile_non_exported_classes != defaults.compile_non_exported_classes {
        target.compile_non_exported_classes = existing.compile_non_exported_classes;
    }
    if existing.cycle_handling_strategy.is_some() {
        target.cycle_handling_strategy = existing.cycle_handling_strategy;
    }
    if existing.strict_templates != defaults.strict_templates {
        target.strict_templates = existing.strict_templates;
    }
    if existing.full_template_type_check != defaults.full_template_type_check {
        target.full_template_type_check = existing.full_template_type_check;
    }
    if existing.strict_injection_parameters != defaults.strict_injection_parameters {
        target.strict_injection_parameters = existing.strict_injection_parameters;
    }
    if existing.strict_standalone != defaults.strict_standalone {
        target.strict_standalone = existing.strict_standalone;
    }
    if existing.strict_null_input_types.is_some() {
        target.strict_null_input_types = existing.strict_null_input_types;
    }
    if existing.strict_attribute_types.is_some() {
        target.strict_attribute_types = existing.strict_attribute_types;
    }
    if existing.strict_safe_navigation_types.is_some() {
        target.strict_safe_navigation_types = existing.strict_safe_navigation_types;
    }
    if existing.strict_dom_local_ref_types.is_some() {
        target.strict_dom_local_ref_types = existing.strict_dom_local_ref_types;
    }
    if existing.strict_output_event_types.is_some() {
        target.strict_output_event_types = existing.strict_output_event_types;
    }
    if existing.strict_dom_event_types.is_some() {
        target.strict_dom_event_types = existing.strict_dom_event_types;
    }
    if existing.strict_context_generics.is_some() {
        target.strict_context_generics = existing.strict_context_generics;
    }
    if existing.strict_literal_types.is_some() {
        target.strict_literal_types = existing.strict_literal_types;
    }
    if existing.strict_input_types.is_some() {
        target.strict_input_types = existing.strict_input_types;
    }
    if existing.strict_input_access_modifiers != defaults.strict_input_access_modifiers {
        target.strict_input_access_modifiers = existing.strict_input_access_modifiers;
    }
    if existing.type_check_host_bindings.is_some() {
        target.type_check_host_bindings = existing.type_check_host_bindings;
    }
    if existing.preserve_whitespaces != defaults.preserve_whitespaces {
        target.preserve_whitespaces = existing.preserve_whitespaces;
    }
    if existing.enable_block_syntax != defaults.enable_block_syntax {
        target.enable_block_syntax = existing.enable_block_syntax;
    }
    if existing.enable_let_syntax != defaults.enable_let_syntax {
        target.enable_let_syntax = existing.enable_let_syntax;
    }
    if existing.implicit_standalone_value.is_some() {
        target.implicit_standalone_value = existing.implicit_standalone_value;
    }
    if existing.forbid_orphan_rendering != defaults.forbid_orphan_rendering {
        target.forbid_orphan_rendering = existing.forbid_orphan_rendering;
    }
    if existing.external_runtime_styles != defaults.external_runtime_styles {
        target.external_runtime_styles = existing.external_runtime_styles;
    }
    if existing.strip_styles != defaults.strip_styles {
        target.strip_styles = existing.strip_styles;
    }
    if existing.legacy_optional_chaining != defaults.legacy_optional_chaining {
        target.legacy_optional_chaining = existing.legacy_optional_chaining;
    }
    if existing.enable_css_var_namespacing.is_some() {
        target.enable_css_var_namespacing = existing.enable_css_var_namespacing;
    }
    if existing.enable_template_source_locations != defaults.enable_template_source_locations {
        target.enable_template_source_locations = existing.enable_template_source_locations;
    }
    if existing.enable_template_type_checker != defaults.enable_template_type_checker {
        target.enable_template_type_checker = existing.enable_template_type_checker;
    }
    if existing.enable_i18n_legacy_message_id_format
        != defaults.enable_i18n_legacy_message_id_format
    {
        target.enable_i18n_legacy_message_id_format =
            existing.enable_i18n_legacy_message_id_format;
    }
    if existing.i18n_use_external_ids != defaults.i18n_use_external_ids {
        target.i18n_use_external_ids = existing.i18n_use_external_ids;
    }
    if existing.i18n_in_locale.is_some() {
        target.i18n_in_locale.clone_from(&existing.i18n_in_locale);
    }
    if existing.i18n_in_format.is_some() {
        target.i18n_in_format.clone_from(&existing.i18n_in_format);
    }
    if existing.i18n_in_file.is_some() {
        target.i18n_in_file.clone_from(&existing.i18n_in_file);
    }
    if existing.i18n_in_missing_dependencies.is_some() {
        target.i18n_in_missing_dependencies = existing.i18n_in_missing_dependencies;
    }
    if existing.i18n_out_locale.is_some() {
        target.i18n_out_locale.clone_from(&existing.i18n_out_locale);
    }
    if existing.i18n_out_format.is_some() {
        target.i18n_out_format.clone_from(&existing.i18n_out_format);
    }
    if existing.i18n_out_file.is_some() {
        target.i18n_out_file.clone_from(&existing.i18n_out_file);
    }
    if existing.i18n_normalize_line_endings_in_icus
        != defaults.i18n_normalize_line_endings_in_icus
    {
        target.i18n_normalize_line_endings_in_icus = existing.i18n_normalize_line_endings_in_icus;
    }
    if existing.i18n_preserve_significant_whitespace
        != defaults.i18n_preserve_significant_whitespace
    {
        target.i18n_preserve_significant_whitespace =
            existing.i18n_preserve_significant_whitespace;
    }
    if existing.extended_diagnostics.is_some() {
        target
            .extended_diagnostics
            .clone_from(&existing.extended_diagnostics);
    }
    if existing.disable_type_script_version_check != defaults.disable_type_script_version_check {
        target.disable_type_script_version_check = existing.disable_type_script_version_check;
    }
    if existing.trace_performance.is_some() {
        target
            .trace_performance
            .clone_from(&existing.trace_performance);
    }
    if existing.angular_core_version.is_some() {
        target
            .angular_core_version
            .clone_from(&existing.angular_core_version);
    }
    if existing.debug.is_some() {
        target.debug = existing.debug;
    }
    if existing.generate_deep_reexports != defaults.generate_deep_reexports {
        target.generate_deep_reexports = existing.generate_deep_reexports;
    }
    if existing.use_host_for_import_generation != defaults.use_host_for_import_generation {
        target.use_host_for_import_generation = existing.use_host_for_import_generation;
    }
    if existing.use_host_for_import_and_alias_generation
        != defaults.use_host_for_import_and_alias_generation
    {
        target.use_host_for_import_and_alias_generation =
            existing.use_host_for_import_and_alias_generation;
    }
    if existing.experimental_allow_emit_declaration_only
        != defaults.experimental_allow_emit_declaration_only
    {
        target.experimental_allow_emit_declaration_only =
            existing.experimental_allow_emit_declaration_only;
    }
    if existing.is_core.is_some() {
        target.is_core = existing.is_core;
    }
    if existing.use_poisoned_data != defaults.use_poisoned_data {
        target.use_poisoned_data = existing.use_poisoned_data;
    }
}

// ============================================================================
// JSONC (JSON with Comments & Trailing Commas) Parser
// ============================================================================

/// Strips `//` line comments, `/* ... */` block comments, UTF-8 BOM, and trailing commas outside
/// string literals, then parses via `serde_json`.
pub(crate) fn parse_jsonc(input: &str) -> Result<JsonValue, String> {
    let stripped = strip_jsonc_comments_and_trailing_commas(input);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return Ok(JsonValue::Object(JsonMap::new()));
    }
    serde_json::from_str(trimmed).map_err(|e| e.to_string())
}

fn strip_jsonc_comments_and_trailing_commas(input: &str) -> String {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut pass1 = Vec::with_capacity(len);
    let mut i = 0;

    // Pass 1: Strip `//` and `/* ... */` comments while preserving strings verbatim.
    while i < len {
        match bytes[i] {
            b'"' => {
                pass1.push(b'"');
                i += 1;
                while i < len {
                    let b = bytes[i];
                    pass1.push(b);
                    i += 1;
                    if b == b'\\' && i < len {
                        pass1.push(bytes[i]);
                        i += 1;
                    } else if b == b'"' {
                        break;
                    }
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                i += 2;
                while i < len {
                    if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    if bytes[i] == b'\n' {
                        pass1.push(b'\n');
                    }
                    i += 1;
                }
            }
            b => {
                pass1.push(b);
                i += 1;
            }
        }
    }

    // Pass 2: Remove trailing commas `,` followed only by whitespace and `}` or `]`.
    let mut out = Vec::with_capacity(pass1.len());
    let mut j = 0;
    let p_len = pass1.len();
    while j < p_len {
        match pass1[j] {
            b'"' => {
                out.push(b'"');
                j += 1;
                while j < p_len {
                    let b = pass1[j];
                    out.push(b);
                    j += 1;
                    if b == b'\\' && j < p_len {
                        out.push(pass1[j]);
                        j += 1;
                    } else if b == b'"' {
                        break;
                    }
                }
            }
            b',' => {
                let mut k = j + 1;
                while k < p_len && pass1[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k < p_len && (pass1[k] == b'}' || pass1[k] == b']') {
                    // Skip trailing comma!
                    j += 1;
                } else {
                    out.push(b',');
                    j += 1;
                }
            }
            b => {
                out.push(b);
                j += 1;
            }
        }
    }

    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

// ============================================================================
// Diagnostic Formatting & Exit Codes (`format_diagnostics`, `exit_code_from_result`)
// ============================================================================

/// Creates a message-level Angular CLI [`NgDiagnostic`] (`category = Message, code = DEFAULT_ERROR_CODE`).
///
/// Mirrors `createMessageDiagnostic` in `@angular/compiler-cli/src/transformers/util.ts`.
pub fn create_message_diagnostic(message: impl Into<String>) -> NgDiagnostic {
    create_cli_diagnostic(NgDiagnosticCategory::Message, DEFAULT_ERROR_CODE, message)
}

pub(crate) fn create_cli_diagnostic(
    category: NgDiagnosticCategory,
    code: i32,
    message: impl Into<String>,
) -> NgDiagnostic {
    NgDiagnostic {
        category,
        code,
        file: None,
        file_name: None,
        start: None,
        length: None,
        message_text: NgDiagnosticMessageText::Flat(message.into()),
        related_information: Vec::new(),
        source: SOURCE,
        reports_unnecessary: false,
        reports_deprecated: false,
    }
}

fn create_ng_config_diagnostic(code: ErrorCode, message: impl Into<String>) -> NgDiagnostic {
    NgDiagnostic {
        category: NgDiagnosticCategory::Error,
        code: ng_error_code(code),
        file: None,
        file_name: None,
        start: None,
        length: None,
        message_text: NgDiagnosticMessageText::Flat(message.into()),
        related_information: Vec::new(),
        source: "ngtsc",
        reports_unnecessary: false,
        reports_deprecated: false,
    }
}

/// Computes process exit code from compilation diagnostics:
/// - `0` if there are no error-category diagnostics
/// - `2` if any error has `source == "angular"` and `code == UNKNOWN_ERROR_CODE` (`500`)
/// - `1` otherwise (compile / type-check / configuration errors)
///
/// Mirrors `exitCodeFromResult` in `@angular/compiler-cli/src/perform_compile.ts`.
pub fn exit_code_from_result(diags: &[NgDiagnostic]) -> i32 {
    if diags.iter().all(|d| d.category != NgDiagnosticCategory::Error) {
        return 0;
    }
    if diags
        .iter()
        .any(|d| d.source == SOURCE && d.code == UNKNOWN_ERROR_CODE)
    {
        2
    } else {
        1
    }
}

/// Formats [`NgDiagnostic`]s with `file:line:col`, category (`error` / `warning` / `message`),
/// `NGXXXX` / `TSXXXX` error codes (via [`replace_ts_with_ng_in_errors`]), nested message chains,
/// source code line + `~~~` underline snippet, and related information!
///
/// Mirrors `formatDiagnostics` in `@angular/compiler-cli/src/perform_compile.ts`.
pub fn format_diagnostics(diags: &[NgDiagnostic], use_colors: bool) -> String {
    format_diagnostics_with_base_path(diags, use_colors, None)
}

/// Variant of [`format_diagnostics`] relativizing displayed file paths against `base_path` when
/// provided.
pub fn format_diagnostics_with_base_path(
    diags: &[NgDiagnostic],
    use_colors: bool,
    base_path: Option<&str>,
) -> String {
    if diags.is_empty() {
        return String::new();
    }

    let fs_opt = is_file_system_configured().then(get_file_system);
    let effective_base = base_path.map(str::to_owned).or_else(|| {
        fs_opt.as_ref().map(|fs| fs.pwd().into_string())
    });

    let mut out = String::new();
    for diag in diags {
        let single = format_single_diagnostic(
            diag,
            use_colors,
            effective_base.as_deref(),
            fs_opt.as_deref(),
        );
        if use_colors {
            out.push_str(&replace_ts_with_ng_in_errors(&single));
        } else {
            out.push_str(&single);
        }
    }
    out
}

fn format_single_diagnostic(
    diag: &NgDiagnostic,
    use_colors: bool,
    base_path: Option<&str>,
    fs: Option<&dyn FileSystem>,
) -> String {
    // Plain status message diagnostics (e.g. watch mode `"Compilation complete..."`)
    if diag.category == NgDiagnosticCategory::Message
        && diag.file.is_none()
        && diag.file_name.is_none()
        && diag.code == DEFAULT_ERROR_CODE
    {
        return format!("{}\n", diag.flatten_message());
    }

    let mut buf = String::new();
    let source_info = resolve_diagnostic_source(diag.file, diag.file_name.as_deref(), fs);

    if let (Some((file_path, text, line_starts)), Some(start_pos)) = (&source_info, diag.start) {
        let display_path = relativize_display_path(file_path, base_path, fs);
        let clamped = start_pos.min(text.len() as u32);
        let (line_idx, col_offset) = position_to_line_and_byte_offset(clamped, line_starts);
        let line_1 = line_idx + 1;
        let col_1 = char_col_at_byte_offset(text, line_starts[line_idx] as usize, col_offset as usize) + 1;

        if use_colors {
            let _ = write!(
                buf,
                "\x1b[96m{display_path}\x1b[0m:\x1b[93m{line_1}\x1b[0m:\x1b[93m{col_1}\x1b[0m - "
            );
        } else {
            let _ = write!(buf, "{display_path}:{line_1}:{col_1} - ");
        }
    } else if let Some(raw_name) = diag
        .file
        .as_ref()
        .map(|f| f.file_name())
        .or(diag.file_name.as_deref())
    {
        let display_path = relativize_display_path(raw_name, base_path, fs);
        if use_colors {
            let _ = write!(buf, "\x1b[96m{display_path}\x1b[0m - ");
        } else {
            let _ = write!(buf, "{display_path} - ");
        }
    }

    // Category + Code
    let cat_str = diag.category.as_str();
    if use_colors {
        let cat_color = category_ansi_color(diag.category);
        // Format Angular codes as `TS-99XXXX` so `replace_ts_with_ng_in_errors` rewrites them to
        // `NGXXXX` 1:1 with `@angular/compiler-cli`!
        let raw_code_label = if diag.source == SOURCE && diag.code > 0 {
            format!("NG{}", diag.code)
        } else {
            format!("TS{}", diag.code)
        };
        let _ = write!(
            buf,
            "{cat_color}{cat_str}\x1b[0m\x1b[90m {raw_code_label}: \x1b[0m"
        );
    } else {
        let code_label = format_plain_code(diag.code, diag.source);
        let _ = write!(buf, "{cat_str} {code_label}: ");
    }

    // Message text + chain
    format_message_text_into(&diag.message_text, &mut buf);
    buf.push('\n');

    // Source line + `~~~` underline snippet
    if let (Some((_file_path, text, line_starts)), Some(start_pos)) = (&source_info, diag.start) {
        append_code_frame(
            &mut buf,
            text,
            line_starts,
            start_pos,
            diag.length.unwrap_or(1),
            diag.category,
            use_colors,
            "",
        );
    }

    // Related information entries
    for rel in &diag.related_information {
        format_related_info_into(&mut buf, rel, use_colors, base_path, fs);
    }

    buf
}

fn format_related_info_into(
    buf: &mut String,
    rel: &NgRelatedInformation,
    use_colors: bool,
    base_path: Option<&str>,
    fs: Option<&dyn FileSystem>,
) {
    let source_info = resolve_diagnostic_source(rel.file, rel.file_name.as_deref(), fs);
    buf.push('\n');
    if let Some((file_path, text, line_starts)) = &source_info {
        let display_path = relativize_display_path(file_path, base_path, fs);
        let clamped = rel.start.min(text.len() as u32);
        let (line_idx, col_offset) = position_to_line_and_byte_offset(clamped, line_starts);
        let line_1 = line_idx + 1;
        let col_1 = char_col_at_byte_offset(text, line_starts[line_idx] as usize, col_offset as usize) + 1;

        if use_colors {
            let _ = writeln!(
                buf,
                "  \x1b[96m{display_path}\x1b[0m:\x1b[93m{line_1}\x1b[0m:\x1b[93m{col_1}\x1b[0m"
            );
        } else {
            let _ = writeln!(buf, "  {display_path}:{line_1}:{col_1}: {}", rel.message_text);
        }

        append_code_frame(
            buf,
            text,
            line_starts,
            rel.start,
            rel.length.max(1),
            NgDiagnosticCategory::Message,
            use_colors,
            "    ",
        );

        if use_colors {
            let _ = writeln!(buf, "    {}", rel.message_text);
        }
    } else {
        let _ = writeln!(buf, "  {}", rel.message_text);
    }
}

fn append_code_frame(
    buf: &mut String,
    text: &str,
    line_starts: &[u32],
    start_pos: u32,
    span_len: u32,
    category: NgDiagnosticCategory,
    use_colors: bool,
    indent_prefix: &str,
) {
    if text.is_empty() || line_starts.is_empty() {
        return;
    }
    let clamped_start = (start_pos as usize).min(text.len());
    let (line_idx, col_byte_offset) =
        position_to_line_and_byte_offset(clamped_start as u32, line_starts);
    let line_start_byte = line_starts[line_idx] as usize;
    let line_end_byte = if line_idx + 1 < line_starts.len() {
        (line_starts[line_idx + 1] as usize).min(text.len())
    } else {
        text.len()
    };

    let raw_line = &text[line_start_byte..line_end_byte];
    let clean_line = raw_line.trim_end_matches(['\r', '\n']);

    let line_num_str = (line_idx + 1).to_string();
    let gutter_spaces = " ".repeat(line_num_str.len());

    // Build underline preserving tab stops on the source line
    let prefix_slice_end = (col_byte_offset as usize).min(clean_line.len());
    let prefix_slice = &clean_line[..prefix_slice_end];
    let mut underline_pad = String::with_capacity(prefix_slice.len());
    for ch in prefix_slice.chars() {
        if ch == '\t' {
            underline_pad.push('\t');
        } else {
            underline_pad.push(' ');
        }
    }

    let remaining_in_line = clean_line.len().saturating_sub(prefix_slice_end);
    let effective_byte_span = (span_len as usize).min(remaining_in_line.max(1)).max(1);
    let span_slice_end = (prefix_slice_end + effective_byte_span).min(clean_line.len());
    let tilde_count = if span_slice_end > prefix_slice_end {
        clean_line[prefix_slice_end..span_slice_end].chars().count().max(1)
    } else {
        1
    };
    let tildes = "~".repeat(tilde_count);

    buf.push('\n');
    if use_colors {
        let tilde_color = match category {
            NgDiagnosticCategory::Error => "\x1b[91m",
            NgDiagnosticCategory::Warning => "\x1b[93m",
            NgDiagnosticCategory::Suggestion | NgDiagnosticCategory::Message => "\x1b[96m",
        };
        let _ = writeln!(buf, "{indent_prefix}\x1b[7m{line_num_str}\x1b[0m {clean_line}");
        let _ = writeln!(
            buf,
            "{indent_prefix}\x1b[7m{gutter_spaces}\x1b[0m {underline_pad}{tilde_color}{tildes}\x1b[0m"
        );
    } else {
        let _ = writeln!(buf, "{indent_prefix}{line_num_str} {clean_line}");
        let _ = writeln!(
            buf,
            "{indent_prefix}{gutter_spaces} {underline_pad}{tildes}"
        );
    }
}

fn resolve_diagnostic_source(
    file: Option<P<tsrs_ast::SourceFile>>,
    file_name: Option<&str>,
    fs: Option<&dyn FileSystem>,
) -> Option<(String, String, Vec<u32>)> {
    if let Some(sf) = file {
        let text = sf.text().to_owned();
        let line_starts = sf.ecma_line_map().to_vec();
        return Some((sf.file_name().to_owned(), text, line_starts));
    }
    let name = file_name?;
    let fs = fs?;
    let abs = fs.resolve(&[name]);
    let text = fs.read_file(&abs).ok()?;
    let line_starts = compute_ecma_line_starts(&text);
    Some((name.to_owned(), text, line_starts))
}

fn relativize_display_path(
    file_path: &str,
    base_path: Option<&str>,
    fs: Option<&dyn FileSystem>,
) -> String {
    let normalized = file_path.replace('\\', "/");
    if let (Some(base), Some(fs_ref)) = (base_path, fs) {
        let rel = fs_ref.relative_str(base, &normalized);
        let rel_str = rel.as_str().replace('\\', "/");
        if !rel_str.is_empty() && !rel_str.starts_with("../..") {
            return rel_str;
        }
    }
    normalized
}

fn char_col_at_byte_offset(text: &str, line_start: usize, byte_offset_in_line: usize) -> usize {
    let end = (line_start + byte_offset_in_line).min(text.len());
    text.get(line_start..end)
        .map_or(byte_offset_in_line, |s| s.chars().count())
}

const fn category_ansi_color(category: NgDiagnosticCategory) -> &'static str {
    match category {
        NgDiagnosticCategory::Error => "\x1b[91m",
        NgDiagnosticCategory::Warning => "\x1b[93m",
        NgDiagnosticCategory::Suggestion => "\x1b[90m",
        NgDiagnosticCategory::Message => "\x1b[94m",
    }
}

fn format_plain_code(code: i32, source: &str) -> String {
    if let Some(ng_abs) = absolute_error_code_from_diagnostic_code(code) {
        format!("NG{ng_abs}")
    } else if source == SOURCE && code > 0 {
        format!("NG{code}")
    } else {
        format!("TS{code}")
    }
}

fn format_message_text_into(msg: &NgDiagnosticMessageText, out: &mut String) {
    match msg {
        NgDiagnosticMessageText::Flat(s) => out.push_str(s),
        NgDiagnosticMessageText::Chain(chain) => format_chain_node(chain, 0, out),
    }
}

fn format_chain_node(chain: &NgDiagnosticMessageChain, indent: usize, out: &mut String) {
    if indent > 0 {
        out.push('\n');
        for _ in 0..indent {
            out.push_str("  ");
        }
    }
    out.push_str(&chain.message_text);
    for child in &chain.next {
        format_chain_node(child, indent + 1, out);
    }
}

// ============================================================================
// Perform Compilation (`perform_compilation`)
// ============================================================================

/// Prior compilation state (`tsrs_compiler::Program` + [`NgIncrementalState`]) passed into an
/// incremental [`perform_compilation`] run.
pub struct PriorCompilationState {
    pub program: &'static Program,
    pub state: NgIncrementalState,
    pub versions: Option<IndexMap<AbsoluteFsPath, String>>,
    pub reuse_program: bool,
}

/// Input arguments for [`perform_compilation`].
pub struct PerformCompilationOptions {
    pub root_names: Vec<String>,
    pub ts_options: CompilerOptions,
    pub ng_options: NgCompilerOptions,
    pub fs: Option<Arc<dyn FileSystem>>,
    pub host: Option<NgCompilerHost>,
    pub prior_state: Option<PriorCompilationState>,
    pub emit_flags: EmitFlags,
    pub force_emit: bool,
    pub modified_resource_files: Option<FxHashSet<String>>,
    pub versions: Option<IndexMap<AbsoluteFsPath, String>>,
    pub gather_diagnostics: Option<fn(&mut NgCompiler) -> Vec<NgDiagnostic>>,
    pub custom_transformers: Option<NgCustomTransformers>,
    pub one_shot: bool,
}

impl PerformCompilationOptions {
    /// Constructs [`PerformCompilationOptions`] directly from a [`ParsedConfiguration`].
    pub fn from_config(config: &ParsedConfiguration) -> Self {
        Self {
            root_names: config.root_names.clone(),
            ts_options: config.ts_options.clone(),
            ng_options: config.ng_options.clone(),
            fs: None,
            host: None,
            prior_state: None,
            emit_flags: config.emit_flags,
            force_emit: false,
            modified_resource_files: None,
            versions: None,
            gather_diagnostics: None,
            custom_transformers: None,
            one_shot: false,
        }
    }

    #[must_use]
    pub fn with_one_shot(mut self, one_shot: bool) -> Self {
        self.one_shot = one_shot;
        self
    }

    #[must_use]
    pub fn with_fs(mut self, fs: Arc<dyn FileSystem>) -> Self {
        self.fs = Some(fs);
        self
    }

    #[must_use]
    pub fn with_host(mut self, host: NgCompilerHost) -> Self {
        self.host = Some(host);
        self
    }

    #[must_use]
    pub fn with_custom_transformers(mut self, transformers: NgCustomTransformers) -> Self {
        self.custom_transformers = Some(transformers);
        self
    }

    #[must_use]
    pub fn with_emit_flags(mut self, emit_flags: EmitFlags) -> Self {
        self.emit_flags = emit_flags;
        self
    }

    #[must_use]
    pub fn with_force_emit(mut self, force_emit: bool) -> Self {
        self.force_emit = force_emit;
        self
    }

    #[must_use]
    pub fn with_prior_state(mut self, prior: PriorCompilationState) -> Self {
        self.prior_state = Some(prior);
        self
    }

    #[must_use]
    pub fn with_modified_resource_files(mut self, modified: FxHashSet<String>) -> Self {
        self.modified_resource_files = Some(modified);
        self
    }

    #[must_use]
    pub fn with_versions(mut self, versions: IndexMap<AbsoluteFsPath, String>) -> Self {
        self.versions = Some(versions);
        self
    }
}

/// Output returned by [`perform_compilation`].
///
/// Mirrors `PerformCompilationResult` in `@angular/compiler-cli/src/perform_compile.ts`.
pub struct PerformCompilationResult {
    pub diagnostics: Vec<NgDiagnostic>,
    pub compiler: Option<NgCompiler>,
    pub emit_result: Option<NgEmitResult>,
}

/// Default diagnostic collection pipeline (`NgCompiler::get_diagnostics`).
pub fn default_gather_diagnostics(compiler: &mut NgCompiler) -> Vec<NgDiagnostic> {
    compiler.get_diagnostics()
}

/// Convenience wrapper running [`perform_compilation`] directly on a [`ParsedConfiguration`].
pub fn perform_compilation_from_config(config: &ParsedConfiguration) -> PerformCompilationResult {
    if !config.errors.is_empty() {
        return PerformCompilationResult {
            diagnostics: config.errors.clone(),
            compiler: None,
            emit_result: None,
        };
    }
    perform_compilation(PerformCompilationOptions::from_config(config))
}

/// Executes an end-to-end Angular compilation (`NgCompilerHost` -> `Program` -> `NgCompiler` ->
/// diagnostics -> `noEmit` / `I18nBundle` / `.js` + `.d.ts` emission)!
///
/// Mirrors `performCompilation` in `@angular/compiler-cli/src/perform_compile.ts`.
pub fn perform_compilation(mut opts: PerformCompilationOptions) -> PerformCompilationResult {
    let outcome = catch_unwind(AssertUnwindSafe(move || {
        // First, check whether the current TS version is supported (`program.ts:60-62`).
        if !opts.ng_options.disable_type_script_version_check
            && let Err(msg) = verify_supported_type_script_version()
        {
            return PerformCompilationResult {
                diagnostics: vec![create_cli_diagnostic(
                    NgDiagnosticCategory::Error,
                    UNKNOWN_ERROR_CODE,
                    msg,
                )],
                compiler: None,
                emit_result: None,
            };
        }

        // MANDATORY TSRS SAFETY RULE #1:
        // Default to `single_threaded: Tristate::True` unless multi-threading was explicitly
        // requested via `single_threaded == Tristate::False`!
        if opts.ts_options.single_threaded != Tristate::False {
            opts.ts_options.single_threaded = Tristate::True;
        }
        // In local compilation mode (`CompilationMode::Local`), ignore cross-file emit blockers.
        if opts.ng_options.compilation_mode == CompilationMode::Local {
            opts.ts_options.no_emit_on_error = Tristate::False;
        }
        opts.ng_options.ts_options = P::new(opts.ts_options.clone());

        let fs = opts.fs.take().unwrap_or_else(active_file_system);
        let modified_res_clone = opts.modified_resource_files.clone();
        let has_custom_host = opts.host.is_some();
        let mut host = opts.host.take().unwrap_or_else(|| {
            NgCompilerHost::wrap_with_resources(
                Arc::clone(&fs),
                opts.root_names.iter().cloned(),
                &opts.ng_options,
                modified_res_clone,
                None,
            )
        });

        let modified_abs_set: Option<IndexSet<AbsoluteFsPath>> = opts
            .modified_resource_files
            .as_ref()
            .map(|set| set.iter().map(|s| path_str_to_abs_path(s)).collect());

        let mut phase_t = Instant::now();
        crate::core::compiler::log_phase("00_before_create_program", &mut phase_t);

        let (program, ticket) = match opts.prior_state.take() {
            Some(prior)
                if prior.reuse_program
                    && modified_abs_set.as_ref().is_some_and(|m| !m.is_empty()) =>
            {
                let adapter = host.create_adapter(prior.program, &opts.ng_options);
                let ticket = CompilationTicket::ResourceChange {
                    program: prior.program,
                    old_state: prior.state,
                    adapter: Box::new(adapter),
                    modified_resource_files: modified_abs_set.unwrap_or_default(),
                };
                (prior.program, ticket)
            }
            Some(prior) => {
                let versions = opts.versions.take().or(prior.versions);
                if let Some(shims) = prior.state.prior_type_check_shim_texts()
                    && !shims.is_empty()
                {
                    host.set_prior_shim_texts(shims.clone());
                }
                if !has_custom_host {
                    let reuse_host = Arc::new(ReuseUnchangedSourceFilesHost {
                        inner: host.effective_tsrs_host(),
                        old_program: prior.program,
                        fs: Arc::clone(&fs),
                    });
                    host = host.with_custom_tsrs_host(reuse_host);
                }
                let new_program = create_program_for_options(&host, opts.ng_options.ts_options);
                let adapter = host.create_adapter(new_program, &opts.ng_options);
                let ticket = incremental_from_state_ticket(
                    prior.program,
                    prior.state,
                    new_program,
                    Box::new(adapter),
                    versions,
                    modified_abs_set,
                );
                (new_program, ticket)
            }
            None => {
                let program = create_program_for_options(&host, opts.ng_options.ts_options);
                crate::core::compiler::log_phase("01_host_create_program", &mut phase_t);
                let adapter = host.create_adapter(program, &opts.ng_options);
                let ticket = CompilationTicket::Fresh {
                    program,
                    adapter: Box::new(adapter),
                    versions: opts.versions.take(),
                };
                (program, ticket)
            }
        };

        let _ = program;
        let mut compiler = NgCompiler::from_ticket(ticket, opts.ng_options.clone());
        if opts.one_shot {
            compiler.set_one_shot_mode(true);
        }
        crate::core::compiler::log_phase("02_ng_compiler_init", &mut phase_t);

        let before_diags = Instant::now();
        let gather = opts.gather_diagnostics.unwrap_or(default_gather_diagnostics);
        let mut all_diagnostics = gather(&mut compiler);
        crate::core::compiler::log_phase("03_gather_diagnostics_total", &mut phase_t);

        if opts.ts_options.diagnostics.is_true() {
            let elapsed_ms = before_diags.elapsed().as_millis();
            all_diagnostics.push(create_message_diagnostic(format!(
                "Time for diagnostics: {elapsed_ms}ms."
            )));
        }

        if has_errors(&all_diagnostics) && !opts.force_emit {
            return PerformCompilationResult {
                diagnostics: all_diagnostics,
                compiler: Some(compiler),
                emit_result: None,
            };
        }

        // 1. Honor `noEmit: true`: run analysis + template type-checking ONLY, without writing `.js`/`.d.ts`!
        if opts.ts_options.no_emit.is_true() && !opts.emit_flags.contains(EmitFlags::I18nBundle) {
            return PerformCompilationResult {
                diagnostics: all_diagnostics,
                compiler: Some(compiler),
                emit_result: Some(NgEmitResult {
                    emitted_files: IndexMap::new(),
                    diagnostics: Vec::new(),
                    emit_skipped: true,
                }),
            };
        }

        let mut combined_emitted_files: IndexMap<String, String> = IndexMap::new();

        // 2. Honor `EmitFlags::I18nBundle`: extract i18n messages from all component templates and serialize!
        #[cfg(not(target_arch = "wasm32"))]
        if opts.emit_flags.contains(EmitFlags::I18nBundle) {
            let base_path = infer_base_path(&opts.ts_options, &*fs);
            let mut bundle = MessageBundle::new(
                HtmlParser::new(),
                Vec::new(),
                HashMap::new(),
                opts.ng_options.i18n_out_locale.clone(),
                opts.ng_options.i18n_preserve_significant_whitespace,
            );
            compiler.xi18n(&mut bundle);

            match i18n_extract(
                opts.ng_options.i18n_out_format.as_deref(),
                opts.ng_options.i18n_out_file.as_deref(),
                &*fs,
                &opts.ts_options,
                &opts.ng_options,
                &base_path,
                &bundle,
            ) {
                Ok(written_paths) => {
                    for p in written_paths {
                        let abs = fs.resolve(&[&p]);
                        let content = fs.read_file(&abs).unwrap_or_default();
                        combined_emitted_files.insert(p, content);
                    }
                }
                Err(err) => {
                    all_diagnostics.push(create_cli_diagnostic(
                        NgDiagnosticCategory::Error,
                        DEFAULT_ERROR_CODE,
                        err,
                    ));
                    return PerformCompilationResult {
                        diagnostics: all_diagnostics,
                        compiler: Some(compiler),
                        emit_result: None,
                    };
                }
            }

            // Just like `NgtscProgram.emit`: when `I18nBundle` is set without `EmitFlags::JS`,
            // emit ONLY the i18n bundle and skip `.js` / `.d.ts` emission!
            if !opts.emit_flags.contains(EmitFlags::JS) {
                return PerformCompilationResult {
                    diagnostics: all_diagnostics,
                    compiler: Some(compiler),
                    emit_result: Some(NgEmitResult {
                        emitted_files: combined_emitted_files,
                        diagnostics: Vec::new(),
                        emit_skipped: true,
                    }),
                };
            }
        }

        // 3. Emit `.js` and `.d.ts` according to `EmitFlags` and `ts_options`!
        let emit_js = opts.emit_flags.contains(EmitFlags::JS)
            && !opts.ts_options.emit_declaration_only.is_true();
        let emit_dts =
            opts.emit_flags.contains(EmitFlags::DTS) && opts.ts_options.get_emit_declarations();

        let mut emit_res = compiler.emit_with_custom_transformers(
            opts.force_emit,
            emit_js,
            emit_dts,
            opts.custom_transformers.as_ref(),
        );
        for (k, v) in combined_emitted_files {
            emit_res.emitted_files.insert(k, v);
        }
        let mut existing_keys: FxHashSet<(i32, Option<String>, Option<u32>, Option<u32>, String)> =
            all_diagnostics
                .iter()
                .map(|d| {
                    (
                        d.code,
                        d.file.map(|f| f.file_name().to_owned()),
                        d.start,
                        d.length,
                        d.flatten_message(),
                    )
                })
                .collect();
        for diag in &emit_res.diagnostics {
            let key = (
                diag.code,
                diag.file.map(|f| f.file_name().to_owned()),
                diag.start,
                diag.length,
                diag.flatten_message(),
            );
            if existing_keys.insert(key) {
                all_diagnostics.push(diag.clone());
            }
        }

        PerformCompilationResult {
            diagnostics: all_diagnostics,
            compiler: Some(compiler),
            emit_result: Some(emit_res),
        }
    }));

    match outcome {
        Ok(res) => res,
        Err(panic_payload) => {
            let msg = if let Some(s) = panic_payload.downcast_ref::<&str>() {
                (*s).to_owned()
            } else if let Some(s) = panic_payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "Unknown internal compiler error".to_owned()
            };
            PerformCompilationResult {
                diagnostics: vec![create_cli_diagnostic(
                    NgDiagnosticCategory::Error,
                    UNKNOWN_ERROR_CODE,
                    msg,
                )],
                compiler: None,
                emit_result: None,
            }
        }
    }
}

/// `tsrs_compiler::CompilerHost` wrapper reusing `P<SourceFile>` AST instances from `old_program`
/// whenever the file on disk has identical contents, preserving `P<SourceFile>` pointer identity
/// for `IncrementalCompilation::incremental`!
struct ReuseUnchangedSourceFilesHost {
    inner: Arc<dyn tsrs_compiler::CompilerHost>,
    old_program: &'static Program,
    fs: Arc<dyn FileSystem>,
}

impl tsrs_compiler::CompilerHost for ReuseUnchangedSourceFilesHost {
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

    fn get_source_file(
        &self,
        opts: tsrs_ast::SourceFileParseOptions,
    ) -> Option<P<tsrs_ast::SourceFile>> {
        if let Some(old_sf) = self.old_program.get_source_file_by_path(&opts.path)
            && old_sf.canonical_source_file().is_none()
        {
            if opts.file_name.starts_with("bundled:///") {
                return Some(old_sf);
            }
            let abs = self.fs.resolve(&[opts.file_name.as_str()]);
            if let Ok(disk_text) = self.fs.read_file(&abs)
                && disk_text == old_sf.text()
            {
                return Some(old_sf);
            }
        }
        self.inner.get_source_file(opts)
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
    ) -> Option<P<tsrs_tsoptions::ParsedCommandLine>> {
        self.inner.get_resolved_project_reference(file_name, path)
    }
}

fn create_program_for_options(
    host: &NgCompilerHost,
    ts_options: P<CompilerOptions>,
) -> &'static Program {
    if ts_options.single_threaded != Tristate::False {
        host.create_single_threaded_program(ts_options)
    } else {
        host.create_program(ts_options)
    }
}

pub(crate) fn infer_base_path(ts_options: &CompilerOptions, fs: &dyn FileSystem) -> String {
    if !ts_options.config_file_path.is_empty() {
        fs.dirname_str(&ts_options.config_file_path)
    } else if !ts_options.root_dir.is_empty() {
        fs.resolve(&[&ts_options.root_dir]).into_string()
    } else {
        fs.pwd().into_string()
    }
}

pub(crate) fn has_errors(diags: &[NgDiagnostic]) -> bool {
    diags.iter().any(|d| d.category == NgDiagnosticCategory::Error)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tsrs_core::{CompilerOptions, ScriptTarget, Tristate};

    use super::*;
    use crate::core::DEFAULT_ANGULAR_CORE_DTS;
    use crate::diagnostics::{add_diagnostic_chain, make_diagnostic_chain};
    use crate::file_system::testing::MockFileSystemPosix;
    use crate::file_system::with_file_system;

    fn setup_mock_fs(files: &[(&str, &str)]) -> Arc<dyn FileSystem> {
        let mock: Arc<dyn FileSystem> =
            Arc::new(MockFileSystemPosix::with_files(true, files.iter().copied()).unwrap());
        mock.chdir(&AbsoluteFsPath::new_unchecked("/project"));
        let core_dir = mock.resolve(&["/project/node_modules/@angular/core"]);
        let _ = mock.ensure_dir(&core_dir);
        let core_dts = mock.resolve(&["/project/node_modules/@angular/core/index.d.ts"]);
        if !mock.exists(&core_dts) {
            let _ = mock.write_file(&core_dts, DEFAULT_ANGULAR_CORE_DTS.as_bytes(), false);
        }
        mock
    }

    #[test]
    fn calc_project_file_and_base_path_resolves_dir_and_file() {
        let fs = setup_mock_fs(&[
            ("/project/tsconfig.json", "{}"),
            ("/project/configs/tsconfig.app.json", "{}"),
        ]);

        let from_dir = calc_project_file_and_base_path(".", &*fs);
        assert_eq!(from_dir.project_file.as_str(), "/project/tsconfig.json");
        assert_eq!(from_dir.base_path.as_str(), "/project");

        let from_file = calc_project_file_and_base_path("configs/tsconfig.app.json", &*fs);
        assert_eq!(
            from_file.project_file.as_str(),
            "/project/configs/tsconfig.app.json"
        );
        assert_eq!(from_file.base_path.as_str(), "/project/configs");
    }

    #[test]
    fn read_configuration_merges_single_and_array_extends_jsonc_and_angular_options() {
        let fs = setup_mock_fs(&[
            (
                "/project/node_modules/@acme/tsconfig/package.json",
                r#"{ "name": "@acme/tsconfig", "tsconfig": "./base.json" }"#,
            ),
            (
                "/project/node_modules/@acme/tsconfig/base.json",
                r#"{
                    // Base package config with comments & trailing commas
                    "compilerOptions": {
                        "strict": true,
                        "noLib": true,
                    },
                    "angularCompilerOptions": {
                        "strictTemplates": true,
                        "annotationsAs": "decorators",
                        "preserveWhitespaces": true,
                    },
                }"#,
            ),
            (
                "/project/tsconfig.part2.json",
                r#"{
                    /* Block comment in extended config */
                    "compilerOptions": {
                        "declaration": true,
                    },
                    "angularCompilerOptions": {
                        "compilationMode": "partial",
                        "preserveWhitespaces": false,
                        "strictInjectionParameters": true,
                        "extendedDiagnostics": {
                            "defaultCategory": "warning",
                            "checks": {
                                "invalidBananaInBox": "error",
                                "unusedStandaloneImports": "suppress",
                            },
                        },
                    },
                }"#,
            ),
            (
                "/project/tsconfig.json",
                r#"{
                    "extends": ["@acme/tsconfig", "./tsconfig.part2"],
                    "compilerOptions": {
                        "target": "es2022",
                        "outDir": "./dist",
                        "rootDir": "./src",
                    },
                    "angularCompilerOptions": {
                        "_enableHmr": true,
                        "flatModuleId": "@acme/ui",
                        "skipTemplateCodegen": true,
                        "i18nOutLocale": "fr",
                    },
                    "files": ["src/index.ts"],
                }"#,
            ),
            ("/project/src/index.ts", "export const VERSION = 1;\n"),
        ]);

        with_file_system(Arc::clone(&fs), || {
            let parsed = read_configuration(".", None, None);
            assert!(
                parsed.errors.is_empty(),
                "Expected zero config errors, got: {:#?}",
                parsed.errors
            );
            assert_eq!(parsed.project.as_str(), "/project/tsconfig.json");
            assert_eq!(parsed.root_names, vec!["/project/src/index.ts".to_owned()]);
            assert_eq!(parsed.ts_options.target, ScriptTarget::ES2022);
            assert_eq!(parsed.ts_options.strict, Tristate::True);
            assert_eq!(parsed.ts_options.declaration, Tristate::True);
            assert_eq!(parsed.ts_options.no_lib, Tristate::True);
            assert_eq!(parsed.ts_options.out_dir, "/project/dist");
            assert_eq!(parsed.ts_options.root_dir, "/project/src");

            // Inherited from `@acme/tsconfig/base.json`
            assert!(parsed.ng_options.strict_templates);
            assert_eq!(
                parsed.ng_options.annotations_as.as_deref(),
                Some("decorators")
            );

            // Overridden in `tsconfig.part2.json`
            assert_eq!(parsed.ng_options.compilation_mode, CompilationMode::Partial);
            assert!(!parsed.ng_options.preserve_whitespaces);
            assert!(parsed.ng_options.strict_injection_parameters);
            let ext = parsed
                .ng_options
                .extended_diagnostics
                .as_ref()
                .expect("extendedDiagnostics");
            assert_eq!(ext.default_category, DiagnosticCategoryLabel::Warning);
            assert_eq!(
                ext.checks.invalid_banana_in_box,
                Some(DiagnosticCategoryLabel::Error)
            );
            assert_eq!(
                ext.checks.unused_standalone_imports,
                Some(DiagnosticCategoryLabel::Suppress)
            );

            // Leaf `tsconfig.json` overrides
            assert!(parsed.ng_options.enable_hmr);
            assert_eq!(parsed.ng_options.flat_module_id.as_deref(), Some("@acme/ui"));
            assert_eq!(parsed.ng_options.i18n_out_locale.as_deref(), Some("fr"));
            assert!(!parsed.emit_flags.contains(EmitFlags::Codegen));
            assert!(parsed.emit_flags.contains(EmitFlags::Metadata));
        });
    }

    #[test]
    fn perform_compilation_emits_to_out_dir_and_honors_no_emit() {
        let fs = setup_mock_fs(&[
            (
                "/project/tsconfig.json",
                r#"{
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
                    "angularCompilerOptions": {
                        "strictTemplates": true
                    },
                    "files": ["src/app/hello.component.ts"]
                }"#,
            ),
            (
                "/project/src/app/hello.component.ts",
                r"
                import { Component } from '@angular/core';

                @Component({
                    selector: 'app-hello',
                    template: '<h1>Hello {{ name }}</h1>',
                })
                export class HelloComponent {
                    name = 'World';
                }
                ",
            ),
        ]);

        with_file_system(Arc::clone(&fs), || {
            // 1. `noEmit: true` runs full analysis + template type checking without writing files!
            let no_emit_ts = CompilerOptions {
                no_emit: Tristate::True,
                ..CompilerOptions::default()
            };
            let cfg_no_emit = read_configuration(".", Some(&no_emit_ts), None);
            let res_no_emit = perform_compilation_from_config(&cfg_no_emit);
            assert_eq!(exit_code_from_result(&res_no_emit.diagnostics), 0);
            assert!(res_no_emit.emit_result.as_ref().unwrap().emit_skipped);
            assert!(!fs.exists(&fs.resolve(&["/project/dist/app/hello.component.js"])));

            // 2. Normal compilation writes `.js` and `.d.ts` into `outDir` preserving `rootDir` structure!
            let cfg = read_configuration(".", None, None);
            let res = perform_compilation_from_config(&cfg);
            assert!(
                res.diagnostics.is_empty(),
                "Unexpected diagnostics: {:#?}",
                res.diagnostics
            );
            assert_eq!(exit_code_from_result(&res.diagnostics), 0);

            let js_path = fs.resolve(&["/project/dist/app/hello.component.js"]);
            let dts_path = fs.resolve(&["/project/dist/app/hello.component.d.ts"]);
            assert!(fs.exists(&js_path));
            assert!(fs.exists(&dts_path));

            let js_content = fs.read_file(&js_path).unwrap();
            assert!(js_content.contains("ɵɵdefineComponent"));
            let dts_content = fs.read_file(&dts_path).unwrap();
            assert!(dts_content.contains("ɵɵComponentDeclaration<HelloComponent, \"app-hello\""));
        });
    }

    #[test]
    fn format_diagnostics_and_exit_codes_handle_ng_codes_chains_snippets_and_colors() {
        let fs = setup_mock_fs(&[(
            "/project/src/bad.ts",
            "export class BadComponent {\n  count: number = 'oops';\n}\n",
        )]);

        with_file_system(Arc::clone(&fs), || {
            let chain = add_diagnostic_chain(
                "Component is not standalone",
                vec![make_diagnostic_chain("Add standalone: true to @Component.", None)],
            );
            let diag = NgDiagnostic {
                category: NgDiagnosticCategory::Error,
                code: ng_error_code(ErrorCode::ComponentNotStandalone),
                file: None,
                file_name: Some("/project/src/bad.ts".to_owned()),
                start: Some(30),
                length: Some(5),
                message_text: NgDiagnosticMessageText::Chain(chain),
                related_information: vec![NgRelatedInformation {
                    category: NgDiagnosticCategory::Message,
                    code: 0,
                    file: None,
                    file_name: Some("/project/src/bad.ts".to_owned()),
                    start: 13,
                    length: 12,
                    message_text: "Component class is declared here.".to_owned(),
                }],
                source: "ngtsc",
                reports_unnecessary: false,
                reports_deprecated: false,
            };

            let plain = format_diagnostics(std::slice::from_ref(&diag), false);
            assert!(plain.contains("src/bad.ts:2:3 - error NG2010: Component is not standalone"), "plain:\n{plain}");
            assert!(plain.contains("  Add standalone: true to @Component."), "plain:\n{plain}");
            assert!(plain.contains("~~~~~"), "plain:\n{plain}");
            assert!(plain.contains("Component class is declared here."), "plain:\n{plain}");

            let colored = format_diagnostics(std::slice::from_ref(&diag), true);
            assert!(colored.contains("NG2010:"), "colored:\n{colored}");
            assert!(!colored.contains("TS-992010"), "colored:\n{colored}");

            assert_eq!(exit_code_from_result(&[]), 0);
            assert_eq!(exit_code_from_result(&[diag]), 1);
            let unknown_fatal = create_cli_diagnostic(
                NgDiagnosticCategory::Error,
                UNKNOWN_ERROR_CODE,
                "crash",
            );
            assert_eq!(exit_code_from_result(&[unknown_fatal]), 2);
        });
    }
}
