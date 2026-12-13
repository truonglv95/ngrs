//! Node.js / Vite / Bundler N-API bindings for the `ngrs` Angular compiler.
//!
//! Exposes native in-process bindings for:
//! - Direct HTML template + style compilation (`compile_template`)
//! - Fast `ViewEncapsulation.Emulated` CSS shimming (`shim_styles`)
//! - In-memory TypeScript + Angular transformation (`transform_angular_files` in `full`, `partial`,
//!   and `experimental-local` modes)
//! - Full disk-based `tsconfig.json` compilation (`compile_project_on_disk`)
//! - Stateful incremental `tsconfig.json` project compilation (`NgrsProgram`)
//! - Template i18n message extraction (`extract_i18n_from_template` in `xlf`, `xlf2`, and `xmb`)
//! - Native Angular Ivy partial-declaration linking (`needs_linking` and `link_file`)
//! - Native global stylesheet bundling (`bundle_global_style`) & Critical CSS HTML inlining (`inline_critical_css`)

mod analyzer_licenses_napi;
mod apf_package_napi;
mod bundler_tsconfig_napi;
mod diagnostics_format_napi;
mod disk_cache;
mod dts_skeleton;
mod i18n_localize_napi;
mod linker_i18n_napi;
mod program_napi;
mod program_sass_utils;
mod program_snapshot;
mod routes_discovery_napi;
mod sass_napi;
mod styles_pipeline;
mod tooling_napi;
#[cfg(test)]
mod tests;

pub use analyzer_licenses_napi::*;
pub use apf_package_napi::*;
pub use bundler_tsconfig_napi::*;
pub use diagnostics_format_napi::*;
pub use i18n_localize_napi::*;
pub use linker_i18n_napi::*;
pub use program_napi::*;
pub use routes_discovery_napi::*;
pub use sass_napi::*;
pub use tooling_napi::*;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use indexmap::{IndexMap, IndexSet};
use napi_derive::napi;
use ngrs_compiler::core::ViewEncapsulation;
use ngrs_compiler::i18n::{MessageBundle, Serializer, Xliff, Xliff2, Xmb};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::output::output_ast as o;
use ngrs_compiler::render3::r3_ast::{
    DeferredBlock, Node as R3Node, RecursiveVisitor, walk_deferred_block, walk_nodes,
};
use ngrs_compiler::render3::view::api::{
    DeclarationListEmitMode, R3ComponentDeferMetadata, R3ComponentMetadata,
    R3ComponentTemplateMetadata, R3DirectiveDeps, R3DirectiveMetadata, R3HostMetadata,
    R3LifecycleMetadata, R3TemplateDependencyMetadata,
};
use ngrs_compiler::shadow_css::{ShadowCss, namespace_css_variables};
use ngrs_compiler::util::{
    ParseError, ParseErrorLevel, ParseLocation, ParseSourceFile, ParseSourceSpan,
};
use ngrs_compiler::{
    ConstantPool, DeclareComponentTemplateInfo, JsEmitter, ParseTemplateOptions, R3Reference,
    compile_component_from_metadata, compile_declare_component_from_metadata, compile_styles,
    make_binding_parser, parse_template,
};
use ngrs_ngtsc::core::{
    DEFAULT_ANGULAR_CORE_DTS, NgCompiler, NgCompilerHost, NgCompilerOptions, NgEmitResult,
    NgIncrementalState, fresh_compilation_ticket, incremental_from_state_ticket,
    resource_change_ticket,
};
use ngrs_ngtsc::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileStats, FileSystem, FileSystemError, FsResult, OsFileSystem,
    PathManipulation, PathSegment, ReadonlyFileSystem, RelativePath, set_file_system,
};
use ngrs_ngtsc::incremental::{path_str_to_abs_path, source_file_to_abs_path};
use ngrs_ngtsc::linker::{LinkerPluginOptions, UnknownDeclarationVersionHandling};
use ngrs_ngtsc::logging::{Logger, MockLogger};
use ngrs_ngtsc::perform_compile::{
    DEFAULT_ERROR_CODE, EmitFlags, ParsedConfiguration, PerformCompilationOptions,
    calc_project_file_and_base_path, exit_code_from_result, perform_compilation,
    read_configuration_with_fs,
};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::transform::CompilationMode;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_compiler::{CompilerHost, Program};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    compute_ecma_line_starts, position_to_line_and_byte_offset, tspath,
};

/// Strips Windows `\\?\` (or `//?/`) verbatim prefixes produced by `std::fs::canonicalize`
/// so canonical paths always match Node.js, Vite, Rolldown, and Bun drive paths (`C:/...`).
pub(crate) fn strip_windows_verbatim_str(s: &str) -> &str {
    if let Some(rest) = s.strip_prefix(r"\\?\").or_else(|| s.strip_prefix("//?/")) {
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return rest;
        }
    }
    s
}

pub(crate) fn strip_windows_verbatim_path(p: PathBuf) -> PathBuf {
    if let Some(s) = p.to_str() {
        let stripped = strip_windows_verbatim_str(s);
        if stripped.len() != s.len() {
            return PathBuf::from(stripped);
        }
    }
    p
}

#[cfg(not(any(feature = "system-alloc", miri)))]
#[global_allocator]
static GLOBAL: mimalloc_safe::MiMalloc = mimalloc_safe::MiMalloc;

#[cfg(not(any(feature = "system-alloc", miri)))]
mod mimalloc_tuning {
    use std::ffi::{c_int, c_long};
    use std::sync::Once;

    // `c_src/mimalloc3/include/mimalloc.h` enum indices:
    // 4 = `mi_option_arena_eager_commit` (0 = commit pages on demand instead of 1 GiB upfront)
    // 15 = `mi_option_purge_delay` (0 = purge freed pages back to OS immediately)
    const MI_OPTION_ARENA_EAGER_COMMIT: c_int = 4;
    const MI_OPTION_PURGE_DELAY: c_int = 15;

    unsafe extern "C" {
        fn mi_collect(force: bool);
        fn mi_option_set(option: c_int, value: c_long);
    }

    static INIT: Once = Once::new();

    pub fn configure_once() {
        INIT.call_once(|| unsafe {
            mi_option_set(MI_OPTION_ARENA_EAGER_COMMIT, 0);
            mi_option_set(MI_OPTION_PURGE_DELAY, 0);
        });
    }

    pub fn purge_all_threads() {
        configure_once();
        unsafe {
            mi_collect(true);
        }
        ngrs_ngtsc::worker_pool().install(|| {
            rayon::broadcast(|_| unsafe {
                mi_collect(true);
            });
        });
    }
}

#[cfg(any(feature = "system-alloc", miri))]
mod mimalloc_tuning {
    pub fn configure_once() {}
    pub fn purge_all_threads() {}
}

const CONTENT_ATTR_PLACEHOLDER: &str = "_ngcontent-%COMP%";
const HOST_ATTR_PLACEHOLDER: &str = "_nghost-%COMP%";

// ============================================================================
// N-API Data Structures
// ============================================================================

/// Related diagnostic note / secondary location attached to an [`NgrsDiagnostic`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct NgrsRelatedInformation {
    pub message: String,
    pub file: Option<String>,
    pub start: Option<u32>,
    pub length: Option<u32>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub character: Option<u32>,
    pub line_text: Option<String>,
}

/// Compiler, template, or stylesheet diagnostic returned across the N-API boundary.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NgrsDiagnostic {
    pub code: i32,
    pub category: String,
    pub message: String,
    pub file: Option<String>,
    pub start: Option<u32>,
    pub length: Option<u32>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub character: Option<u32>,
    pub line_text: Option<String>,
    pub source: Option<String>,
    pub plugin: Option<String>,
    pub related_information: Option<Vec<NgrsRelatedInformation>>,
}

/// Options controlling standalone HTML template compilation via [`compile_template`].
#[napi(object)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TemplateOptions {
    pub preserve_whitespaces: Option<bool>,
    pub encapsulation: Option<String>,
    pub styles: Option<Vec<String>>,
    pub is_standalone: Option<bool>,
    pub compilation_mode: Option<String>,
    pub enable_css_var_namespacing: Option<bool>,
}

/// Output of [`compile_template`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateCompileResult {
    pub js_code: String,
    pub styles: Vec<String>,
    pub diagnostics: Vec<NgrsDiagnostic>,
}

/// Options controlling in-memory Angular file transformation via [`transform_angular_files`].
#[napi(object)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransformOptions {
    pub compilation_mode: Option<String>,
    pub source_map: Option<bool>,
    pub strict_templates: Option<bool>,
    pub additional_files: Option<Vec<VirtualFile>>,
    pub enable_css_var_namespacing: Option<bool>,
    pub use_define_for_class_fields: Option<bool>,
    pub strip_styles: Option<bool>,
}

/// Virtual file entry (`path` + UTF-8 `content`) for in-memory compilation.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VirtualFile {
    pub path: String,
    pub content: String,
}

/// Emitted JavaScript (and optional `.d.ts` declaration) artifact for a compiled source file.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EmittedFile {
    pub path: String,
    pub js: String,
    pub dts: Option<String>,
}

/// Emitted JavaScript module and optional raw V3 source-map JSON string (avoiding inline Base64 roundtrips).
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedModule {
    pub code: String,
    pub map: Option<String>,
}

/// Emitted `.d.ts` declaration file returned by [`NgrsProgram::get_all_emitted_dts_files`]
/// without cloning JavaScript or Base64-encoding source maps across N-API.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedDtsFile {
    pub path: String,
    pub dts: String,
}

/// Bulk-fetched emitted JavaScript module keyed by input `.ts` source path, returned by
/// [`NgrsProgram::get_all_emitted_modules`] in a single N-API crossing.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEmittedModule {
    pub path: String,
    pub code: String,
    pub map: Option<String>,
}

/// Full compilation output returned by [`transform_angular_files`] and [`compile_project_on_disk`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileResult {
    pub files: Vec<EmittedFile>,
    pub diagnostics: Vec<NgrsDiagnostic>,
    pub exit_code: i32,
}

/// Output of [`extract_i18n_from_template`].
#[napi(object, js_name = "I18nResult")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I18nResult {
    pub bundle_content: String,
    pub message_count: u32,
    pub diagnostics: Vec<NgrsDiagnostic>,
}

/// Options controlling Angular Ivy partial-declaration linking via [`link_file`].
#[napi(object)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkerOptions {
    pub source_mapping: Option<bool>,
    pub linker_jit_mode: Option<bool>,
    pub unknown_declaration_version_handling: Option<String>,
    pub optimize_for_bundling: Option<bool>,
    pub enable_css_var_namespacing: Option<bool>,
    pub cache_dir: Option<String>,
    pub wrap_pure_decorators: Option<bool>,
}

/// Input entry for [`link_files_cached`] / [`link_files_cached_async`], where `content` may be
/// omitted so O(1) `(size, mtime_ns)` stat-cache hits avoid reading multi-MB FESM files in JS.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkerBatchFile {
    pub path: String,
    pub content: Option<String>,
}

/// Output of [`compile_sass_with_deps`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SassResult {
    pub css: String,
    pub loaded_files: Vec<String>,
    pub warnings: Vec<NgrsDiagnostic>,
}

/// Output of [`link_file`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkResult {
    pub code: String,
    pub source_map: Option<String>,
    pub linked: bool,
    pub diagnostics: Vec<NgrsDiagnostic>,
}

/// File replacement rule (`angular.json` `fileReplacements` entry) mapping `replace` -> `with`.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileReplacement {
    pub replace: String,
    pub with: String,
}

/// Options controlling stateful project compilation via [`NgrsProgram::open`].
#[napi(object)]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NgrsProgramOptions {
    pub file_replacements: Option<Vec<FileReplacement>>,
    pub workspace_root: Option<String>,
    pub hmr: Option<bool>,
    pub source_map: Option<bool>,
    pub compilation_mode: Option<String>,
    pub resource_overrides: Option<Vec<VirtualFile>>,
    pub single_threaded: Option<bool>,
    pub emit_dts: Option<bool>,
    pub defer_typecheck: Option<bool>,
    pub one_shot: Option<bool>,
    pub track_resources: Option<bool>,
    pub support_test_bed: Option<bool>,
    pub support_jit_mode: Option<bool>,
    pub inline_style_language: Option<String>,
    pub style_include_paths: Option<Vec<String>>,
    pub disable_native_external_sass: Option<bool>,
    pub emit_on_error: Option<bool>,
    pub silence_sass_deprecations: Option<Vec<String>>,
    pub enable_css_var_namespacing: Option<bool>,
    pub skip_typecheck: Option<bool>,
    pub checkers: Option<u32>,
    pub max_memory: Option<String>,
    pub fast: Option<bool>,
    pub use_define_for_class_fields: Option<bool>,
    pub extra_root_names: Option<Vec<String>>,
    pub strip_styles: Option<bool>,
}

/// Options controlling project-level `i18n` extraction via [`extract_i18n_for_project`].
#[napi(object, js_name = "ExtractI18nOptions")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractI18nOptions {
    pub format: Option<String>,
    pub locale: Option<String>,
    pub output_path: Option<String>,
    pub out_file: Option<String>,
}

/// Output of [`extract_i18n_for_project`].
#[napi(object, js_name = "ProjectI18nResult")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectI18nResult {
    pub output_files: Vec<String>,
    pub diagnostics: Vec<NgrsDiagnostic>,
    pub exit_code: i32,
}

/// Output returned by [`NgrsProgram::rebuild`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebuildResult {
    pub emitted_files: Vec<EmittedFile>,
    pub diagnostics: Vec<NgrsDiagnostic>,
    pub exit_code: i32,
}

/// Key-value pair written in a batch to `.angular/cache/ngrs-cache.bin`.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskCacheEntry {
    pub key: String,
    pub value: String,
}

/// Per-namespace entry count and byte size inside `.angular/cache/ngrs-cache.bin`.
#[napi(object)]
#[derive(Debug, Clone, PartialEq)]
pub struct DiskCacheNamespaceStats {
    pub namespace: String,
    pub entry_count: u32,
    pub live_bytes: f64,
}

/// Inspection statistics for a workspace's single-file `.angular/cache/ngrs-cache.bin` store.
#[napi(object)]
#[derive(Debug, Clone, PartialEq)]
pub struct DiskCacheStats {
    pub file_path: String,
    pub entry_count: u32,
    pub file_size_bytes: f64,
    pub live_bytes: f64,
    pub dead_bytes: f64,
    pub max_bytes: f64,
    pub namespaces: Vec<DiskCacheNamespaceStats>,
}

/// Reads a UTF-8 entry from the single-file `.angular/cache/ngrs-cache.bin` store.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn disk_cache_get(dir_or_root: String, namespace: String, key: String) -> Option<String> {
    if dir_or_root.trim().is_empty() {
        return None;
    }
    disk_cache::NativeDiskCache::open_for(&dir_or_root).get_string(&namespace, &key)
}

/// Writes a UTF-8 entry to the single-file `.angular/cache/ngrs-cache.bin` store.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn disk_cache_set(dir_or_root: String, namespace: String, key: String, value: String) {
    if dir_or_root.trim().is_empty() {
        return;
    }
    disk_cache::NativeDiskCache::open_for(&dir_or_root).set_bytes(
        &namespace,
        &key,
        value.as_bytes(),
    );
}

/// Writes multiple UTF-8 entries in one atomic append operation to `.angular/cache/ngrs-cache.bin`.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn disk_cache_set_batch(
    dir_or_root: String,
    namespace: String,
    entries: Vec<DiskCacheEntry>,
) {
    if dir_or_root.trim().is_empty() || entries.is_empty() {
        return;
    }
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|e| (e.key.as_str(), e.value.as_bytes()))
        .collect();
    disk_cache::NativeDiskCache::open_for(&dir_or_root).set_batch_bytes(&namespace, &refs);
}

fn map_detailed_disk_cache_stats(s: disk_cache::DetailedDiskCacheStats) -> DiskCacheStats {
    DiskCacheStats {
        file_path: s.file_path,
        entry_count: s.entry_count,
        file_size_bytes: s.file_size_bytes as f64,
        live_bytes: s.live_bytes as f64,
        dead_bytes: s.dead_bytes as f64,
        max_bytes: s.max_bytes as f64,
        namespaces: s
            .namespaces
            .into_iter()
            .map(|ns| DiskCacheNamespaceStats {
                namespace: ns.namespace,
                entry_count: ns.entry_count,
                live_bytes: ns.live_bytes as f64,
            })
            .collect(),
    }
}

/// Returns the resolved file path, entry count, per-namespace usage, and on-disk byte size of `ngrs-cache.bin`.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn disk_cache_stats(dir_or_root: String) -> DiskCacheStats {
    map_detailed_disk_cache_stats(disk_cache::NativeDiskCache::open_for(&dir_or_root).detailed_stats())
}

/// Clears all entries (or a single namespace such as `"sass"`, `"linker"`, `"program"`, `"lint"`)
/// from `.angular/cache/ngrs-cache.bin`, returning the number of removed entries.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn disk_cache_clear(dir_or_root: String, namespace: Option<String>) -> u32 {
    if dir_or_root.trim().is_empty() {
        return 0;
    }
    disk_cache::NativeDiskCache::open_for(&dir_or_root).clear(namespace.as_deref())
}

/// Atomically compacts `.angular/cache/ngrs-cache.bin` on disk to reclaim any dead append-log bytes.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn disk_cache_compact(dir_or_root: String) -> DiskCacheStats {
    map_detailed_disk_cache_stats(disk_cache::NativeDiskCache::open_for(&dir_or_root).compact())
}

// ============================================================================
// N-API Exported Functions
// ============================================================================

/// Compiles an Angular HTML template and optional component styles directly into Ivy JavaScript
/// (`ɵɵdefineComponent` or `ɵɵngDeclareComponent` in `"partial"` mode).
#[napi]
#[allow(clippy::needless_pass_by_value, clippy::default_trait_access)]
pub fn compile_template(
    template: String,
    component_name: String,
    selector: String,
    options: Option<TemplateOptions>,
) -> TemplateCompileResult {
    let opts = options.unwrap_or_default();
    let encapsulation = parse_view_encapsulation(opts.encapsulation.as_deref());
    let is_standalone = opts.is_standalone.unwrap_or(true);
    let mode = parse_compilation_mode(opts.compilation_mode.as_deref());
    let enable_css_ns = opts.enable_css_var_namespacing.unwrap_or(false);
    let template_url = format!("{component_name}.html");

    let parsed = parse_template(
        &template,
        &template_url,
        ParseTemplateOptions {
            preserve_whitespaces: opts.preserve_whitespaces,
            enable_css_var_namespacing: Some(enable_css_ns),
            ..ParseTemplateOptions::default()
        },
    );

    let mut diagnostics: Vec<NgrsDiagnostic> = Vec::new();
    let mut has_errors = false;
    if let Some(errors) = &parsed.errors {
        for err in errors {
            if err.level == ParseErrorLevel::Error {
                has_errors = true;
            }
            diagnostics.push(napi_diagnostic_from_parse_error(
                err,
                ng_error_code(ErrorCode::TemplateParseError),
            ));
        }
    }

    let mut raw_styles = opts.styles.unwrap_or_default();
    raw_styles.extend(parsed.styles.iter().cloned());

    let namespaced_styles: Vec<String> = if enable_css_ns {
        raw_styles
            .iter()
            .map(|s| namespace_css_variables(s))
            .collect()
    } else {
        raw_styles.clone()
    };
    let output_styles = if encapsulation == ViewEncapsulation::Emulated {
        compile_styles(
            &namespaced_styles,
            CONTENT_ATTR_PLACEHOLDER,
            HOST_ATTR_PLACEHOLDER,
        )
    } else {
        namespaced_styles
    };

    if has_errors {
        return TemplateCompileResult {
            js_code: String::new(),
            styles: output_styles,
            diagnostics,
        };
    }

    let sf = Arc::new(ParseSourceFile::new(template.clone(), template_url.clone()));
    let start_loc = ParseLocation::new(Arc::clone(&sf), 0, 0, 0);
    let type_source_span = ParseSourceSpan::new(start_loc.clone(), start_loc);

    let comp_ident = o::variable(&component_name);
    let directive = R3DirectiveMetadata {
        name: component_name.clone(),
        r#type: R3Reference {
            value: comp_ident.clone(),
            r#type: comp_ident,
        },
        type_argument_count: 0,
        type_source_span,
        deps: R3DirectiveDeps::None,
        selector: (!selector.trim().is_empty()).then_some(selector),
        queries: Vec::new(),
        view_queries: Vec::new(),
        host: R3HostMetadata::default(),
        lifecycle: R3LifecycleMetadata::default(),
        inputs: Default::default(),
        outputs: Default::default(),
        uses_inheritance: false,
        control_create: None,
        export_as: None,
        providers: None,
        is_standalone,
        host_directives: None,
        legacy_optional_chaining: false,
        enable_css_var_namespacing: enable_css_ns,
    };

    let (defer_meta, decl_emit_mode) = if mode == CompilationMode::Local {
        (
            R3ComponentDeferMetadata::PerComponent {
                dependencies_fn: None,
            },
            DeclarationListEmitMode::RuntimeResolved,
        )
    } else {
        let blocks = collect_deferred_blocks(&parsed.nodes)
            .into_iter()
            .map(|b| (b, None))
            .collect();
        (
            R3ComponentDeferMetadata::PerBlock { blocks },
            DeclarationListEmitMode::Direct,
        )
    };

    let meta: R3ComponentMetadata<R3TemplateDependencyMetadata> = R3ComponentMetadata {
        directive,
        template: R3ComponentTemplateMetadata {
            nodes: parsed.nodes.clone().into(),
            ng_content_selectors: parsed.ng_content_selectors.clone(),
            preserve_whitespaces: opts.preserve_whitespaces,
        },
        declarations: Vec::new(),
        defer: defer_meta,
        declaration_list_emit_mode: decl_emit_mode,
        styles: raw_styles,
        external_styles: None,
        encapsulation,
        animations: None,
        view_providers: None,
        relative_context_file_path: format!("{component_name}.ts"),
        i18n_use_external_ids: true,
        change_detection: None,
        relative_template_path: Some(template_url.clone()),
        has_directive_dependencies: mode == CompilationMode::Local,
        raw_imports: None,
        foreign_imports: None,
        enable_template_source_locations: None,
    };

    let mut statements = Vec::new();
    let compiled = if mode == CompilationMode::Partial {
        let tpl_info = DeclareComponentTemplateInfo {
            content: template,
            source_url: template_url,
            is_inline: true,
            inline_template_literal_expression: None,
        };
        compile_declare_component_from_metadata(&meta, &parsed, &tpl_info)
    } else {
        let mut constant_pool = ConstantPool::default();
        let mut binding_parser = make_binding_parser().with_css_var_namespacing(enable_css_ns);
        let res = compile_component_from_metadata(&meta, &mut constant_pool, &mut binding_parser);
        for err in &binding_parser.errors {
            diagnostics.push(napi_diagnostic_from_parse_error(
                err,
                ng_error_code(ErrorCode::TemplateParseError),
            ));
        }
        statements.extend(constant_pool.statements);
        res
    };

    statements.extend(compiled.statements);
    statements.push(
        o::Expression::WriteProp(o::WritePropExpr::new(
            o::variable(&component_name),
            "ɵcmp",
            compiled.expression,
            None,
            None,
        ))
        .to_stmt(),
    );

    let js_code = JsEmitter::new().emit_statements(&statements);

    TemplateCompileResult {
        js_code,
        styles: output_styles,
        diagnostics,
    }
}

/// Encapsulates component CSS with `ViewEncapsulation.Emulated` attribute selectors via
/// [`ShadowCss`].
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn shim_styles(css: String, content_attr: String, host_attr: String) -> String {
    ShadowCss::new().shim_css_text(&css, &content_attr, &host_attr)
}

/// Compiles one or more `.ts`/`.html`/`.css` files in-memory via [`MockFileSystemPosix`] and
/// [`NgCompiler`], supporting `"full"`, `"partial"`, and `"experimental-local"` modes.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn transform_angular_files(
    files: Vec<VirtualFile>,
    options: Option<TransformOptions>,
) -> CompileResult {
    if files.is_empty() {
        return CompileResult {
            files: Vec::new(),
            diagnostics: Vec::new(),
            exit_code: 0,
        };
    }

    let opts = options.unwrap_or_default();
    let mode = parse_compilation_mode(opts.compilation_mode.as_deref());
    let emit_declarations = mode != CompilationMode::Local;

    // MANDATORY TSRS SAFETY RULE #1: Always enforce `no_lib: Tristate::True` and
    // `single_threaded: Tristate::True` on in-memory compilations!
    let ts_options = P::new(CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict: Tristate::True,
        declaration: if emit_declarations {
            Tristate::True
        } else {
            Tristate::False
        },
        source_map: if opts.source_map == Some(true) {
            Tristate::True
        } else {
            Tristate::False
        },
        use_define_for_class_fields: match opts.use_define_for_class_fields {
            Some(true) => Tristate::True,
            Some(false) => Tristate::False,
            None => Tristate::Unknown,
        },
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    });

    let mut ng_options = NgCompilerOptions::with_ts_options(ts_options);
    ng_options.compilation_mode = mode;
    ng_options.strict_templates = opts.strict_templates.unwrap_or(true);
    ng_options.strict_injection_parameters = ng_options.strict_templates;
    ng_options.enable_css_var_namespacing = opts.enable_css_var_namespacing;
    ng_options.strip_styles = opts.strip_styles.unwrap_or(false);

    let mock_fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
    set_file_system(Arc::clone(&mock_fs));

    let extra_files = opts.additional_files.unwrap_or_default();
    let has_core = files
        .iter()
        .chain(extra_files.iter())
        .any(|f| f.path.contains("@angular/core/"));

    if !has_core {
        let core_dir = mock_fs.resolve(&["/node_modules/@angular/core"]);
        let _ = mock_fs.ensure_dir(&core_dir);
        let core_dts = mock_fs.resolve(&["/node_modules/@angular/core/index.d.ts"]);
        let _ = mock_fs.write_file(&core_dts, DEFAULT_ANGULAR_CORE_DTS.as_bytes(), false);
    }

    let mut root_files: Vec<String> = Vec::new();
    let mut seen_roots: HashSet<String> = HashSet::new();

    // Seed `additional_files` first so primary `files` take precedence on duplicate paths.
    for vf in extra_files.iter().chain(files.iter()) {
        let abs = mock_fs.resolve(&[vf.path.as_str()]);
        let parent = AbsoluteFsPath::new_unchecked(mock_fs.dirname_str(abs.as_str()));
        let _ = mock_fs.ensure_dir(&parent);
        let _ = mock_fs.write_file(&abs, vf.content.as_bytes(), false);

        let abs_str = abs.into_string();
        if !abs_str.contains("/node_modules/")
            && is_typescript_source_path(&abs_str)
            && seen_roots.insert(abs_str.clone())
        {
            root_files.push(abs_str);
        }
    }

    let host = NgCompilerHost::wrap(Arc::clone(&mock_fs), root_files, &ng_options);
    // MANDATORY TSRS SAFETY RULE #1: `create_single_threaded_program` sets
    // `single_threaded: Tristate::True` on `ProgramOptions`!
    let program = host.create_single_threaded_program(ng_options.ts_options);
    let adapter = host.create_adapter(program, &ng_options);
    let mut compiler = NgCompiler::new(program, Box::new(adapter), ng_options);

    run_compiler_and_collect(&mut compiler, &*mock_fs, Vec::new())
}

/// Compiles an Angular TypeScript project from disk given a path to `tsconfig.json` (or its
/// containing directory) using [`OsFileSystem`] and [`perform_compilation`].
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_project_on_disk(tsconfig_path: String) -> CompileResult {
    let os_fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());
    set_file_system(Arc::clone(&os_fs));

    let mut config = read_configuration_with_fs(&tsconfig_path, None, None, &os_fs);
    if !config.errors.is_empty() {
        let exit_code = exit_code_from_result(&config.errors);
        let diagnostics = deduplicate_napi_diagnostics(&config.errors, &*os_fs);
        return CompileResult {
            files: Vec::new(),
            diagnostics,
            exit_code,
        };
    }

    // Enable multi-core parallel parsing, binding, type-checking, and emit for disk projects!
    if config.ts_options.single_threaded == Tristate::Unknown {
        config.ts_options.single_threaded = Tristate::False;
    }
    config.ng_options.ts_options = P::new(config.ts_options.clone());

    let res = perform_compilation(
        PerformCompilationOptions::from_config(&config).with_fs(Arc::clone(&os_fs)),
    );
    let exit_code = exit_code_from_result(&res.diagnostics);
    let diagnostics = deduplicate_napi_diagnostics(&res.diagnostics, &*os_fs);
    let files = res
        .emit_result
        .as_ref()
        .map_or_else(Vec::new, collect_emitted_files);

    CompileResult {
        files,
        diagnostics,
        exit_code,
    }
}


/// Returns the `ngrs_napi` crate version.
#[napi]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// Reads pre-compiled workspace JavaScript files directly from a persisted `ngrs-cache.bin`
/// `NGRSNAP2` snapshot after validating watched file mtimes/sizes without instantiating TypeScript.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn read_snapshot_emitted_js(cache_root_dir: String, cache_key: String) -> Vec<EmittedFile> {
    program_napi::read_snapshot_emitted_js_impl(&cache_root_dir, &cache_key)
}

/// Immediately purges unused native allocator pages across the calling thread and Rayon worker pool
/// back to the operating system (`MADV_FREE_REUSABLE` / `MADV_DONTNEED` / `MEM_DECOMMIT`).
#[napi]
pub fn purge_memory() {
    mimalloc_tuning::purge_all_threads();
}

// ============================================================================
// Internal Helpers
// ============================================================================

fn parse_compilation_mode(mode: Option<&str>) -> CompilationMode {
    match mode.map(|m| m.trim().to_ascii_lowercase()).as_deref() {
        Some("partial") => CompilationMode::Partial,
        Some("experimental-local" | "local") => CompilationMode::Local,
        _ => CompilationMode::Full,
    }
}

fn parse_unknown_declaration_version_handling(
    raw: Option<&str>,
) -> Result<Option<UnknownDeclarationVersionHandling>, String> {
    let Some(val) = raw else {
        return Ok(None);
    };
    match val.trim().to_ascii_lowercase().as_str() {
        "ignore" => Ok(Some(UnknownDeclarationVersionHandling::Ignore)),
        "warn" => Ok(Some(UnknownDeclarationVersionHandling::Warn)),
        "error" => Ok(Some(UnknownDeclarationVersionHandling::Error)),
        _ => Err(val.to_owned()),
    }
}

fn extract_linker_error_location(
    err_msg: &str,
    source: &str,
) -> (Option<u32>, Option<u32>, Option<u32>) {
    let before_frame = err_msg.split("\n> ").next().unwrap_or(err_msg).trim_end();
    if let Some(without_paren) = before_frame.strip_suffix(')')
        && let Some((_, coords)) = without_paren.rsplit_once(" (")
        && let Some((line_str, col_str)) = coords.split_once(':')
        && let (Ok(line), Ok(col)) = (line_str.parse::<u32>(), col_str.parse::<u32>())
        && line >= 1
        && col >= 1
    {
        let starts = compute_ecma_line_starts(source);
        let line_idx = (line - 1) as usize;
        let start = starts.get(line_idx).map(|&line_start| {
            line_start
                .saturating_add(col - 1)
                .min(source.len() as u32)
        });
        return (Some(line), Some(col), start);
    }
    (None, None, None)
}

fn parse_view_encapsulation(encap: Option<&str>) -> ViewEncapsulation {
    match encap.map(|e| e.trim().to_ascii_lowercase()).as_deref() {
        Some("none" | "2") => ViewEncapsulation::None,
        Some("shadowdom" | "shadow-dom" | "shadow_dom" | "3") => ViewEncapsulation::ShadowDom,
        Some("experimentalisolatedshadowdom" | "isolatedshadowdom" | "4") => {
            ViewEncapsulation::ExperimentalIsolatedShadowDom
        }
        _ => ViewEncapsulation::Emulated,
    }
}

fn is_typescript_source_path(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("ts")
            || ext.eq_ignore_ascii_case("tsx")
            || ext.eq_ignore_ascii_case("mts")
            || ext.eq_ignore_ascii_case("cts")
    })
}

fn collect_deferred_blocks(nodes: &[R3Node]) -> Vec<DeferredBlock> {
    #[derive(Default)]
    struct Collector {
        blocks: Vec<DeferredBlock>,
    }

    impl RecursiveVisitor for Collector {
        fn visit_deferred_block(&mut self, deferred: &DeferredBlock) {
            self.blocks.push(deferred.clone());
            walk_deferred_block(self, deferred);
        }
    }

    let mut collector = Collector::default();
    walk_nodes(&mut collector, nodes);
    collector.blocks
}

fn deduplicate_napi_diagnostics(
    diags: &[NgDiagnostic],
    fs: &dyn FileSystem,
) -> Vec<NgrsDiagnostic> {
    let mut seen = HashSet::new();
    let mut diagnostics = Vec::new();
    for diag in diags {
        if diag.category == NgDiagnosticCategory::Message {
            continue;
        }
        let converted = napi_diagnostic_from_ng(diag, fs);
        let dedup_key = (
            converted.code,
            converted.file.clone(),
            converted.start,
            converted.length,
            converted.message.clone(),
            converted.related_information.clone(),
        );
        if seen.insert(dedup_key) {
            diagnostics.push(converted);
        }
    }
    diagnostics
}

fn run_compiler_and_collect(
    compiler: &mut NgCompiler,
    fs: &dyn FileSystem,
    mut extra_diags: Vec<NgDiagnostic>,
) -> CompileResult {
    let pre_emit_diags = compiler.get_diagnostics();
    let emit_result = compiler.emit();

    extra_diags.extend(pre_emit_diags);
    extra_diags.extend(emit_result.diagnostics.iter().cloned());

    let has_error = emit_result.emit_skipped
        || extra_diags
            .iter()
            .any(|d| d.category == NgDiagnosticCategory::Error);
    let diagnostics = deduplicate_napi_diagnostics(&extra_diags, fs);
    let files = collect_emitted_files(&emit_result);
    let exit_code = i32::from(has_error);

    CompileResult {
        files,
        diagnostics,
        exit_code,
    }
}

fn collect_emitted_files(emit_result: &NgEmitResult) -> Vec<EmittedFile> {
    let mut out = Vec::new();
    let mut consumed_dts: HashSet<String> = HashSet::new();

    for (js_path, js_code) in emit_result.js_files() {
        let dts_path = matching_dts_path(js_path);
        let dts = emit_result.get(&dts_path).map(|text| {
            consumed_dts.insert(dts_path);
            text.to_owned()
        });
        let map_path = format!("{js_path}.map");
        let js = if let Some(map_json) = emit_result.get(&map_path)
            && !js_code.contains("sourceMappingURL=")
        {
            attach_inline_source_map_json(js_code, map_json)
        } else {
            js_code.to_owned()
        };
        out.push(EmittedFile {
            path: js_path.to_owned(),
            js,
            dts,
        });
    }

    for (dts_path, dts_code) in emit_result.dts_files() {
        if !consumed_dts.contains(dts_path) {
            out.push(EmittedFile {
                path: dts_path.to_owned(),
                js: String::new(),
                dts: Some(dts_code.to_owned()),
            });
        }
    }

    out
}

fn matching_dts_path(js_path: &str) -> String {
    if let Some(stem) = js_path.strip_suffix(".mjs") {
        format!("{stem}.d.mts")
    } else if let Some(stem) = js_path.strip_suffix(".cjs") {
        format!("{stem}.d.cts")
    } else if let Some(stem) = js_path.strip_suffix(".js") {
        format!("{stem}.d.ts")
    } else {
        format!("{js_path}.d.ts")
    }
}

fn napi_diagnostic_from_parse_error(err: &ParseError, code: i32) -> NgrsDiagnostic {
    let start = err.span.start.offset as u32;
    let end = err.span.end.offset as u32;
    let mut length = end.saturating_sub(start);
    if length == 0 && err.span.start.offset < err.span.start.file.content.len() {
        length = 1;
    }

    let message = match &err.related_error {
        Some(rel) => format!("{}\n  {rel}", err.msg),
        None => err.msg.clone(),
    };
    let category = match err.level {
        ParseErrorLevel::Warning => "warning".to_owned(),
        ParseErrorLevel::Error => "error".to_owned(),
    };
    let file = (!err.span.start.file.url.is_empty()).then(|| err.span.start.file.url.clone());

    let src_text = &err.span.start.file.content;
    let line_starts = compute_ecma_line_starts(src_text);
    let (_, _, character, char_len, line_text) =
        compute_source_line_details(src_text, &line_starts, start, Some(length));

    NgrsDiagnostic {
        code,
        category,
        message,
        file,
        start: Some(start),
        length: char_len.or(Some(length)),
        line: Some(err.span.start.line.saturating_add(1)),
        column: Some(err.span.start.col.saturating_add(1)),
        character,
        line_text,
        source: Some("ngtsc".to_owned()),
        plugin: Some("angular-compiler".to_owned()),
        related_information: None,
    }
}

fn compute_source_line_details(
    text: &str,
    line_starts: &[u32],
    start_byte: u32,
    byte_length: Option<u32>,
) -> (
    Option<u32>,
    Option<u32>,
    Option<u32>,
    Option<u32>,
    Option<String>,
) {
    let text_len = text.len() as u32;
    let clamped = start_byte.min(text_len) as usize;
    let mut safe_start = clamped;
    while safe_start > 0 && !text.is_char_boundary(safe_start) {
        safe_start -= 1;
    }
    let (line_idx, _) = position_to_line_and_byte_offset(safe_start as u32, line_starts);
    let line_start_byte = (line_starts[line_idx] as usize).min(text.len());
    let line_end_byte = line_starts
        .get(line_idx + 1)
        .map_or(text.len(), |&s| (s as usize).min(text.len()));
    let line_slice = &text[line_start_byte..line_end_byte];
    let clean_line = line_slice.trim_end_matches(['\r', '\n']);
    let prefix_end = safe_start.clamp(line_start_byte, line_start_byte + clean_line.len());
    let char_col0 = text[line_start_byte..prefix_end].encode_utf16().count() as u32;
    let char_len = byte_length.map(|bl| {
        if bl == 0 {
            return 0;
        }
        let raw_end = (safe_start + bl as usize).min(line_start_byte + clean_line.len());
        let mut safe_end = raw_end;
        while safe_end > prefix_end && !text.is_char_boundary(safe_end) {
            safe_end -= 1;
        }
        let u16_len = text[prefix_end..safe_end].encode_utf16().count() as u32;
        u16_len.max(1)
    });
    (
        Some((line_idx as u32).saturating_add(1)),
        Some(char_col0.saturating_add(1)),
        Some(char_col0),
        char_len,
        Some(clean_line.to_owned()),
    )
}

fn napi_related_info_from_ng(
    rel: &ngrs_ngtsc::diagnostics::NgRelatedInformation,
    fs: &dyn FileSystem,
) -> NgrsRelatedInformation {
    let file = rel
        .file
        .map(|sf| sf.file_name().to_owned())
        .or_else(|| rel.file_name.clone());
    let (line, column, character, char_len, line_text) = if let Some(sf) = rel.file {
        compute_source_line_details(
            sf.text(),
            sf.ecma_line_map(),
            rel.start,
            Some(rel.length),
        )
    } else if let Some(file_name) = &file
        && let Ok(text) = fs.read_file(&fs.resolve(&[file_name.as_str()]))
    {
        let starts = compute_ecma_line_starts(&text);
        compute_source_line_details(&text, &starts, rel.start, Some(rel.length))
    } else {
        (None, None, None, Some(rel.length), None)
    };

    NgrsRelatedInformation {
        message: rel.message_text.clone(),
        file,
        start: Some(rel.start),
        length: char_len.or(Some(rel.length)),
        line,
        column,
        character,
        line_text,
    }
}

fn napi_diagnostic_from_ng(diag: &NgDiagnostic, fs: &dyn FileSystem) -> NgrsDiagnostic {
    let file = diag
        .file
        .map(|sf| sf.file_name().to_owned())
        .or_else(|| diag.file_name.clone());

    let (line, column, character, char_len, line_text) = match diag.start {
        Some(pos) => {
            if let Some(sf) = diag.file {
                compute_source_line_details(sf.text(), sf.ecma_line_map(), pos, diag.length)
            } else if let Some(file_name) = &file
                && let Ok(text) = fs.read_file(&fs.resolve(&[file_name.as_str()]))
            {
                let starts = compute_ecma_line_starts(&text);
                compute_source_line_details(&text, &starts, pos, diag.length)
            } else {
                (None, None, None, diag.length, None)
            }
        }
        None => (None, None, None, diag.length, None),
    };

    let related_information = (!diag.related_information.is_empty()).then(|| {
        diag.related_information
            .iter()
            .map(|r| napi_related_info_from_ng(r, fs))
            .collect()
    });
    let source = (!diag.source.is_empty()).then(|| diag.source.to_owned());

    NgrsDiagnostic {
        code: diag.code,
        category: diag.category.as_str().to_owned(),
        message: diag.flatten_message(),
        file,
        start: diag.start,
        length: char_len.or(diag.length),
        line,
        column,
        character,
        line_text,
        source,
        plugin: Some("angular-compiler".to_owned()),
        related_information,
    }
}

