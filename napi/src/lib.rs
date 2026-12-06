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

mod disk_cache;
mod styles_pipeline;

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
use ngrs_ngtsc::sourcemaps::{RawSourceMap, SourceMapSegment, encode_vlq_mappings};
use ngrs_ngtsc::transform::CompilationMode;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_compiler::{CompilerHost, Program};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    compute_ecma_line_starts, position_to_line_and_byte_offset, tspath,
};
use tsrs_tsoptions::outputpaths::{self, ForceEmitPaths};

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

/// Inspection statistics for a workspace's single-file `.angular/cache/ngrs-cache.bin` store.
#[napi(object)]
#[derive(Debug, Clone, PartialEq)]
pub struct DiskCacheStats {
    pub file_path: String,
    pub entry_count: u32,
    pub file_size_bytes: f64,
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

/// Returns the resolved file path, entry count, and on-disk byte size of `ngrs-cache.bin`.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn disk_cache_stats(dir_or_root: String) -> DiskCacheStats {
    let (file_path, entry_count, file_size_bytes) =
        disk_cache::NativeDiskCache::open_for(&dir_or_root).stats();
    DiskCacheStats {
        file_path,
        entry_count,
        file_size_bytes: file_size_bytes as f64,
    }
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

/// Extracts `i18n` messages from an Angular HTML template and serializes them into `xlf`
/// (XLIFF 1.2, default), `xlf2` (XLIFF 2.0), or `xmb`.
#[napi(js_name = "extractI18nFromTemplate")]
#[allow(clippy::needless_pass_by_value)]
pub fn extract_i18n_from_template(
    html: String,
    format: Option<String>,
    locale: Option<String>,
) -> I18nResult {
    let serializer: Box<dyn Serializer> = match format
        .as_deref()
        .unwrap_or("xlf")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "xlf" | "xliff" | "xlf1" | "xliff1" => Box::new(Xliff),
        "xlf2" | "xliff2" => Box::new(Xliff2),
        "xmb" => Box::new(Xmb),
        other => {
            return I18nResult {
                bundle_content: String::new(),
                message_count: 0,
                diagnostics: vec![NgrsDiagnostic {
                    code: ng_error_code(ErrorCode::TemplateParseError),
                    category: NgDiagnosticCategory::Error.as_str().to_owned(),
                    message: format!(
                        "Unsupported i18n serialization format '{other}'. Expected 'xlf', 'xlf2', or 'xmb'."
                    ),
                    file: None,
                    start: None,
                    length: None,
                    line: None,
                    column: None,
                    character: None,
                    line_text: None,
                    source: Some("ngtsc".to_owned()),
                    plugin: Some("angular-compiler".to_owned()),
                    related_information: None,
                }],
            };
        }
    };

    let mut bundle = MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), locale, false);
    let parse_errors = bundle.update_from_template(&html, "template.html");

    let mut diagnostics = Vec::with_capacity(parse_errors.len());
    let mut has_errors = false;
    for err in &parse_errors {
        if err.level == ParseErrorLevel::Error {
            has_errors = true;
        }
        diagnostics.push(napi_diagnostic_from_parse_error(
            err,
            ng_error_code(ErrorCode::TemplateParseError),
        ));
    }

    if has_errors {
        return I18nResult {
            bundle_content: String::new(),
            message_count: 0,
            diagnostics,
        };
    }

    let unique_ids: HashSet<String> = bundle
        .get_messages()
        .iter()
        .map(|msg| serializer.digest(msg))
        .collect();
    let message_count = unique_ids.len() as u32;

    match bundle.write(serializer.as_ref(), None) {
        Ok(bundle_content) => I18nResult {
            bundle_content,
            message_count,
            diagnostics,
        },
        Err(err_msg) => {
            diagnostics.push(NgrsDiagnostic {
                code: ng_error_code(ErrorCode::TemplateParseError),
                category: NgDiagnosticCategory::Error.as_str().to_owned(),
                message: err_msg,
                file: Some("template.html".to_owned()),
                start: None,
                length: None,
                line: None,
                column: None,
                character: None,
                line_text: None,
                source: Some("ngtsc".to_owned()),
                plugin: Some("angular-compiler".to_owned()),
                related_information: None,
            });
            I18nResult {
                bundle_content: String::new(),
                message_count: 0,
                diagnostics,
            }
        }
    }
}

/// Extracts `i18n` messages across an entire Angular `tsconfig.json` project on disk and writes
/// the resulting translation bundle (`messages.xlf`, `messages.xmb`, etc.).
#[napi(js_name = "extractI18nForProject")]
#[allow(clippy::needless_pass_by_value)]
pub fn extract_i18n_for_project(
    tsconfig_path: String,
    options: Option<ExtractI18nOptions>,
) -> ProjectI18nResult {
    let opts = options.unwrap_or_default();
    let os_fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());
    set_file_system(Arc::clone(&os_fs));

    let fmt_for_ext = opts.format.as_deref().unwrap_or("xlf");
    let default_ext = if fmt_for_ext.eq_ignore_ascii_case("xmb") {
        "xmb"
    } else {
        "xlf"
    };
    let resolved_out_file = match (
        opts.output_path.filter(|s| !s.trim().is_empty()),
        opts.out_file.filter(|s| !s.trim().is_empty()),
    ) {
        (Some(out_dir), Some(out_name)) => {
            Some(os_fs.resolve(&[out_dir.as_str(), out_name.as_str()]).into_string())
        }
        (Some(out_dir), None) => Some(
            os_fs
                .resolve(&[out_dir.as_str(), &format!("messages.{default_ext}")])
                .into_string(),
        ),
        (None, Some(out_name)) => Some(out_name),
        (None, None) => None,
    };

    let ng_overrides = NgCompilerOptions {
        i18n_out_format: opts.format,
        i18n_out_locale: opts.locale,
        i18n_out_file: resolved_out_file,
        ..NgCompilerOptions::default()
    };

    let mut config = read_configuration_with_fs(
        &tsconfig_path,
        None,
        Some(&ng_overrides),
        &os_fs,
    );
    if !config.errors.is_empty() {
        let exit_code = exit_code_from_result(&config.errors);
        let diagnostics = deduplicate_napi_diagnostics(&config.errors, &*os_fs);
        return ProjectI18nResult {
            output_files: Vec::new(),
            diagnostics,
            exit_code,
        };
    }

    if config.ts_options.single_threaded == Tristate::Unknown {
        config.ts_options.single_threaded = Tristate::False;
    }
    config.ts_options.no_emit = Tristate::False;
    config.ng_options.ts_options = P::new(config.ts_options.clone());
    config.emit_flags = EmitFlags::I18nBundle;

    let res = perform_compilation(
        PerformCompilationOptions::from_config(&config).with_fs(Arc::clone(&os_fs)),
    );
    let exit_code = exit_code_from_result(&res.diagnostics);
    let diagnostics = deduplicate_napi_diagnostics(&res.diagnostics, &*os_fs);
    let output_files = res
        .emit_result
        .as_ref()
        .map_or_else(Vec::new, |er| er.emitted_files.keys().cloned().collect());

    ProjectI18nResult {
        output_files,
        diagnostics,
        exit_code,
    }
}

/// Fast pre-check returning `true` if `source` contains any `ɵɵngDeclare*` Angular partial
/// declaration function names and may require Ivy linking.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn needs_linking(path: String, source: String) -> bool {
    ngrs_ngtsc::linker::needs_linking(&path, &source)
}

/// Links partially compiled Angular Ivy declarations (`ɵɵngDeclareComponent`,
/// `ɵɵngDeclareDirective`, `ɵɵngDeclarePipe`, `ɵɵngDeclareInjectable`, `ɵɵngDeclareNgModule`,
/// `ɵɵngDeclareFactory`, etc.) in `.js`/`.mjs` files into full Ivy runtime definitions
/// (`ɵɵdefine*`).
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn link_file(
    path: String,
    source: String,
    options: Option<LinkerOptions>,
) -> LinkResult {
    let opts = options.unwrap_or_default();
    let file_opt = (!path.trim().is_empty()).then(|| path.clone());

    let version_handling = match parse_unknown_declaration_version_handling(
        opts.unknown_declaration_version_handling.as_deref(),
    ) {
        Ok(handling) => handling,
        Err(bad_value) => {
            return LinkResult {
                code: source,
                source_map: None,
                linked: false,
                diagnostics: vec![NgrsDiagnostic {
                    code: DEFAULT_ERROR_CODE,
                    category: NgDiagnosticCategory::Error.as_str().to_owned(),
                    message: format!(
                        "Unsupported unknownDeclarationVersionHandling '{bad_value}'. Expected 'ignore', 'warn', or 'error'."
                    ),
                    file: file_opt,
                    start: None,
                    length: None,
                    line: None,
                    column: None,
                    character: None,
                    line_text: None,
                    source: None,
                    plugin: None,
                    related_information: None,
                }],
            };
        }
    };

    let optimize_bundling = opts.optimize_for_bundling.unwrap_or(false);
    let can_optimize_without_linking = optimize_bundling
        && (path.replace('\\', "/").contains("/node_modules/@angular/")
            || source.contains("setClassMetadata")
            || source.contains("setClassDebugInfo")
            || source.contains("static ɵ")
            || source.contains("InjectionToken"));

    if file_opt.is_some()
        && !can_optimize_without_linking
        && !ngrs_ngtsc::linker::needs_linking(&path, &source)
        && !source.contains("\\u0275")
    {
        return LinkResult {
            code: source,
            source_map: None,
            linked: false,
            diagnostics: Vec::new(),
        };
    }

    let os_fs: Arc<dyn ReadonlyFileSystem> = Arc::new(OsFileSystem::new());
    let logger = Arc::new(MockLogger::new());
    let mut plugin_opts =
        LinkerPluginOptions::new(os_fs, Arc::clone(&logger) as Arc<dyn Logger>);
    plugin_opts.source_mapping = opts.source_mapping;
    plugin_opts.linker_jit_mode = opts.linker_jit_mode;
    plugin_opts.unknown_declaration_version_handling = version_handling;
    plugin_opts.optimize_for_bundling = opts.optimize_for_bundling.unwrap_or(false);
    plugin_opts.enable_css_var_namespacing = opts.enable_css_var_namespacing;

    let link_outcome = ngrs_ngtsc::linker::link_file_to_json(&path, &source, &plugin_opts);
    let recorded_logs = logger.logs();

    let mut diagnostics =
        Vec::with_capacity(recorded_logs.warn.len() + recorded_logs.error.len() + 1);
    for warn_parts in recorded_logs.warn {
        diagnostics.push(NgrsDiagnostic {
            code: DEFAULT_ERROR_CODE,
            category: NgDiagnosticCategory::Warning.as_str().to_owned(),
            message: warn_parts.join(" "),
            file: file_opt.clone(),
            start: None,
            length: None,
            line: None,
            column: None,
            character: None,
            line_text: None,
            source: None,
            plugin: None,
            related_information: None,
        });
    }
    for err_parts in recorded_logs.error {
        diagnostics.push(NgrsDiagnostic {
            code: DEFAULT_ERROR_CODE,
            category: NgDiagnosticCategory::Error.as_str().to_owned(),
            message: err_parts.join(" "),
            file: file_opt.clone(),
            start: None,
            length: None,
            line: None,
            column: None,
            character: None,
            line_text: None,
            source: None,
            plugin: None,
            related_information: None,
        });
    }

    match link_outcome {
        Ok(res) => LinkResult {
            code: res.code,
            source_map: res.map_json,
            linked: res.has_linked_declarations,
            diagnostics,
        },
        Err(err) => {
            let err_text = err.to_string();
            let (line, column, start) = extract_linker_error_location(&err_text, &source);
            let length = start.map(|s| u32::from((s as usize) < source.len()));
            diagnostics.push(NgrsDiagnostic {
                code: DEFAULT_ERROR_CODE,
                category: NgDiagnosticCategory::Error.as_str().to_owned(),
                message: err_text,
                file: file_opt,
                start,
                length,
                line,
                column,
                character: column.map(|c| c.saturating_sub(1)),
                line_text: None,
                source: None,
                plugin: None,
                related_information: None,
            });
            LinkResult {
                code: source,
                source_map: None,
                linked: false,
                diagnostics,
            }
        }
    }
}

/// Background libuv worker task executing [`link_file`] off the Node.js main thread so bundlers
/// (Rolldown / Vite) can link all `@angular/*` packages in parallel across CPU cores.
pub struct LinkFileAsyncTask {
    path: String,
    source: String,
    options: Option<LinkerOptions>,
}

#[napi]
impl napi::Task for LinkFileAsyncTask {
    type Output = LinkResult;
    type JsValue = LinkResult;

    fn compute(&mut self) -> napi::Result<Self::Output> {
        let _id_guard = tsrs_ast::use_id_blocks();
        let res = link_file(
            std::mem::take(&mut self.path),
            std::mem::take(&mut self.source),
            self.options.take(),
        );
        tsrs_core::ptr::release_own_arena();
        Ok(res)
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> napi::Result<Self::JsValue> {
        Ok(output)
    }
}

/// Asynchronous worker-pool variant of [`link_file`] returning `Promise<LinkResult>`.
#[napi]
pub fn link_file_async(
    path: String,
    source: String,
    options: Option<LinkerOptions>,
) -> napi::bindgen_prelude::AsyncTask<LinkFileAsyncTask> {
    napi::bindgen_prelude::AsyncTask::new(LinkFileAsyncTask {
        path,
        source,
        options,
    })
}

/// Dedicated Rayon thread pool for Partial-Ivy `link_files` batches so cold-build linking NEVER
/// contends with `tc_prog` type-checking running on `ngrs_ngtsc::worker_pool()`.
fn linker_worker_pool() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(4);
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("ngrs-linker-{i}"))
            .build()
            .expect("failed to build ngrs linker thread pool")
    })
}

/// Links a batch of `.js`/`.mjs` files in parallel across all CPU cores via Rayon using
/// Longest-Processing-Time-First (`LPT`) work-stealing (`with_max_len(1)`) while preserving input order.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn link_files(
    files: Vec<VirtualFile>,
    options: Option<LinkerOptions>,
) -> Vec<LinkResult> {
    use rayon::prelude::*;
    if files.len() <= 1 {
        return files
            .into_iter()
            .map(|f| link_file(f.path, f.content, options.clone()))
            .collect();
    }
    let mut indexed: Vec<(usize, VirtualFile)> = files.into_iter().enumerate().collect();
    indexed.sort_unstable_by(|a, b| b.1.content.len().cmp(&a.1.content.len()));
    let mut ordered_results: Vec<(usize, LinkResult)> = linker_worker_pool().install(|| {
        indexed
            .into_par_iter()
            .with_max_len(1)
            .map(|(orig_idx, f)| {
                let _id_guard = tsrs_ast::use_id_blocks();
                let res = link_file(f.path, f.content, options.clone());
                tsrs_core::ptr::release_own_arena();
                (orig_idx, res)
            })
            .collect()
    });
    ordered_results.sort_unstable_by_key(|(orig_idx, _)| *orig_idx);
    ordered_results.into_iter().map(|(_, r)| r).collect()
}

/// Background multi-core Rayon task executing [`link_files`] across all CPU cores off the Node.js
/// main thread.
pub struct LinkFilesAsyncTask {
    files: Vec<VirtualFile>,
    options: Option<LinkerOptions>,
}

#[napi]
impl napi::Task for LinkFilesAsyncTask {
    type Output = Vec<LinkResult>;
    type JsValue = Vec<LinkResult>;

    fn compute(&mut self) -> napi::Result<Self::Output> {
        Ok(link_files(
            std::mem::take(&mut self.files),
            self.options.take(),
        ))
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> napi::Result<Self::JsValue> {
        Ok(output)
    }
}

/// Asynchronous multi-core Rayon variant of [`link_files`] returning `Promise<LinkResult[]>`.
#[napi]
pub fn link_files_async(
    files: Vec<VirtualFile>,
    options: Option<LinkerOptions>,
) -> napi::bindgen_prelude::AsyncTask<LinkFilesAsyncTask> {
    napi::bindgen_prelude::AsyncTask::new(LinkFilesAsyncTask { files, options })
}

/// Returns the `ngrs_napi` crate version.
#[napi]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// Immediately purges unused native allocator pages across the calling thread and Rayon worker pool
/// back to the operating system (`MADV_FREE_REUSABLE` / `MADV_DONTNEED` / `MEM_DECOMMIT`).
#[napi]
pub fn purge_memory() {
    mimalloc_tuning::purge_all_threads();
}

#[derive(Debug, Default)]
struct SharedSassFsCache {
    files: RwLock<FxHashMap<PathBuf, Arc<[u8]>>>,
    is_file: RwLock<FxHashMap<PathBuf, bool>>,
    is_dir: RwLock<FxHashMap<PathBuf, bool>>,
    canon: RwLock<FxHashMap<PathBuf, PathBuf>>,
}

impl SharedSassFsCache {
    fn check_is_dir(&self, path: &Path) -> bool {
        if let Some(&hit) = self.is_dir.read().unwrap().get(path) {
            return hit;
        }
        let val = path.is_dir();
        self.is_dir.write().unwrap().insert(path.to_path_buf(), val);
        val
    }

    fn check_is_file(&self, path: &Path) -> bool {
        if let Some(&hit) = self.is_file.read().unwrap().get(path) {
            return hit;
        }
        let val = path.is_file();
        self.is_file.write().unwrap().insert(path.to_path_buf(), val);
        val
    }

    fn read_bytes(&self, path: &Path) -> std::io::Result<Arc<[u8]>> {
        if let Some(hit) = self.files.read().unwrap().get(path) {
            return Ok(Arc::clone(hit));
        }
        let bytes: Arc<[u8]> = Arc::from(std::fs::read(path)?);
        self.files
            .write()
            .unwrap()
            .insert(path.to_path_buf(), Arc::clone(&bytes));
        Ok(bytes)
    }

    fn canonicalize_cached(&self, path: &Path) -> std::io::Result<PathBuf> {
        if let Some(hit) = self.canon.read().unwrap().get(path) {
            return Ok(hit.clone());
        }
        let real = std::fs::canonicalize(path)?;
        self.canon
            .write()
            .unwrap()
            .insert(path.to_path_buf(), real.clone());
        Ok(real)
    }
}

fn normalize_sass_fs_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    let Some(s) = path.to_str() else {
        return std::borrow::Cow::Borrowed(path);
    };
    if s.contains("/node_modules/~") || s.contains("\\node_modules\\~") {
        let replaced = s
            .replace("/node_modules/~", "/node_modules/")
            .replace("\\node_modules\\~", "\\node_modules\\");
        return std::borrow::Cow::Owned(PathBuf::from(replaced));
    }
    std::borrow::Cow::Borrowed(path)
}

fn push_unique_path(paths: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !paths.contains(&candidate) {
        paths.push(candidate);
    }
}

fn collect_sass_load_paths(
    entry_file: Option<&Path>,
    explicit_load_paths: Option<&[String]>,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(parent) = entry_file.and_then(Path::parent) {
        if !parent.as_os_str().is_empty() {
            push_unique_path(&mut out, parent.to_path_buf());
        }
    }
    if let Some(paths) = explicit_load_paths {
        for raw in paths {
            if !raw.is_empty() {
                push_unique_path(&mut out, PathBuf::from(raw));
            }
        }
    }

    let mut roots_to_walk: Vec<PathBuf> = Vec::new();
    if let Some(parent) = entry_file.and_then(Path::parent) {
        if !parent.as_os_str().is_empty() {
            roots_to_walk.push(parent.to_path_buf());
        }
    }
    if let Some(paths) = explicit_load_paths {
        if let Some(first) = paths.first() {
            let pb = PathBuf::from(first);
            if !roots_to_walk.contains(&pb) {
                roots_to_walk.push(pb);
            }
        }
    }
    if roots_to_walk.is_empty() {
        if let Ok(cwd) = std::env::current_dir() {
            roots_to_walk.push(cwd);
        }
    }

    for start in &roots_to_walk {
        let mut cursor: Option<&Path> = Some(start.as_path());
        while let Some(dir) = cursor {
            let nm = dir.join("node_modules");
            if nm.is_dir() {
                push_unique_path(&mut out, nm);
            }
            cursor = dir.parent();
        }
    }

    out
}

fn normalize_lexical_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn relative_posix_path(from_dir: &Path, to_path: &Path) -> Option<String> {
    let from_norm = normalize_lexical_path(from_dir);
    let to_norm = normalize_lexical_path(to_path);
    let from_comps: Vec<_> = from_norm.components().collect();
    let to_comps: Vec<_> = to_norm.components().collect();

    if from_comps.first() != to_comps.first() {
        return None;
    }

    let mut common = 0usize;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }

    let mut parts: Vec<String> = Vec::new();
    for _ in common..from_comps.len() {
        parts.push("..".to_owned());
    }
    for comp in &to_comps[common..] {
        parts.push(comp.as_os_str().to_string_lossy().into_owned());
    }
    if parts.is_empty() {
        return Some(".".to_owned());
    }
    let joined = parts.join("/");
    if joined.starts_with('.') {
        Some(joined)
    } else {
        Some(format!("./{joined}"))
    }
}

fn contains_ascii_url_call(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    for i in 0..=bytes.len() - 4 {
        if bytes[i].eq_ignore_ascii_case(&b'u')
            && bytes[i + 1].eq_ignore_ascii_case(&b'r')
            && bytes[i + 2].eq_ignore_ascii_case(&b'l')
            && bytes[i + 3] == b'('
        {
            return true;
        }
    }
    false
}

fn should_skip_sass_url_rebase(unquoted: &str) -> bool {
    let trimmed = unquoted.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('#')
        || trimmed.starts_with('$')
        || trimmed.starts_with('~')
        || trimmed.contains("#{")
        || trimmed.contains("://")
    {
        return true;
    }
    let lower_prefix: String = trimmed.chars().take(12).map(|c| c.to_ascii_lowercase()).collect();
    lower_prefix.starts_with("data:")
        || lower_prefix.starts_with("http:")
        || lower_prefix.starts_with("https:")
        || lower_prefix.starts_with("blob:")
}

/// Rebases relative `url(...)` references inside a Sass partial located in `partial_dir` so they
/// resolve accurately relative to `root_dir` after `grass_compiler` flattens partials into a
/// single CSS output.
fn rebase_sass_partial_urls(src: &str, partial_dir: &Path, root_dir: &Path) -> Option<String> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out: Option<String> = None;
    let mut last_copied = 0usize;
    let mut i = 0usize;

    let is_ident_byte = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b >= 0x80;

    while i < len {
        let b = bytes[i];
        // Skip `/* ... */` block comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        // Skip `// ...` single-line Sass comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Skip standalone quoted strings outside `url(...)`
        if b == b'\'' || b == b'"' {
            let quote = b;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if i + 4 <= len
            && b.eq_ignore_ascii_case(&b'u')
            && bytes[i + 1].eq_ignore_ascii_case(&b'r')
            && bytes[i + 2].eq_ignore_ascii_case(&b'l')
            && bytes[i + 3] == b'('
            && (i == 0 || !is_ident_byte(bytes[i - 1]))
        {
            let args_start = i + 4;
            let mut j = args_start;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && (bytes[j] == b'\'' || bytes[j] == b'"') {
                let quote = bytes[j];
                let content_start = j + 1;
                let mut k = content_start;
                while k < len {
                    if bytes[k] == b'\\' {
                        k = (k + 2).min(len);
                        continue;
                    }
                    if bytes[k] == quote {
                        break;
                    }
                    k += 1;
                }
                if k < len && bytes[k] == quote {
                    let content_end = k;
                    let mut close = k + 1;
                    while close < len && bytes[close].is_ascii_whitespace() {
                        close += 1;
                    }
                    if close < len && bytes[close] == b')' {
                        let raw_inner = &src[content_start..content_end];
                        if !should_skip_sass_url_rebase(raw_inner) {
                            let split_idx = raw_inner.find(['?', '#']).unwrap_or(raw_inner.len());
                            let (clean_rel, suffix) = raw_inner.split_at(split_idx);
                            let target = partial_dir.join(clean_rel.trim());
                            if clean_rel.starts_with("./")
                                || clean_rel.starts_with("../")
                                || target.exists()
                            {
                                if let Some(rebased) = relative_posix_path(root_dir, &target) {
                                    let buf = out.get_or_insert_with(|| {
                                        String::with_capacity(src.len() + 32)
                                    });
                                    buf.push_str(&src[last_copied..content_start]);
                                    buf.push_str(&rebased);
                                    buf.push_str(suffix);
                                    last_copied = content_end;
                                }
                            }
                        }
                        i = close + 1;
                        continue;
                    }
                }
            } else {
                let content_start = j;
                let mut k = content_start;
                let mut valid = true;
                while k < len && bytes[k] != b')' {
                    if bytes[k] == b'\\' {
                        k = (k + 2).min(len);
                        continue;
                    }
                    if bytes[k] == b'(' || bytes[k] == b'\'' || bytes[k] == b'"' {
                        valid = false;
                        break;
                    }
                    k += 1;
                }
                if valid && k < len && bytes[k] == b')' {
                    let raw_inner = src[content_start..k].trim_end();
                    let content_end = content_start + raw_inner.len();
                    if !should_skip_sass_url_rebase(raw_inner) {
                        let split_idx = raw_inner.find(['?', '#']).unwrap_or(raw_inner.len());
                        let (clean_rel, suffix) = raw_inner.split_at(split_idx);
                        let target = partial_dir.join(clean_rel.trim());
                        if clean_rel.starts_with("./")
                            || clean_rel.starts_with("../")
                            || target.exists()
                        {
                            if let Some(rebased) = relative_posix_path(root_dir, &target) {
                                let buf = out
                                    .get_or_insert_with(|| String::with_capacity(src.len() + 32));
                                buf.push_str(&src[last_copied..content_start]);
                                buf.push_str(&rebased);
                                buf.push_str(suffix);
                                last_copied = content_end;
                            }
                        }
                    }
                    i = k + 1;
                    continue;
                }
            }
        }

        i += 1;
    }

    if let Some(mut buf) = out {
        buf.push_str(&src[last_copied..]);
        Some(buf)
    } else {
        None
    }
}

#[derive(Debug, Default)]
struct TrackingSassFs {
    loaded: Mutex<IndexSet<String>>,
    shared_cache: Option<Arc<SharedSassFsCache>>,
    track_partials: bool,
    root_dir: Option<PathBuf>,
    load_paths: Vec<PathBuf>,
    known_import_dirs: Mutex<Vec<PathBuf>>,
    entry_override: Option<(PathBuf, Vec<u8>)>,
}

impl TrackingSassFs {
    fn seed_known_dirs(
        root_dir: Option<&Path>,
        shared_cache: Option<&SharedSassFsCache>,
    ) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(dir) = root_dir {
            if !dir.as_os_str().is_empty() {
                push_unique_path(&mut dirs, dir.to_path_buf());
                let canon_res = if let Some(c) = shared_cache {
                    c.canonicalize_cached(dir)
                } else {
                    std::fs::canonicalize(dir)
                };
                if let Ok(canon) = canon_res {
                    push_unique_path(&mut dirs, canon);
                }
            }
        }
        dirs.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
        dirs
    }

    fn canonicalize_dir_with_ancestor(
        dir: &Path,
        shared_cache: Option<&SharedSassFsCache>,
    ) -> PathBuf {
        let mut cur = dir;
        let mut suffix: Vec<std::ffi::OsString> = Vec::new();
        loop {
            let res = if let Some(c) = shared_cache {
                c.canonicalize_cached(cur)
            } else {
                std::fs::canonicalize(cur)
            };
            if let Ok(mut real) = res {
                for comp in suffix.into_iter().rev() {
                    real.push(comp);
                }
                return real;
            }
            let Some(name) = cur.file_name() else {
                return dir.to_path_buf();
            };
            suffix.push(name.to_os_string());
            let Some(parent) = cur.parent() else {
                return dir.to_path_buf();
            };
            if parent.as_os_str().is_empty() {
                return dir.to_path_buf();
            }
            cur = parent;
        }
    }

    fn new_configured(
        shared_cache: Option<Arc<SharedSassFsCache>>,
        track_partials: bool,
        root_dir: Option<PathBuf>,
        load_paths: Vec<PathBuf>,
        entry_override: Option<(PathBuf, Vec<u8>)>,
    ) -> Self {
        let canon_root_dir = root_dir
            .as_deref()
            .map(|d| Self::canonicalize_dir_with_ancestor(d, shared_cache.as_deref()));
        let mut known = Self::seed_known_dirs(root_dir.as_deref(), shared_cache.as_deref());
        if let Some(ref cr) = canon_root_dir {
            push_unique_path(&mut known, cr.clone());
            known.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
        }
        Self {
            loaded: Mutex::new(IndexSet::new()),
            shared_cache,
            track_partials,
            root_dir: canon_root_dir,
            load_paths,
            known_import_dirs: Mutex::new(known),
            entry_override,
        }
    }

    fn record_import_dir(&self, dir_opt: Option<&Path>) {
        let Some(dir) = dir_opt else {
            return;
        };
        if dir.as_os_str().is_empty() {
            return;
        }
        let mut guard = self.known_import_dirs.lock().unwrap();
        if guard.iter().any(|d| d == dir) {
            return;
        }
        let len = dir.as_os_str().len();
        let pos = guard
            .iter()
            .position(|d| d.as_os_str().len() < len)
            .unwrap_or(guard.len());
        guard.insert(pos, dir.to_path_buf());
    }

    fn check_file_direct(&self, path: &Path) -> bool {
        if let Some(ref c) = self.shared_cache {
            c.check_is_file(path)
        } else {
            path.is_file()
        }
    }

    fn resolve_file_path<'a>(&self, raw_path: &'a Path) -> std::borrow::Cow<'a, Path> {
        let norm_path = normalize_sass_fs_path(raw_path);
        if let Some((ref entry_path, _)) = self.entry_override {
            if norm_path.as_ref() == entry_path.as_path() {
                return norm_path;
            }
        }
        if self.check_file_direct(norm_path.as_ref()) {
            self.record_import_dir(norm_path.parent());
            return norm_path;
        }

        // `grass_compiler` 0.13.4 omits `load_paths` lookup when an `@use` / `@forward` / `@import`
        // specifier carries an explicit `.css`, `.scss`, or `.sass` extension (`visitor.rs:829-838`).
        // Fallback through `self.load_paths` here so `@use 'primeicons/primeicons.css'`,
        // `@use 'primeflex/primeflex.scss'`, and `@use 'node_modules/ckeditor5/dist/ckeditor5.css'`
        // resolve identically to `sass-embedded`!
        if !self.load_paths.is_empty()
            && norm_path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("css")
                        || ext.eq_ignore_ascii_case("scss")
                        || ext.eq_ignore_ascii_case("sass")
                })
            && !norm_path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.contains("..import"))
        {
            let mut rel_candidates: Vec<PathBuf> = Vec::new();
            if !norm_path.is_absolute() {
                rel_candidates.push(norm_path.as_ref().to_path_buf());
            } else {
                let dirs = self.known_import_dirs.lock().unwrap().clone();
                for dir in dirs {
                    if let Ok(rel) = norm_path.strip_prefix(&dir) {
                        if !rel.as_os_str().is_empty() {
                            push_unique_path(&mut rel_candidates, rel.to_path_buf());
                        }
                    }
                }
            }

            for rel in rel_candidates {
                let rel_lossy = rel.to_string_lossy();
                let trimmed_rel: &Path = if let Some(after_tilde) = rel_lossy.strip_prefix('~') {
                    Path::new(after_tilde.trim_start_matches(['/', '\\']))
                } else {
                    rel.as_path()
                };
                if trimmed_rel.as_os_str().is_empty() {
                    continue;
                }
                for lp in &self.load_paths {
                    let cand = lp.join(trimmed_rel);
                    let norm_cand = normalize_sass_fs_path(&cand);
                    if self.check_file_direct(norm_cand.as_ref()) {
                        let owned = norm_cand.into_owned();
                        self.record_import_dir(owned.parent());
                        return std::borrow::Cow::Owned(owned);
                    }
                }
            }
        }

        norm_path
    }
}

impl grass_compiler::Fs for TrackingSassFs {
    fn is_dir(&self, raw_path: &Path) -> bool {
        let norm_path = normalize_sass_fs_path(raw_path);
        let path = norm_path.as_ref();
        if let Some((ref entry_path, _)) = self.entry_override {
            if path == entry_path.as_path() {
                return false;
            }
        }
        if let Some(ref c) = self.shared_cache {
            return c.check_is_dir(path);
        }
        path.is_dir()
    }

    fn is_file(&self, raw_path: &Path) -> bool {
        let resolved = self.resolve_file_path(raw_path);
        let path = resolved.as_ref();
        if let Some((ref entry_path, _)) = self.entry_override {
            if path == entry_path.as_path() {
                return true;
            }
        }
        self.check_file_direct(path)
    }

    fn read(&self, raw_path: &Path) -> std::io::Result<Vec<u8>> {
        let resolved_path = self.resolve_file_path(raw_path);
        let path = resolved_path.as_ref();
        if let Some((ref entry_path, ref entry_bytes)) = self.entry_override {
            if path == entry_path.as_path() {
                return Ok(entry_bytes.clone());
            }
        }

        let mut bytes = if let Some(ref c) = self.shared_cache {
            c.read_bytes(path)?.to_vec()
        } else {
            std::fs::read(path)?
        };
        let resolved = if let Some(ref c) = self.shared_cache {
            c.canonicalize_cached(path)
                .unwrap_or_else(|_| path.to_path_buf())
        } else {
            std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
        };
        self.record_import_dir(resolved.parent());
        if self.track_partials || self.shared_cache.is_none() {
            let norm = normalize_forward_slashes(&resolved.to_string_lossy());
            self.loaded.lock().unwrap().insert(norm);
        }

        let partial_parent = resolved.parent().or_else(|| path.parent());
        if let (Some(root_dir), Some(partial_dir)) = (&self.root_dir, partial_parent) {
            if partial_dir != root_dir.as_path() && contains_ascii_url_call(&bytes) {
                if let Ok(src) = std::str::from_utf8(&bytes) {
                    if let Some(rebased) = rebase_sass_partial_urls(src, partial_dir, root_dir) {
                        bytes = rebased.into_bytes();
                    }
                }
            }
        }

        Ok(bytes)
    }

    fn canonicalize(&self, raw_path: &Path) -> std::io::Result<PathBuf> {
        let resolved = self.resolve_file_path(raw_path);
        let path = resolved.as_ref();
        if let Some((ref entry_path, _)) = self.entry_override {
            if path == entry_path.as_path() {
                return Ok(entry_path.clone());
            }
        }
        let canon = if let Some(ref c) = self.shared_cache {
            if !self.track_partials && path.is_absolute() {
                Ok(path.to_path_buf())
            } else {
                c.canonicalize_cached(path)
            }
        } else {
            std::fs::canonicalize(path)
        };
        if let Ok(ref real) = canon {
            self.record_import_dir(real.parent());
        }
        canon
    }
}

/// Compiles a `.scss` or `.sass` stylesheet file on disk to CSS using the pure-Rust
/// `grass_compiler` engine (avoiding loading `Dart2JS` `sass`).
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_sass(
    file_path: String,
    load_paths: Option<Vec<String>>,
    minify: Option<bool>,
) -> napi::Result<String> {
    let entry_path = Path::new(&file_path);
    let resolved_load_paths = collect_sass_load_paths(Some(entry_path), load_paths.as_deref());
    let tracking_fs = TrackingSassFs::new_configured(
        None,
        false,
        entry_path.parent().map(Path::to_path_buf),
        resolved_load_paths.clone(),
        None,
    );
    let style = if minify == Some(true) {
        grass_compiler::OutputStyle::Compressed
    } else {
        grass_compiler::OutputStyle::Expanded
    };
    let opts = grass_compiler::Options::default()
        .fs(&tracking_fs)
        .style(style)
        .logger(&grass_compiler::NullLogger)
        .load_paths(resolved_load_paths.as_slice());
    grass_compiler::from_path(&file_path, &opts)
        .map_err(|err| napi::Error::from_reason(err.to_string()))
}

#[derive(Debug, Default)]
struct CollectingSassLogger {
    warnings: Mutex<Vec<NgrsDiagnostic>>,
}

impl grass_compiler::Logger for CollectingSassLogger {
    fn debug(&self, _location: codemap::SpanLoc, _message: &str) {}

    fn warn(&self, location: codemap::SpanLoc, message: &str) {
        let file_name = location.file.name().to_owned();
        let norm_file = normalize_forward_slashes(&file_name);
        if norm_file.contains("/node_modules/") {
            return;
        }
        let line_0 = location.begin.line;
        let col_0 = location.begin.column as u32;
        let line_text = Some(location.file.source_line(line_0).trim_end_matches(['\r', '\n']).to_owned());
        self.warnings.lock().unwrap().push(NgrsDiagnostic {
            code: DEFAULT_ERROR_CODE,
            category: "warning".to_owned(),
            message: message.to_owned(),
            file: (!file_name.is_empty()).then_some(norm_file),
            start: None,
            length: Some(1),
            line: Some((line_0 as u32).saturating_add(1)),
            column: Some(col_0.saturating_add(1)),
            character: Some(col_0),
            line_text,
            source: Some("sass".to_owned()),
            plugin: Some("angular-sass".to_owned()),
            related_information: None,
        });
    }
}

fn find_matching_call_args<'a>(rest_after_open_paren: &'a str) -> Option<&'a str> {
    let mut depth = 1usize;
    let bytes = rest_after_open_paren.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' | b'"' => {
                let q = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == q {
                        break;
                    }
                    i += 1;
                }
            }
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest_after_open_paren[..i]);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level_comma_args(args_src: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let bytes = args_src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' | b'"' => {
                let q = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == q {
                        break;
                    }
                    i += 1;
                }
            }
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                out.push(args_src[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = args_src[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn collect_sass_deprecation_warnings_for_source(
    file_path: &str,
    source: &str,
    silence_deprecations: &[String],
) -> Vec<NgrsDiagnostic> {
    let norm_file = normalize_forward_slashes(file_path);
    if norm_file.is_empty() || norm_file.contains("/node_modules/") {
        return Vec::new();
    }
    let silence_global = silence_deprecations
        .iter()
        .any(|s| s == "global-builtin" || s == "import");
    let silence_color = silence_deprecations
        .iter()
        .any(|s| s == "color-functions");
    if silence_global && silence_color {
        return Vec::new();
    }

    const DEPRECATED_COLOR_FNS: &[(&str, &str)] = &[
        ("darken", "color.adjust"),
        ("lighten", "color.adjust"),
        ("saturate", "color.adjust"),
        ("desaturate", "color.adjust"),
        ("adjust-hue", "color.adjust"),
        ("opacify", "color.adjust"),
        ("fade-in", "color.adjust"),
        ("transparentize", "color.adjust"),
        ("fade-out", "color.adjust"),
        ("mix", "color.mix"),
    ];

    // Skip files defining custom `@function` overrides for the same name.
    let mut warnings = Vec::new();
    let line_starts = compute_ecma_line_starts(source);
    let bytes = source.as_bytes();
    let mut i = 0usize;
    let mut in_block_comment = false;

    while i < bytes.len() {
        if in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            in_block_comment = true;
            i += 2;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let q = bytes[i];
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if bytes[i].is_ascii_alphabetic() {
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            let valid_boundary = !prev.is_some_and(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'$' | b'@' | b'#')
            });
            let ident_start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
            {
                i += 1;
            }
            let ident = &source[ident_start..i];
            if valid_boundary
                && i < bytes.len()
                && bytes[i] == b'('
                && let Some(&(_, replacement)) =
                    DEPRECATED_COLOR_FNS.iter().find(|&&(name, _)| name == ident)
                && !source.contains(&format!("@function {ident}"))
                && let Some(args_raw) = find_matching_call_args(&source[i + 1..])
            {
                let args = split_top_level_comma_args(args_raw);
                // Require >= 2 arguments so 1-arg CSS `filter: saturate(50%)` is never flagged!
                if args.len() >= 2 {
                    let (line_idx, col_byte) =
                        position_to_line_and_byte_offset(ident_start as u32, &line_starts);
                    let line_start_byte = line_starts[line_idx] as usize;
                    let line_end_byte = line_starts
                        .get(line_idx + 1)
                        .map_or(source.len(), |&s| s as usize);
                    let raw_line = &source[line_start_byte..line_end_byte];
                    let clean_line = raw_line.trim_end_matches(['\r', '\n']).to_owned();
                    let char_col0 = source
                        [line_start_byte..line_start_byte + col_byte as usize]
                        .encode_utf16()
                        .count() as u32;
                    let line_1 = (line_idx as u32).saturating_add(1);

                    if !silence_global {
                        let global_note = format!(
                            "Global built-in functions are deprecated and will be removed in Dart Sass 3.0.0.\nUse {replacement} instead.\n\nMore info and automated migrator: https://sass-lang.com/d/import"
                        );
                        warnings.push(NgrsDiagnostic {
                            code: DEFAULT_ERROR_CODE,
                            category: "warning".to_owned(),
                            message: "Deprecation".to_owned(),
                            file: Some(norm_file.clone()),
                            start: Some(ident_start as u32),
                            length: Some(1),
                            line: Some(line_1),
                            column: Some(char_col0.saturating_add(1)),
                            character: Some(char_col0),
                            line_text: Some(clean_line.clone()),
                            source: Some("sass".to_owned()),
                            plugin: Some("angular-sass".to_owned()),
                            related_information: Some(vec![NgrsRelatedInformation {
                                message: global_note,
                                file: None,
                                start: None,
                                length: None,
                                line: None,
                                column: None,
                                character: None,
                                line_text: None,
                            }]),
                        });
                    }

                    if !silence_color && ident != "mix" {
                        let amount_arg = args[1];
                        let suggestion_lines = match ident {
                            "darken" => format!(
                                "color.scale($color, $lightness: -{amount_arg})\ncolor.adjust($color, $lightness: -{amount_arg})"
                            ),
                            "lighten" => format!(
                                "color.scale($color, $lightness: {amount_arg})\ncolor.adjust($color, $lightness: {amount_arg})"
                            ),
                            "saturate" => format!(
                                "color.scale($color, $saturation: {amount_arg})\ncolor.adjust($color, $saturation: {amount_arg})"
                            ),
                            "desaturate" => format!(
                                "color.scale($color, $saturation: -{amount_arg})\ncolor.adjust($color, $saturation: -{amount_arg})"
                            ),
                            "adjust-hue" => format!("color.adjust($color, $hue: {amount_arg})"),
                            "opacify" | "fade-in" => format!(
                                "color.scale($color, $alpha: {amount_arg})\ncolor.adjust($color, $alpha: {amount_arg})"
                            ),
                            "transparentize" | "fade-out" => format!(
                                "color.scale($color, $alpha: -{amount_arg})\ncolor.adjust($color, $alpha: -{amount_arg})"
                            ),
                            _ => format!("{replacement}($color, {amount_arg})"),
                        };
                        let color_note = format!(
                            "{ident}() is deprecated. Suggestions:\n\n{suggestion_lines}\n\nMore info: https://sass-lang.com/d/color-functions"
                        );
                        warnings.push(NgrsDiagnostic {
                            code: DEFAULT_ERROR_CODE,
                            category: "warning".to_owned(),
                            message: "Deprecation".to_owned(),
                            file: Some(norm_file.clone()),
                            start: Some(ident_start as u32),
                            length: Some(1),
                            line: Some(line_1),
                            column: Some(char_col0.saturating_add(1)),
                            character: Some(char_col0),
                            line_text: Some(clean_line),
                            source: Some("sass".to_owned()),
                            plugin: Some("angular-sass".to_owned()),
                            related_information: Some(vec![NgrsRelatedInformation {
                                message: color_note,
                                file: None,
                                start: None,
                                length: None,
                                line: None,
                                column: None,
                                character: None,
                                line_text: None,
                            }]),
                        });
                    }
                }
            }
            continue;
        }
        i += 1;
    }

    warnings
}

fn collect_all_sass_warnings_for_compilation(
    entry_file: &str,
    entry_source_opt: Option<&str>,
    loaded_files: &[String],
    logger_warnings: Vec<NgrsDiagnostic>,
    silence_deprecations: &[String],
) -> Vec<NgrsDiagnostic> {
    let mut out = logger_warnings;
    let mut scanned = FxHashSet::default();
    let norm_entry = normalize_forward_slashes(entry_file);
    if !norm_entry.is_empty() && scanned.insert(norm_entry.clone()) {
        if let Some(src) = entry_source_opt {
            out.extend(collect_sass_deprecation_warnings_for_source(
                &norm_entry,
                src,
                silence_deprecations,
            ));
        } else if let Ok(src) = std::fs::read_to_string(entry_file) {
            out.extend(collect_sass_deprecation_warnings_for_source(
                &norm_entry,
                &src,
                silence_deprecations,
            ));
        }
    }
    for loaded in loaded_files {
        let norm_loaded = normalize_forward_slashes(loaded);
        if !norm_loaded.contains("/node_modules/")
            && scanned.insert(norm_loaded.clone())
            && let Ok(src) = std::fs::read_to_string(loaded)
        {
            out.extend(collect_sass_deprecation_warnings_for_source(
                &norm_loaded,
                &src,
                silence_deprecations,
            ));
        }
    }
    out
}

/// Compiles a `.scss` or `.sass` stylesheet file on disk to CSS and returns all resolved file
/// paths read during compilation (`@use` / `@forward` / `@import` partials) for Vite HMR tracking.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_sass_with_deps(
    file_path: String,
    load_paths: Option<Vec<String>>,
    minify: Option<bool>,
) -> napi::Result<SassResult> {
    let entry_path = Path::new(&file_path);
    let resolved_load_paths = collect_sass_load_paths(Some(entry_path), load_paths.as_deref());
    let tracking_fs = TrackingSassFs::new_configured(
        None,
        true,
        entry_path.parent().map(Path::to_path_buf),
        resolved_load_paths.clone(),
        None,
    );
    let style = if minify == Some(true) {
        grass_compiler::OutputStyle::Compressed
    } else {
        grass_compiler::OutputStyle::Expanded
    };
    let sass_logger = CollectingSassLogger::default();
    let opts = grass_compiler::Options::default()
        .fs(&tracking_fs)
        .style(style)
        .logger(&sass_logger)
        .load_paths(resolved_load_paths.as_slice());
    let css = grass_compiler::from_path(&file_path, &opts)
        .map_err(|err| napi::Error::from_reason(err.to_string()))?;
    let loaded_files: Vec<String> = tracking_fs.loaded.into_inner().unwrap().into_iter().collect();
    let warnings = collect_all_sass_warnings_for_compilation(
        &file_path,
        None,
        &loaded_files,
        sass_logger.warnings.into_inner().unwrap(),
        &[],
    );
    Ok(SassResult {
        css,
        loaded_files,
        warnings,
    })
}

/// Compiles an in-memory `.scss` or `.sass` source string associated with `file_path` (supporting
/// Vite `transform(raw, id)`, `additionalData`, and `<style lang="scss">` blocks) using pure-Rust
/// `grass_compiler`, returning compiled CSS and all resolved partial paths read from disk.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_sass_source_with_deps(
    source: String,
    file_path: String,
    load_paths: Option<Vec<String>>,
    minify: Option<bool>,
    indented: Option<bool>,
) -> napi::Result<SassResult> {
    let orig_path = Path::new(&file_path);
    let want_indented = indented.unwrap_or_else(|| {
        orig_path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sass"))
    });
    let expected_ext = if want_indented { "sass" } else { "scss" };
    let has_matching_ext = orig_path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(expected_ext));
    let effective_entry = if has_matching_ext {
        orig_path.to_path_buf()
    } else {
        PathBuf::from(format!("{file_path}.{expected_ext}"))
    };
    let root_dir = orig_path.parent().map(Path::to_path_buf);
    let resolved_load_paths = collect_sass_load_paths(Some(orig_path), load_paths.as_deref());
    let tracking_fs = TrackingSassFs::new_configured(
        None,
        true,
        root_dir,
        resolved_load_paths.clone(),
        Some((effective_entry.clone(), source.clone().into_bytes())),
    );
    let style = if minify == Some(true) {
        grass_compiler::OutputStyle::Compressed
    } else {
        grass_compiler::OutputStyle::Expanded
    };
    let syntax = if want_indented {
        grass_compiler::InputSyntax::Sass
    } else {
        grass_compiler::InputSyntax::Scss
    };
    let sass_logger = CollectingSassLogger::default();
    let opts = grass_compiler::Options::default()
        .fs(&tracking_fs)
        .style(style)
        .input_syntax(syntax)
        .logger(&sass_logger)
        .load_paths(resolved_load_paths.as_slice());
    let css = grass_compiler::from_path(&effective_entry, &opts)
        .map_err(|err| napi::Error::from_reason(err.to_string()))?;
    let loaded_files: Vec<String> = tracking_fs.loaded.into_inner().unwrap().into_iter().collect();
    let warnings = collect_all_sass_warnings_for_compilation(
        &file_path,
        Some(&source),
        &loaded_files,
        sass_logger.warnings.into_inner().unwrap(),
        &[],
    );
    Ok(SassResult {
        css,
        loaded_files,
        warnings,
    })
}

/// Compiles an inline `.scss` or `.sass` stylesheet string to CSS using pure-Rust `grass_compiler`.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_sass_string(
    source: String,
    load_paths: Option<Vec<String>>,
    minify: Option<bool>,
    indented: Option<bool>,
) -> napi::Result<String> {
    let resolved_load_paths = collect_sass_load_paths(None, load_paths.as_deref());
    let tracking_fs = TrackingSassFs::new_configured(
        None,
        false,
        None,
        resolved_load_paths.clone(),
        None,
    );
    let style = if minify == Some(true) {
        grass_compiler::OutputStyle::Compressed
    } else {
        grass_compiler::OutputStyle::Expanded
    };
    let syntax = if indented == Some(true) {
        grass_compiler::InputSyntax::Sass
    } else {
        grass_compiler::InputSyntax::Scss
    };
    let opts = grass_compiler::Options::default()
        .fs(&tracking_fs)
        .style(style)
        .input_syntax(syntax)
        .logger(&grass_compiler::NullLogger)
        .load_paths(resolved_load_paths.as_slice());
    grass_compiler::from_string(source, &opts)
        .map_err(|err| napi::Error::from_reason(err.to_string()))
}

#[napi(object)]
pub struct GlobalStyleBundleOptions {
    pub workspace_root: String,
    pub project_root: Option<String>,
    pub project_source_root: Option<String>,
    pub include_paths: Option<Vec<String>>,
    pub minify: Option<bool>,
    pub remove_special_comments: Option<bool>,
    pub asset_map: Option<HashMap<String, String>>,
}

/// Bundles one or more global `.scss`, `.sass`, or `.css` stylesheets (resolving `@use`, `@forward`,
/// and recursive plain-CSS `@import`s, rebasing relative `url(...)` assets, and optionally minifying)
/// 100% natively in Rust.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn bundle_global_style(
    files: Vec<String>,
    options: GlobalStyleBundleOptions,
) -> napi::Result<SassResult> {
    let input = styles_pipeline::GlobalStyleBundleInput {
        files,
        workspace_root: options.workspace_root,
        project_root: options.project_root,
        project_source_root: options.project_source_root,
        include_paths: options.include_paths.unwrap_or_default(),
        minify: options.minify.unwrap_or(false),
        remove_special_comments: options.remove_special_comments.unwrap_or(true),
        asset_map: options.asset_map.unwrap_or_default(),
    };
    styles_pipeline::bundle_global_style_native(&input).map_err(napi::Error::from_reason)
}

#[napi(object)]
pub struct InlineCriticalCssOptions {
    pub output_path: String,
    pub deploy_url: Option<String>,
    pub minify: Option<bool>,
    pub auto_csp: Option<bool>,
    pub stylesheets: Option<HashMap<String, String>>,
}

/// Extracts and inlines critical above-the-fold CSS (`:root`, matching elements, `@font-face`,
/// `@keyframes`, `@media`) into `html` and converts local `<link rel="stylesheet">` tags into
/// non-blocking `media="print"` links with `<noscript>` fallbacks and `ngCspNonce` / `ngCspMedia`
/// CSP support, 100% natively in Rust without `beasties` or `postcss`.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn inline_critical_css(html: String, options: InlineCriticalCssOptions) -> String {
    let input = styles_pipeline::CriticalCssInlineInput {
        html,
        output_path: options.output_path,
        deploy_url: options.deploy_url,
        minify: options.minify.unwrap_or(true),
        auto_csp: options.auto_csp.unwrap_or(false),
        stylesheets: options.stylesheets.unwrap_or_default(),
    };
    styles_pipeline::inline_critical_css_native(&input)
}

struct SendNgCompiler(Option<NgCompiler>);

// SAFETY: `SendNgCompiler` transfers exclusive ownership of `NgCompiler` between threads (never
// shared concurrently), adopting the current thread token before access or drop.
unsafe impl Send for SendNgCompiler {}

impl SendNgCompiler {
    fn new(compiler: NgCompiler) -> Self {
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

type DeferredTypecheckJoinResult = (SendNgCompiler, Vec<NgrsDiagnostic>, i32);
type DeferredTypecheckReceiverSlot =
    Arc<Mutex<Option<std::sync::mpsc::Receiver<DeferredTypecheckJoinResult>>>>;
type DeferredTypecheckOutcomeSlot =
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

    fn open_internal(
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
            {
                let sw_guard = self.sass_warnings.lock().unwrap();
                if !sw_guard.is_empty() {
                    let mut seen: FxHashSet<(i32, String, Option<String>, Option<u32>, Option<u32>)> =
                        diagnostics
                            .iter()
                            .map(|d| (d.code, d.message.clone(), d.file.clone(), d.line, d.column))
                            .collect();
                    for sw in sw_guard.values() {
                        for w in sw {
                            let key = (
                                w.code,
                                w.message.clone(),
                                w.file.clone(),
                                w.line,
                                w.column,
                            );
                            if seen.insert(key) {
                                diagnostics.push(w.clone());
                            }
                        }
                    }
                }
            }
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
        {
            let sw_guard = self.sass_warnings.lock().unwrap();
            if !sw_guard.is_empty() {
                let mut seen: FxHashSet<(i32, String, Option<String>, Option<u32>, Option<u32>)> =
                    diagnostics
                        .iter()
                        .map(|d| (d.code, d.message.clone(), d.file.clone(), d.line, d.column))
                        .collect();
                for sw in sw_guard.values() {
                    for w in sw {
                        let key = (
                            w.code,
                            w.message.clone(),
                            w.file.clone(),
                            w.line,
                            w.column,
                        );
                        if seen.insert(key) {
                            diagnostics.push(w.clone());
                        }
                    }
                }
            }
        }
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
        let Ok(mut snapshot) = serde_json::from_slice::<PersistedProgramSnapshot>(&raw_bytes)
        else {
            return false;
        };
        if snapshot.root_names != self.cached_config.root_names {
            return false;
        }

        let mut healed = false;
        for stamp in &mut snapshot.watched_files {
            let Some((cur_secs, cur_nanos, cur_size)) = stat_mtime_and_size(&stamp.path) else {
                return false;
            };
            if cur_secs == stamp.mtime_secs
                && cur_nanos == stamp.mtime_nanos
                && cur_size == stamp.size
            {
                continue;
            }
            if cur_size == stamp.size
                && let Some(ref expected_hash) = stamp.hash128
                && let Ok(bytes) = std::fs::read(&stamp.path)
                && fnv1a_128_bytes(&bytes) == *expected_hash
            {
                stamp.mtime_secs = cur_secs;
                stamp.mtime_nanos = cur_nanos;
                healed = true;
                continue;
            }
            return false;
        }

        if healed && let Ok(updated_bytes) = serde_json::to_vec(&snapshot) {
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
struct ProjectOverlayFileSystem {
    os_fs: Arc<OsFileSystem>,
    replacements: HashMap<AbsoluteFsPath, AbsoluteFsPath>,
    reverse_replacements: HashMap<AbsoluteFsPath, Vec<AbsoluteFsPath>>,
    memory_shims: Mutex<HashMap<AbsoluteFsPath, Vec<u8>>>,
    resource_overrides: Mutex<HashMap<AbsoluteFsPath, Vec<u8>>>,
}

impl ProjectOverlayFileSystem {
    fn new(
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
struct ProjectSourceFileCacheHost {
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

fn is_os_or_user_home_dir_str(path: &str) -> bool {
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
fn detect_workspace_root_for_tsconfig(tsconfig_path: &str, fs: &dyn FileSystem) -> Option<String> {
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

fn load_project_configuration(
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
    if let Some(ws_root) = effective_ws_root {
        config.ng_options.workspace_root = Some(ws_root);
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
struct WatchedFileStamp {
    path: String,
    mtime_secs: u64,
    mtime_nanos: u32,
    size: u64,
    hash128: Option<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PersistedEmittedSource {
    sf_name: String,
    js_out_path: String,
    js: String,
    map_json: Option<String>,
    dts: Option<String>,
    resources: Vec<String>,
    hmr_ids: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PersistedCompiledStyle {
    path: String,
    css: String,
    partials: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PersistedProgramSnapshot {
    root_names: Vec<String>,
    files: Vec<PersistedEmittedSource>,
    extra_outputs: Vec<EmittedFile>,
    compiled_styles: Vec<PersistedCompiledStyle>,
    diagnostics: Vec<NgrsDiagnostic>,
    watched_files: Vec<WatchedFileStamp>,
}

struct PendingProgramSnapshot {
    cache_root_dir: String,
    program_cache_key: String,
    root_names: Vec<String>,
    files: Vec<PersistedEmittedSource>,
    extra_outputs: Vec<EmittedFile>,
    compiled_styles: Vec<PersistedCompiledStyle>,
    candidate_watch_paths: Vec<String>,
}

fn append_windows_drive_case_variants(keys: &mut Vec<String>) {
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

fn compute_program_cache_key(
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

fn finalize_and_persist_snapshot(
    pending: PendingProgramSnapshot,
    diagnostics: &[NgrsDiagnostic],
) {
    let mut watched_files: Vec<WatchedFileStamp> =
        Vec::with_capacity(pending.candidate_watch_paths.len());
    for raw_p in pending.candidate_watch_paths {
        let Some((mtime_secs, mtime_nanos, size)) = stat_mtime_and_size(&raw_p) else {
            return;
        };
        let norm_p = normalize_forward_slashes(&raw_p);
        let hash128 = if !norm_p.contains("/node_modules/") && size <= 4 * 1024 * 1024 {
            std::fs::read(&raw_p)
                .ok()
                .map(|bytes| fnv1a_128_bytes(&bytes))
        } else {
            None
        };
        watched_files.push(WatchedFileStamp {
            path: raw_p,
            mtime_secs,
            mtime_nanos,
            size,
            hash128,
        });
    }

    let snapshot = PersistedProgramSnapshot {
        root_names: pending.root_names,
        files: pending.files,
        extra_outputs: pending.extra_outputs,
        compiled_styles: pending.compiled_styles,
        diagnostics: diagnostics.to_vec(),
        watched_files,
    };
    if let Ok(bytes) = serde_json::to_vec(&snapshot) {
        disk_cache::NativeDiskCache::open_for(&pending.cache_root_dir).set_bytes(
            "program",
            &pending.program_cache_key,
            &bytes,
        );
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct DiskSassCacheEntry {
    css: String,
    partials: Vec<(String, u64, u32, u64)>,
}

fn fnv1a_128_bytes(bytes: &[u8]) -> String {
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

fn fnv1a_128_hex(parts: &[&str]) -> String {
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

fn stat_mtime_and_size(path_str: &str) -> Option<(u64, u32, u64)> {
    let meta = std::fs::metadata(path_str).ok()?;
    let (secs, nanos) = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
    Some((secs, nanos, meta.len()))
}

#[allow(clippy::too_many_arguments)]
fn build_native_sass_resource_transform(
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

fn tsconfig_has_explicit_files(project_file: &AbsoluteFsPath, fs: &dyn FileSystem) -> bool {
    let Ok(raw) = fs.read_file(project_file) else {
        return false;
    };
    raw.contains("\"files\"")
}

fn resolve_project_path(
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

fn canonicalize_with_existing_ancestor(
    path: &AbsoluteFsPath,
    os_fs: &OsFileSystem,
) -> AbsoluteFsPath {
    if let Ok(real) = os_fs.realpath(path) {
        return real;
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
        if let Ok(real_ancestor) = os_fs.realpath(&current) {
            let mut rebuilt = real_ancestor.into_string();
            for seg in tail_segments.iter().rev() {
                rebuilt = os_fs.join_str(&rebuilt, &[seg.as_str()]);
            }
            return os_fs.resolve(&[rebuilt.as_str()]);
        }
    }
    path.clone()
}

fn strip_query_and_hash(raw: &str) -> &str {
    let without_query = raw.split('?').next().unwrap_or(raw);
    without_query
        .split('#')
        .next()
        .unwrap_or(without_query)
        .trim()
}

fn normalize_forward_slashes(path: &str) -> String {
    let forward = path.replace('\\', "/");
    if forward.len() > 1 {
        forward.trim_end_matches('/').to_owned()
    } else {
        forward
    }
}

fn push_unique_string(vec: &mut Vec<String>, item: String) {
    if !vec.contains(&item) {
        vec.push(item);
    }
}

fn extract_hmr_id_from_emitted_js(emitted_js: &str, class_name: &str) -> Option<String> {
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

fn percent_decode_str(encoded: &str) -> String {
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

fn fingerprint_source_text(content: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in content.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{}:{hash:016x}", content.len())
}

fn is_dts_file_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".d.ts") || lower.ends_with(".d.mts") || lower.ends_with(".d.cts")
}

fn is_non_dts_ts_source_path(path: &str) -> bool {
    !is_dts_file_path(path) && is_typescript_source_path(path)
}

fn is_component_resource_path(path: &str) -> bool {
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

fn default_stem_js_path(ts_path: &str) -> String {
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

fn compute_source_js_output_path(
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

fn build_source_map_json(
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

fn attach_inline_source_map_json(js_code: &str, map_json: &str) -> String {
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
        line: Some((err.span.start.line as u32).saturating_add(1)),
        column: Some((err.span.start.col as u32).saturating_add(1)),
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
}

/// Runs the native Rust Angular Component & Template Linter (`ngrs lint`) in-process.
#[napi]
pub fn lint_project(options: Option<NapiLintOptions>) -> NapiLintReport {
    mimalloc_tuning::configure_once();
    ngrs_ngtsc::file_system::set_global_file_system(Arc::new(OsFileSystem::new()));
    let opts = options.unwrap_or_default();
    let workspace_root = opts
        .workspace_root
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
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
    let report = ngrs_ngtsc::lint::lint_project(&ngrs_ngtsc::lint::LintOptions {
        workspace_root,
        project_tsconfig: opts.project.map(PathBuf::from),
        fix: opts.fix.unwrap_or(false),
        max_warnings: opts.max_warnings.map(|n| n as usize),
        format: "json".to_owned(),
        rule_overrides,
    });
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
    ngrs_ngtsc::file_system::set_global_file_system(Arc::new(OsFileSystem::new()));
    let workspace_root = options
        .workspace_root
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let report = ngrs_ngtsc::migrate::migrate_project(&ngrs_ngtsc::migrate::MigrateOptions {
        workspace_root,
        project_tsconfig: options.project.map(PathBuf::from),
        schematic: options.schematic,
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

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn version_returns_cargo_pkg_version() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
        assert!(!version().is_empty());
    }

    #[test]
    fn shim_styles_scopes_selectors_host_and_keyframes() {
        let css = r"
            :host { display: block; }
            :host(.active) .label { font-weight: bold; }
            .btn { color: royalblue; animation: pulse 1s infinite; }
            @keyframes pulse { from { opacity: 1; } to { opacity: 0.5; } }
        ";
        let shimmed = shim_styles(
            css.to_owned(),
            "_ngcontent-ng-c42".to_owned(),
            "_nghost-ng-c42".to_owned(),
        );

        assert!(
            shimmed.contains("[_nghost-ng-c42]"),
            "expected shimmed :host attribute in:\n{shimmed}"
        );
        assert!(
            shimmed.contains(".btn[_ngcontent-ng-c42]"),
            "expected shimmed .btn selector in:\n{shimmed}"
        );
        assert!(
            shimmed.contains("_ngcontent-ng-c42_pulse"),
            "expected scoped @keyframes identifier in:\n{shimmed}"
        );
    }

    #[test]
    fn compile_template_supports_full_partial_local_encapsulation_and_diagnostics() {
        // 1. Full Ivy compilation with control flow, @defer, bindings, and emulated styles
        let res = compile_template(
            r#"
            @if (visible) {
                <button class="cta" (click)="increment()">Count: {{ count }}</button>
            }
            @defer {
                <p>Lazy details</p>
            }
            <ng-content select="[footer]"></ng-content>
            "#
            .to_owned(),
            "CounterComponent".to_owned(),
            "app-counter".to_owned(),
            Some(TemplateOptions {
                preserve_whitespaces: Some(false),
                encapsulation: Some("Emulated".to_owned()),
                styles: Some(vec![":host { display: inline-block; } .cta { color: red; }".to_owned()]),
                is_standalone: Some(true),
                compilation_mode: Some("full".to_owned()),
                ..TemplateOptions::default()
            }),
        );

        assert!(
            res.diagnostics.is_empty(),
            "expected zero diagnostics, got: {:#?}",
            res.diagnostics
        );
        assert!(res.js_code.contains("import * as i0 from '@angular/core';"));
        assert!(res.js_code.contains("CounterComponent.ɵcmp ="));
        assert!(res.js_code.contains("ɵɵdefineComponent"));
        assert!(res.js_code.contains("ɵɵconditional"));
        assert!(res.js_code.contains("ɵɵdefer"));
        assert!(res.js_code.contains("ngContentSelectors"));
        assert_eq!(res.styles.len(), 1);
        assert!(res.styles[0].contains("[_nghost-%COMP%]"));
        assert!(res.styles[0].contains(".cta[_ngcontent-%COMP%]"));

        // 2. Partial compilation mode (`ɵɵngDeclareComponent`) + ViewEncapsulation.None
        let partial_res = compile_template(
            "<span>{{ title }}</span>".to_owned(),
            "BadgeComponent".to_owned(),
            "lib-badge".to_owned(),
            Some(TemplateOptions {
                preserve_whitespaces: Some(true),
                encapsulation: Some("None".to_owned()),
                styles: Some(vec![".badge { padding: 4px; }".to_owned()]),
                is_standalone: Some(false),
                compilation_mode: Some("partial".to_owned()),
                ..TemplateOptions::default()
            }),
        );
        assert!(partial_res.diagnostics.is_empty());
        assert!(partial_res.js_code.contains("ɵɵngDeclareComponent"));
        assert!(partial_res.js_code.contains("preserveWhitespaces: true"));
        assert!(partial_res.js_code.contains("ViewEncapsulation.None"));
        assert_eq!(partial_res.styles, vec![".badge { padding: 4px; }".to_owned()]);

        // 3. Experimental-local mode (`ɵɵgetComponentDepsFactory`)
        let local_res = compile_template(
            "<custom-card></custom-card>".to_owned(),
            "ShellComponent".to_owned(),
            "app-shell".to_owned(),
            Some(TemplateOptions {
                compilation_mode: Some("experimental-local".to_owned()),
                ..TemplateOptions::default()
            }),
        );
        assert!(local_res.diagnostics.is_empty());
        assert!(local_res.js_code.contains("ɵɵdefineComponent"));
        assert!(local_res.js_code.contains("ɵɵgetComponentDepsFactory"));

        // 4. Malformed HTML template reports structured diagnostics with line/column
        let broken_res = compile_template(
            "<div>\n  <span>unclosed\n</div>".to_owned(),
            "BrokenComponent".to_owned(),
            "app-broken".to_owned(),
            None,
        );
        assert!(broken_res.js_code.is_empty());
        assert!(!broken_res.diagnostics.is_empty());
        let first = &broken_res.diagnostics[0];
        assert_eq!(first.category, "error");
        assert_eq!(first.code, ng_error_code(ErrorCode::TemplateParseError));
        assert_eq!(first.file.as_deref(), Some("BrokenComponent.html"));
        assert!(first.line.unwrap_or(0) >= 1);
        assert!(first.column.unwrap_or(0) >= 1);
    }

    #[test]
    fn transform_angular_files_in_full_partial_and_experimental_local_modes() {
        // 1. Full mode with multi-file component + pipe + external HTML/CSS via `additional_files`
        let full_res = transform_angular_files(
            vec![
                VirtualFile {
                    path: "/src/shout.pipe.ts".to_owned(),
                    content: r"
                        import { Pipe, PipeTransform } from '@angular/core';
                        @Pipe({ name: 'shout' })
                        export class ShoutPipe implements PipeTransform {
                            transform(v: string): string { return v.toUpperCase() + '!'; }
                        }
                    "
                    .to_owned(),
                },
                VirtualFile {
                    path: "/src/hero.component.ts".to_owned(),
                    content: r"
                        import { Component } from '@angular/core';
                        import { ShoutPipe } from './shout.pipe';
                        @Component({
                            selector: 'app-hero',
                            imports: [ShoutPipe],
                            templateUrl: './hero.component.html',
                            styleUrls: ['./hero.component.css'],
                        })
                        export class HeroComponent {
                            heading = 'Welcome';
                        }
                    "
                    .to_owned(),
                },
            ],
            Some(TransformOptions {
                compilation_mode: Some("full".to_owned()),
                source_map: Some(false),
                strict_templates: Some(true),
                additional_files: Some(vec![
                    VirtualFile {
                        path: "/src/hero.component.html".to_owned(),
                        content: "<h1>{{ heading | shout }}</h1>".to_owned(),
                    },
                    VirtualFile {
                        path: "/src/hero.component.css".to_owned(),
                        content: "h1 { color: teal; }".to_owned(),
                    },
                ]),
                ..TransformOptions::default()
            }),
        );

        assert_eq!(
            full_res.exit_code, 0,
            "unexpected diagnostics: {:#?}",
            full_res.diagnostics
        );
        assert!(full_res.diagnostics.is_empty());
        let hero_out = full_res
            .files
            .iter()
            .find(|f| f.path == "/src/hero.component.js")
            .expect("expected /src/hero.component.js");
        assert!(hero_out.js.contains("ɵɵdefineComponent"));
        assert!(hero_out.js.contains("dependencies: [ShoutPipe]"));
        assert!(hero_out.js.contains("h1[_ngcontent-%COMP%] { color: teal; }"));
        let hero_dts = hero_out.dts.as_deref().expect("expected .d.ts in full mode");
        assert!(hero_dts.contains("ɵɵComponentDeclaration<HeroComponent, \"app-hero\""));

        // 2. Partial linker mode (`ɵɵngDeclareComponent` + `ɵɵngDeclareFactory` + `.d.ts`)
        let partial_res = transform_angular_files(
            vec![VirtualFile {
                path: "/lib/card.component.ts".to_owned(),
                content: r"
                    import { Component, input } from '@angular/core';
                    @Component({
                        selector: 'ui-card',
                        template: '<article><h2>{{ title() }}</h2><ng-content/></article>',
                    })
                    export class UiCardComponent {
                        title = input.required<string>();
                    }
                "
                .to_owned(),
            }],
            Some(TransformOptions {
                compilation_mode: Some("partial".to_owned()),
                source_map: None,
                strict_templates: Some(true),
                additional_files: None,
                ..TransformOptions::default()
            }),
        );

        assert_eq!(
            partial_res.exit_code, 0,
            "unexpected partial diagnostics: {:#?}",
            partial_res.diagnostics
        );
        assert_eq!(partial_res.files.len(), 1);
        assert!(partial_res.files[0].js.contains("ɵɵngDeclareFactory"));
        assert!(partial_res.files[0].js.contains("ɵɵngDeclareComponent"));
        assert!(
            partial_res.files[0]
                .dts
                .as_deref()
                .unwrap_or_default()
                .contains("ɵɵComponentDeclaration<UiCardComponent, \"ui-card\"")
        );

        // 3. Experimental-local mode (single-file fast transform with unresolved external imports!)
        let local_res = transform_angular_files(
            vec![VirtualFile {
                path: "/app/fast.component.ts".to_owned(),
                content: r"
                    import { Component } from '@angular/core';
                    import { ExternalWidget } from './non-existent-on-vfs';
                    @Component({
                        selector: 'app-fast',
                        imports: [ExternalWidget],
                        template: '<external-widget [value]=count></external-widget>',
                    })
                    export class FastComponent {
                        count = 1;
                    }
                "
                .to_owned(),
            }],
            Some(TransformOptions {
                compilation_mode: Some("experimental-local".to_owned()),
                source_map: Some(true),
                strict_templates: Some(false),
                additional_files: None,
                ..TransformOptions::default()
            }),
        );

        assert_eq!(
            local_res.exit_code, 0,
            "local mode should not fail on unresolved cross-file imports: {:#?}",
            local_res.diagnostics
        );
        assert_eq!(local_res.files.len(), 1);
        assert!(local_res.files[0].js.contains("ɵɵdefineComponent"));
        assert!(local_res.files[0].js.contains("ɵɵgetComponentDepsFactory"));
        assert!(local_res.files[0].dts.is_none());
    }

    #[test]
    fn transform_angular_files_reports_template_type_errors() {
        let res = transform_angular_files(
            vec![
                VirtualFile {
                    path: "/src/counter.component.ts".to_owned(),
                    content: r"
                        import { Component, Input } from '@angular/core';
                        @Component({
                            selector: 'app-counter',
                            template: '<span>{{ count }}</span>',
                        })
                        export class CounterComponent {
                            @Input() count: number = 0;
                        }
                    "
                    .to_owned(),
                },
                VirtualFile {
                    path: "/src/parent.component.ts".to_owned(),
                    content: r#"
                        import { Component } from '@angular/core';
                        import { CounterComponent } from './counter.component';
                        @Component({
                            selector: 'app-parent',
                            imports: [CounterComponent],
                            template: '<app-counter [count]="wrongType"></app-counter><div>{{ doesNotExist }}</div>',
                        })
                        export class ParentComponent {
                            wrongType: string = 'oops';
                        }
                    "#
                    .to_owned(),
                },
            ],
            Some(TransformOptions {
                compilation_mode: Some("full".to_owned()),
                source_map: None,
                strict_templates: Some(true),
                additional_files: None,
                ..TransformOptions::default()
            }),
        );

        assert_eq!(res.exit_code, 1);
        let codes: Vec<i32> = res.diagnostics.iter().map(|d| d.code).collect();
        // TS2322 (`string` not assignable to `number` on `[count]="wrongType"`)
        assert!(
            codes.contains(&2322),
            "expected TS2322 input type error, got diagnostics: {:#?}",
            res.diagnostics
        );
        // TS2339 (`Property 'doesNotExist' does not exist on type 'ParentComponent'`)
        assert!(
            codes.contains(&2339),
            "expected TS2339 missing property error, got diagnostics: {:#?}",
            res.diagnostics
        );
        for diag in &res.diagnostics {
            assert_eq!(diag.category, "error");
            assert_eq!(diag.file.as_deref(), Some("/src/parent.component.ts"));
            assert!(diag.line.is_some());
            assert!(diag.column.is_some());
        }
    }

    #[test]
    fn compile_project_on_disk_compiles_tsconfig_project_and_handles_missing_file() {
        // 1. Missing tsconfig returns exit_code == 1
        let missing = compile_project_on_disk("/nonexistent/path/to/tsconfig.json".to_owned());
        assert_eq!(missing.exit_code, 1);
        assert_eq!(missing.diagnostics.len(), 1);
        assert_eq!(missing.diagnostics[0].category, "error");

        // 2. Real project on disk (with JSONC comments + angularCompilerOptions)
        let os_fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let tmp_base = std::env::temp_dir().to_string_lossy().into_owned();
        let sub_dir = format!("ngrs_napi_disk_test_{}_{stamp}", std::process::id());
        let project_dir = os_fs.resolve(&[tmp_base.as_str(), sub_dir.as_str()]);
        let _ = os_fs.remove_deep(&project_dir);

        let core_dir = os_fs.resolve(&[project_dir.as_str(), "node_modules/@angular/core"]);
        let src_dir = os_fs.resolve(&[project_dir.as_str(), "src"]);
        os_fs.ensure_dir(&core_dir).unwrap();
        os_fs.ensure_dir(&src_dir).unwrap();

        os_fs
            .write_file(
                &os_fs.resolve(&[core_dir.as_str(), "index.d.ts"]),
                DEFAULT_ANGULAR_CORE_DTS.as_bytes(),
                false,
            )
            .unwrap();

        os_fs
            .write_file(
                &os_fs.resolve(&[src_dir.as_str(), "app.component.html"]),
                b"<main class=\"box\">Hello {{ name }}</main>",
                false,
            )
            .unwrap();

        os_fs
            .write_file(
                &os_fs.resolve(&[src_dir.as_str(), "app.component.ts"]),
                br"
                import { Component } from '@angular/core';

                @Component({
                    selector: 'app-disk',
                    templateUrl: './app.component.html',
                })
                export class DiskAppComponent {
                    name = 'DiskProject';
                }
                ",
                false,
            )
            .unwrap();

        let tsconfig_path = os_fs.resolve(&[project_dir.as_str(), "tsconfig.json"]);
        os_fs
            .write_file(
                &tsconfig_path,
                br#"{
                    // JSONC comment in tsconfig.json
                    "compilerOptions": {
                        "target": "es2022",
                        "module": "es2022",
                        "moduleResolution": "bundler",
                        "experimentalDecorators": true,
                        "declaration": true,
                        "strict": true,
                        "noLib": true,
                        "rootDir": "./src",
                        "outDir": "./dist",
                    },
                    "files": ["src/app.component.ts"],
                    "angularCompilerOptions": {
                        "strictTemplates": true,
                        "compilationMode": "full",
                    },
                }"#,
                false,
            )
            .unwrap();

        let res = compile_project_on_disk(tsconfig_path.as_str().to_owned());
        let dist_js_path = os_fs.resolve(&[project_dir.as_str(), "dist/app.component.js"]);
        let dist_js_exists = os_fs.exists(&dist_js_path);
        let _ = os_fs.remove_deep(&project_dir);

        assert_eq!(
            res.exit_code, 0,
            "expected disk project to compile cleanly, got diagnostics: {:#?}",
            res.diagnostics
        );
        assert!(res.diagnostics.is_empty());
        assert_eq!(res.files.len(), 1);
        assert!(res.files[0].js.contains("ɵɵdefineComponent"));
        assert!(res.files[0].js.contains("DiskAppComponent"));
        assert!(
            res.files[0]
                .dts
                .as_deref()
                .unwrap_or_default()
                .contains("ɵɵComponentDeclaration<DiskAppComponent, \"app-disk\"")
        );
        assert!(dist_js_exists, "expected emitted JS file written to dist/");
    }

    #[test]
    fn extract_i18n_from_template_supports_xlf_xlf2_and_xmb_formats() {
        let html = r#"
            <h1 i18n="site header|Welcome heading@@welcomeHeader">Welcome, {{ user }}!</h1>
            <img src="logo.png" i18n-alt="logo alt@@logoAlt" alt="Company logo" />
            <p i18n>{count, plural, =0 {no items} =1 {one item} other {{{count}} items}}</p>
        "#;

        // 1. XLIFF 1.2 (`xlf` / default)
        let xlf = extract_i18n_from_template(
            html.to_owned(),
            Some("xlf".to_owned()),
            Some("fr".to_owned()),
        );
        assert!(
            xlf.diagnostics.is_empty(),
            "unexpected xlf diagnostics: {:#?}",
            xlf.diagnostics
        );
        assert_eq!(xlf.message_count, 3);
        assert!(xlf.bundle_content.contains("version=\"1.2\""));
        assert!(xlf.bundle_content.contains("source-language=\"fr\""));
        assert!(xlf.bundle_content.contains("trans-unit id=\"welcomeHeader\""));
        assert!(xlf.bundle_content.contains("trans-unit id=\"logoAlt\""));

        // 2. XLIFF 2.0 (`xlf2`)
        let xlf2 = extract_i18n_from_template(
            html.to_owned(),
            Some("xlf2".to_owned()),
            Some("de".to_owned()),
        );
        assert!(xlf2.diagnostics.is_empty());
        assert_eq!(xlf2.message_count, 3);
        assert!(xlf2.bundle_content.contains("version=\"2.0\""));
        assert!(xlf2.bundle_content.contains("srcLang=\"de\""));
        assert!(xlf2.bundle_content.contains("<unit id=\"welcomeHeader\">"));
        assert!(xlf2.bundle_content.contains("<unit id=\"logoAlt\">"));

        // 3. XMB (`xmb`)
        let xmb = extract_i18n_from_template(html.to_owned(), Some("xmb".to_owned()), None);
        assert!(xmb.diagnostics.is_empty());
        assert_eq!(xmb.message_count, 3);
        assert!(xmb.bundle_content.contains("<messagebundle handler=\"angular\">"));
        assert!(xmb.bundle_content.contains("<msg id=\"welcomeHeader\""));
        assert!(xmb.bundle_content.contains("<msg id=\"logoAlt\""));

        // 4. Unsupported format & malformed HTML diagnostics
        let bad_fmt =
            extract_i18n_from_template(html.to_owned(), Some("invalid-fmt".to_owned()), None);
        assert_eq!(bad_fmt.message_count, 0);
        assert!(bad_fmt.bundle_content.is_empty());
        assert_eq!(bad_fmt.diagnostics.len(), 1);
        assert_eq!(bad_fmt.diagnostics[0].category, "error");

        let bad_html =
            extract_i18n_from_template("<div i18n><span>unclosed</div>".to_owned(), None, None);
        assert_eq!(bad_html.message_count, 0);
        assert!(bad_html.bundle_content.is_empty());
        assert!(!bad_html.diagnostics.is_empty());
        assert_eq!(bad_html.diagnostics[0].category, "error");
    }

    #[test]
    fn needs_linking_and_link_file_handle_component_directive_pipe_injectable_and_non_angular_js() {
        // 1. Non-Angular JS / MJS files
        let plain_mjs = "export function add(a, b) {\n  const note = 'ngDeclareComponent';\n  return a + b;\n}\n";
        assert!(!needs_linking(
            "/node_modules/pkg/math.mjs".to_owned(),
            plain_mjs.to_owned()
        ));
        let plain_res = link_file(
            "/node_modules/pkg/math.mjs".to_owned(),
            plain_mjs.to_owned(),
            None,
        );
        assert!(!plain_res.linked);
        assert_eq!(plain_res.code, plain_mjs);
        assert!(plain_res.source_map.is_none());
        assert!(plain_res.diagnostics.is_empty());

        // 2. Partial `ɵɵngDeclareComponent` (+ `ɵɵngDeclareFactory`) with sourcemap generation
        let partial_cmp = r#"import * as i0 from '@angular/core';
export class AlertCardComponent {
    constructor() {
        this.heading = 'Ready';
        this.open = true;
    }
}
AlertCardComponent.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "19.0.0", ngImport: i0, type: AlertCardComponent, deps: [], target: i0.ɵɵFactoryTarget.Component });
AlertCardComponent.ɵcmp = i0.ɵɵngDeclareComponent({
    minVersion: "17.0.0",
    version: "19.0.0",
    type: AlertCardComponent,
    isStandalone: true,
    selector: "ui-alert-card",
    ngImport: i0,
    template: "@if (open) { <section class=\"alert\"><h2>{{ heading }}</h2></section> }",
    isInline: true,
    styles: [".alert { border: 1px solid crimson; }"],
    encapsulation: i0.ViewEncapsulation.Emulated
});
"#;
        assert!(needs_linking(
            "/node_modules/@ui/alert/fesm2022/alert.mjs".to_owned(),
            partial_cmp.to_owned()
        ));
        let cmp_res = link_file(
            "/node_modules/@ui/alert/fesm2022/alert.mjs".to_owned(),
            partial_cmp.to_owned(),
            Some(LinkerOptions {
                source_mapping: Some(true),
                linker_jit_mode: Some(false),
                unknown_declaration_version_handling: Some("error".to_owned()),
                ..LinkerOptions::default()
            }),
        );
        assert!(cmp_res.linked);
        assert!(
            cmp_res.diagnostics.is_empty(),
            "unexpected component linker diagnostics: {:#?}",
            cmp_res.diagnostics
        );
        assert!(cmp_res.code.contains("ɵɵdefineComponent"));
        assert!(cmp_res.code.contains("ɵɵconditional"));
        assert!(cmp_res.code.contains(".alert[_ngcontent-%COMP%]"));
        assert!(!cmp_res.code.contains("ɵɵngDeclareComponent"));
        assert!(!cmp_res.code.contains("ɵɵngDeclareFactory"));
        let sm_json = cmp_res
            .source_map
            .as_deref()
            .expect("expected Source Map v3 JSON when source_mapping is true");
        assert!(sm_json.contains("\"version\":3"));
        assert!(sm_json.contains("alert.mjs"));

        // 3. Partial `ɵɵngDeclareDirective` with `source_mapping: Some(false)`
        let partial_dir = r#"import * as i0 from '@angular/core';
export class TooltipDirective {}
TooltipDirective.ɵdir = i0.ɵɵngDeclareDirective({
    minVersion: "14.0.0",
    version: "19.0.0",
    type: TooltipDirective,
    isStandalone: true,
    selector: "[uiTooltip]",
    inputs: { text: ["uiTooltip", "text"] },
    outputs: { shown: "shown" },
    host: { listeners: { "mouseenter": "onEnter()" }, properties: { "attr.aria-label": "text" } },
    exportAs: ["uiTooltip"],
    ngImport: i0
});
"#;
        assert!(needs_linking(
            "/node_modules/@ui/tooltip/index.mjs".to_owned(),
            partial_dir.to_owned()
        ));
        let dir_res = link_file(
            "/node_modules/@ui/tooltip/index.mjs".to_owned(),
            partial_dir.to_owned(),
            Some(LinkerOptions {
                source_mapping: Some(false),
                ..LinkerOptions::default()
            }),
        );
        assert!(dir_res.linked);
        assert!(dir_res.diagnostics.is_empty());
        assert!(dir_res.code.contains("ɵɵdefineDirective"));
        assert!(dir_res.code.contains("uiTooltip"));
        assert!(!dir_res.code.contains("ɵɵngDeclareDirective"));
        assert!(dir_res.source_map.is_none());

        // 4. Partial `ɵɵngDeclarePipe`
        let partial_pipe = r#"import * as i0 from '@angular/core';
export class TruncatePipe {
    transform(v, max) { return v.slice(0, max); }
}
TruncatePipe.ɵpipe = i0.ɵɵngDeclarePipe({
    minVersion: "14.0.0",
    version: "19.0.0",
    ngImport: i0,
    type: TruncatePipe,
    name: "truncate",
    pure: true,
    isStandalone: true
});
"#;
        assert!(needs_linking(
            "/node_modules/@ui/pipes/truncate.mjs".to_owned(),
            partial_pipe.to_owned()
        ));
        let pipe_res = link_file(
            "/node_modules/@ui/pipes/truncate.mjs".to_owned(),
            partial_pipe.to_owned(),
            None,
        );
        assert!(pipe_res.linked);
        assert!(pipe_res.diagnostics.is_empty());
        assert!(pipe_res.code.contains("ɵɵdefinePipe"));
        assert!(pipe_res.code.contains("\"truncate\""));
        assert!(!pipe_res.code.contains("ɵɵngDeclarePipe"));

        // 5. Partial `ɵɵngDeclareInjectable`
        let partial_inj = r#"import * as i0 from '@angular/core';
export class AuthService {}
AuthService.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "19.0.0", ngImport: i0, type: AuthService, deps: [], target: i0.ɵɵFactoryTarget.Injectable });
AuthService.ɵprov = i0.ɵɵngDeclareInjectable({
    minVersion: "12.0.0",
    version: "19.0.0",
    ngImport: i0,
    type: AuthService,
    providedIn: "root"
});
"#;
        assert!(needs_linking(
            "/node_modules/@ui/auth/auth.service.mjs".to_owned(),
            partial_inj.to_owned()
        ));
        let inj_res = link_file(
            "/node_modules/@ui/auth/auth.service.mjs".to_owned(),
            partial_inj.to_owned(),
            None,
        );
        assert!(inj_res.linked);
        assert!(inj_res.diagnostics.is_empty());
        assert!(inj_res.code.contains("ɵɵdefineInjectable"));
        assert!(inj_res.code.contains("providedIn: \"root\""));
        assert!(!inj_res.code.contains("ɵɵngDeclareInjectable"));

        // 6. End-to-end round-trip: `transform_angular_files` (partial) -> `link_file` (full Ivy)
        let partial_build = transform_angular_files(
            vec![VirtualFile {
                path: "/pkg/badge.component.ts".to_owned(),
                content: r"
                    import { Component, Input } from '@angular/core';
                    @Component({
                        selector: 'pkg-badge',
                        template: '<span class=pill>{{ label }}</span>',
                        styles: ['.pill { padding: 2px 6px; }'],
                    })
                    export class BadgeComponent {
                        @Input() label: string = 'NEW';
                    }
                "
                .to_owned(),
            }],
            Some(TransformOptions {
                compilation_mode: Some("partial".to_owned()),
                source_map: Some(false),
                strict_templates: Some(true),
                additional_files: None,
                ..TransformOptions::default()
            }),
        );
        assert_eq!(partial_build.exit_code, 0);
        let emitted_partial_js = &partial_build.files[0].js;
        assert!(needs_linking(
            "/pkg/badge.component.js".to_owned(),
            emitted_partial_js.clone()
        ));
        let linked_roundtrip = link_file(
            "/pkg/badge.component.js".to_owned(),
            emitted_partial_js.clone(),
            None,
        );
        assert!(linked_roundtrip.linked);
        assert!(linked_roundtrip.diagnostics.is_empty());
        assert!(linked_roundtrip.code.contains("ɵɵdefineComponent"));
        assert!(!linked_roundtrip.code.contains("ɵɵngDeclareComponent"));

        // 7. `unknown_declaration_version_handling` ("warn" vs "error" vs invalid option)
        let future_ver_pipe = partial_pipe.replace("\"14.0.0\"", "\"99.0.0\"");
        let warn_res = link_file(
            "/node_modules/@ui/pipes/future.mjs".to_owned(),
            future_ver_pipe.clone(),
            Some(LinkerOptions {
                source_mapping: Some(false),
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("warn".to_owned()),
                ..LinkerOptions::default()
            }),
        );
        assert!(warn_res.linked);
        assert_eq!(warn_res.diagnostics.len(), 1);
        assert_eq!(warn_res.diagnostics[0].category, "warning");

        let err_res = link_file(
            "/node_modules/@ui/pipes/future.mjs".to_owned(),
            future_ver_pipe,
            Some(LinkerOptions {
                source_mapping: Some(false),
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("error".to_owned()),
                ..LinkerOptions::default()
            }),
        );
        assert!(!err_res.linked);
        assert_eq!(err_res.diagnostics.len(), 1);
        assert_eq!(err_res.diagnostics[0].category, "error");
        assert!(err_res.diagnostics[0].line.is_some());
        assert!(err_res.diagnostics[0].column.is_some());

        let invalid_opt_res = link_file(
            "/node_modules/@ui/pipes/truncate.mjs".to_owned(),
            partial_pipe.to_owned(),
            Some(LinkerOptions {
                source_mapping: None,
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("bogus".to_owned()),
                ..LinkerOptions::default()
            }),
        );
        assert!(!invalid_opt_res.linked);
        assert_eq!(invalid_opt_res.diagnostics.len(), 1);
        assert_eq!(invalid_opt_res.diagnostics[0].category, "error");
    }

    struct TempProjectGuard {
        os_fs: Arc<OsFileSystem>,
        dir: AbsoluteFsPath,
    }

    impl TempProjectGuard {
        fn new(tag: &str) -> Self {
            let os_fs = Arc::new(OsFileSystem::new());
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let tmp_base = std::env::temp_dir().to_string_lossy().into_owned();
            let sub = format!("ngrs_napi_proj_{tag}_{}_{stamp}", std::process::id());
            let dir = os_fs.resolve(&[tmp_base.as_str(), sub.as_str()]);
            let _ = os_fs.remove_deep(&dir);
            os_fs.ensure_dir(&dir).unwrap();

            let core_dir = os_fs.resolve(&[dir.as_str(), "node_modules/@angular/core"]);
            os_fs.ensure_dir(&core_dir).unwrap();
            os_fs
                .write_file(
                    &os_fs.resolve(&[core_dir.as_str(), "index.d.ts"]),
                    DEFAULT_ANGULAR_CORE_DTS.as_bytes(),
                    false,
                )
                .unwrap();

            Self { os_fs, dir }
        }

        fn path(&self, rel: &str) -> AbsoluteFsPath {
            self.os_fs.resolve(&[self.dir.as_str(), rel])
        }

        fn write(&self, rel: &str, content: &str) -> AbsoluteFsPath {
            let full = self.path(rel);
            let parent = AbsoluteFsPath::new_unchecked(self.os_fs.dirname_str(full.as_str()));
            self.os_fs.ensure_dir(&parent).unwrap();
            self.os_fs
                .write_file(&full, content.as_bytes(), false)
                .unwrap();
            full
        }
    }

    impl Drop for TempProjectGuard {
        fn drop(&mut self) {
            let _ = self.os_fs.remove_deep(&self.dir);
        }
    }

    #[test]
    fn ngrs_program_open_validates_missing_tsconfig_and_missing_file_replacement() {
        let missing_err = NgrsProgram::open(
            "/nonexistent/ngrs/project/tsconfig.json".to_owned(),
            None,
        )
        .err()
        .expect("expected error on missing tsconfig.json");
        assert!(
            missing_err.reason.contains("Cannot read tsconfig file"),
            "unexpected error reason: {}",
            missing_err.reason
        );

        let proj = TempProjectGuard::new("bad_replacement");
        proj.write("src/env.ts", "export const ENV = 'dev';\n");
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
                "compilerOptions": {
                    "target": "es2022",
                    "module": "es2022",
                    "moduleResolution": "bundler",
                    "experimentalDecorators": true,
                    "strict": true,
                    "noLib": true
                },
                "files": ["src/env.ts"]
            }"#,
        );

        let rep_err = NgrsProgram::open(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                file_replacements: Some(vec![FileReplacement {
                    replace: "src/env.ts".to_owned(),
                    with: "src/env.missing.ts".to_owned(),
                }]),
                ..NgrsProgramOptions::default()
            }),
        )
        .err()
        .expect("expected error when fileReplacements `with` target is missing");
        assert!(
            rep_err.reason.contains("file replacements does not exist"),
            "unexpected replacement error: {}",
            rep_err.reason
        );
    }

    #[test]
    fn ngrs_program_supports_file_replacements_resources_hmr_symlinks_and_incremental_rebuild() {
        let proj = TempProjectGuard::new("incremental_full");

        // 1. Seed environments (`environment.ts` vs `environment.prod.ts`)
        let env_dev = proj.write(
            "src/environments/environment.ts",
            "export const environment = { production: false, apiBase: 'http://localhost:4200' };\n",
        );
        let env_prod = proj.write(
            "src/environments/environment.prod.ts",
            "export const environment = { production: true, apiBase: 'https://prod.example.com' };\n",
        );

        // 2. Seed pipe + standalone component with external `.html` and `.css`
        let badge_pipe = proj.write(
            "src/app/badge.pipe.ts",
            r"
            import { Pipe, PipeTransform } from '@angular/core';
            @Pipe({ name: 'badgeLabel' })
            export class BadgePipe implements PipeTransform {
                transform(v: string): string { return '[' + v + ']'; }
            }
            ",
        );
        let app_html = proj.write(
            "src/app/app.component.html",
            "<section class=\"banner\"><h1>{{ title | badgeLabel }}</h1><p>{{ apiUrl }}</p></section>",
        );
        let app_css = proj.write(
            "src/app/app.component.css",
            ".banner { background: navy; color: white; }",
        );
        let app_ts = proj.write(
            "src/app/app.component.ts",
            r"
            import { Component } from '@angular/core';
            import { environment } from '../environments/environment';
            import { BadgePipe } from './badge.pipe';

            @Component({
                selector: 'app-root',
                imports: [BadgePipe],
                templateUrl: './app.component.html',
                styleUrls: ['./app.component.css'],
            })
            export class AppComponent {
                title = 'Dashboard';
                isProd = environment.production;
                apiUrl = environment.apiBase;
            }
            ",
        );

        // Include `"noEmit": true` and `"outDir": "./dist"` to verify `NgrsProgram` still
        // emits JS in-memory and never pollutes disk!
        let tsconfig = proj.write(
            "tsconfig.app.json",
            r#"{
                "compilerOptions": {
                    "target": "es2022",
                    "module": "es2022",
                    "moduleResolution": "bundler",
                    "experimentalDecorators": true,
                    "declaration": true,
                    "noEmit": true,
                    "strict": true,
                    "noLib": true,
                    "rootDir": "./src",
                    "outDir": "./dist"
                },
                "files": ["src/app/app.component.ts"],
                "angularCompilerOptions": {
                    "strictTemplates": true
                }
            }"#,
        );

        let mut compiler = NgrsProgram::open(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                file_replacements: Some(vec![FileReplacement {
                    replace: "src/environments/environment.ts".to_owned(),
                    with: "src/environments/environment.prod.ts".to_owned(),
                }]),
                hmr: Some(true),
                source_map: Some(true),
                compilation_mode: Some("full".to_owned()),
                resource_overrides: None,
                single_threaded: None,
                ..NgrsProgramOptions::default()
            }),
        )
        .expect("NgrsProgram::open should succeed");

        // Initial diagnostics must be empty, and disk `dist/` must NOT be polluted!
        assert!(
            compiler.get_diagnostics().is_empty(),
            "expected zero initial diagnostics, got: {:#?}",
            compiler.get_diagnostics()
        );
        assert!(
            !proj.os_fs.exists(&proj.path("dist")),
            "NgrsProgram should keep emitted JS in-memory without writing dist/ to disk"
        );

        // Verify `fileReplacements` overlay: `environment.ts` emitted JS has `production: true` & prod URL!
        let env_js = compiler
            .get_emitted_js(env_dev.as_str().to_owned())
            .expect("expected emitted JS for replaced environment.ts");
        assert!(
            env_js.contains("https://prod.example.com"),
            "expected prod replacement content in environment.ts JS:\n{env_js}"
        );
        assert!(!env_js.contains("http://localhost:4200"));

        // Verify `get_emitted_js` works across `.ts` path, canonical `realpath`, relative path, and Vite `?import` query!
        let app_js = compiler
            .get_emitted_js(app_ts.as_str().to_owned())
            .expect("expected emitted JS for app.component.ts");
        assert!(app_js.contains("ɵɵdefineComponent"));
        assert!(app_js.contains("ɵɵreplaceMetadata"), "expected HMR initializer in:\n{app_js}");
        assert!(app_js.contains(".banner[_ngcontent-%COMP%] { background: navy; color: white; }"));
        assert!(app_js.contains("sourceMappingURL="));

        let real_app_ts = proj.os_fs.realpath(&app_ts).unwrap();
        assert_eq!(
            compiler.get_emitted_js(real_app_ts.as_str().to_owned()).as_deref(),
            Some(app_js.as_str())
        );
        assert_eq!(
            compiler
                .get_emitted_js("src/app/app.component.ts?import&v=42".to_owned())
                .as_deref(),
            Some(app_js.as_str())
        );
        assert_eq!(compiler.get_all_emitted_files().len(), 3);

        // Verify `get_resource_dependencies` & `get_owners_for_resource` (and alias `get_affected_components_for_resource`)
        let res_deps = compiler.get_resource_dependencies(app_ts.as_str().to_owned());
        assert_eq!(res_deps.len(), 2);
        assert!(res_deps.iter().any(|p| p.ends_with("src/app/app.component.html")));
        assert!(res_deps.iter().any(|p| p.ends_with("src/app/app.component.css")));

        let html_owners = compiler.get_owners_for_resource(app_html.as_str().to_owned());
        assert_eq!(html_owners.len(), 1);
        assert!(html_owners[0].ends_with("src/app/app.component.ts"));
        let real_html = proj.os_fs.realpath(&app_html).unwrap();
        assert_eq!(
            compiler.get_affected_components_for_resource(real_html.as_str().to_owned()),
            html_owners
        );
        let css_owners = compiler.get_owners_for_resource(app_css.as_str().to_owned());
        assert_eq!(css_owners, html_owners);

        // 3. Incremental rebuild #1: modify ONLY external `app.component.html` + `app.component.css`!
        proj.write(
            "src/app/app.component.html",
            "<section class=\"banner updated\"><h2>Updated: {{ title | badgeLabel }}</h2></section>",
        );
        proj.write(
            "src/app/app.component.css",
            ".banner.updated { background: darkgreen; }",
        );

        let rebuild_res_1 = compiler.rebuild(vec![
            app_html.as_str().to_owned(),
            app_css.as_str().to_owned(),
        ]);
        assert_eq!(
            rebuild_res_1.exit_code, 0,
            "unexpected resource rebuild diagnostics: {:#?}",
            rebuild_res_1.diagnostics
        );
        assert!(rebuild_res_1.diagnostics.is_empty());
        // Incremental emit MUST only re-emit the affected `app.component.js` (not unchanged `badge.pipe.js` or `environment.js`)!
        assert_eq!(
            rebuild_res_1.emitted_files.len(),
            1,
            "expected only affected component to re-emit on resource change, got: {:#?}",
            rebuild_res_1
                .emitted_files
                .iter()
                .map(|f| &f.path)
                .collect::<Vec<_>>()
        );
        let updated_app_js = compiler
            .get_emitted_js(app_ts.as_str().to_owned())
            .expect("updated app JS");
        assert!(updated_app_js.contains("Updated: "));
        assert!(updated_app_js.contains(".banner.updated[_ngcontent-%COMP%] { background: darkgreen; }"));
        // Unchanged `badge.pipe.ts` MUST still remain in `get_emitted_js` & `get_all_emitted_files`!
        assert!(compiler.get_emitted_js(badge_pipe.as_str().to_owned()).is_some());
        assert_eq!(compiler.get_all_emitted_files().len(), 3);

        // 4. Incremental rebuild #2: edit `environment.prod.ts` (the `with` target of `fileReplacements`)!
        proj.write(
            "src/environments/environment.prod.ts",
            "export const environment = { production: true, apiBase: 'https://v2.prod.example.com' };\n",
        );
        let rebuild_res_2 = compiler.rebuild(vec![env_prod.as_str().to_owned()]);
        assert_eq!(rebuild_res_2.exit_code, 0);
        let env_js_v2 = compiler
            .get_emitted_js(env_dev.as_str().to_owned())
            .expect("env JS after prod replacement edit");
        assert!(
            env_js_v2.contains("https://v2.prod.example.com"),
            "expected updated prod URL in environment.ts JS:\n{env_js_v2}"
        );

        // 5. Incremental rebuild #3: introduce a strict template type error, then fix it in rebuild #4!
        proj.write(
            "src/app/app.component.html",
            "<div>{{ nonExistentProperty }}</div>",
        );
        let rebuild_err = compiler.rebuild(vec![app_html.as_str().to_owned()]);
        assert_eq!(rebuild_err.exit_code, 1);
        assert!(rebuild_err.emitted_files.is_empty());
        assert!(!compiler.get_diagnostics().is_empty());
        assert!(
            compiler.get_diagnostics().iter().any(|d| d.code == 2339),
            "expected TS2339 template diagnostic, got: {:#?}",
            compiler.get_diagnostics()
        );

        // Fix the template error and verify full recovery!
        proj.write(
            "src/app/app.component.html",
            "<main class=\"recovered\">Recovered {{ title | badgeLabel }}</main>",
        );
        let rebuild_recovered = compiler.rebuild(vec![app_html.as_str().to_owned()]);
        assert_eq!(
            rebuild_recovered.exit_code, 0,
            "expected clean recovery, got: {:#?}",
            rebuild_recovered.diagnostics
        );
        assert!(compiler.get_diagnostics().is_empty());
        assert_eq!(rebuild_recovered.emitted_files.len(), 1);
        let recovered_js = compiler
            .get_emitted_js(app_ts.as_str().to_owned())
            .expect("recovered app JS");
        assert!(recovered_js.contains("Recovered "));
    }

    #[test]
    fn ngrs_program_handles_angular21_outdir_without_rootdir_and_inline_scss() {
        let proj = TempProjectGuard::new("ng21_inline_scss");
        proj.write(
            "src/styles/_tokens.scss",
            "$card-bg: #1e293b;\n@mixin rounded { border-radius: 12px; }\n",
        );
        let card_ts = proj.write(
            "src/app/card.component.ts",
            r"
            import { Component } from '@angular/core';

            @Component({
                selector: 'app-card',
                template: '<div class=card>Ready</div>',
                styles: `@use '../styles/tokens' as t; .card { @include t.rounded; background: t.$card-bg; }`,
            })
            export class CardComponent {}
            ",
        );
        let tsconfig = proj.write(
            "tsconfig.app.json",
            r#"{
                "compilerOptions": {
                    "target": "ES2022",
                    "module": "preserve",
                    "experimentalDecorators": true,
                    "strict": true,
                    "noLib": true,
                    "outDir": "./out-tsc/app"
                },
                "include": ["src/**/*.ts"]
            }"#,
        );

        let mut compiler = NgrsProgram::open(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                inline_style_language: Some("scss".to_owned()),
                ..NgrsProgramOptions::default()
            }),
        )
        .expect("NgrsProgram::open should succeed");

        let diags = compiler.get_diagnostics();
        assert!(
            diags.is_empty(),
            "expected zero TS5011 or Angular diagnostics, got: {diags:#?}"
        );
        let card_js = compiler
            .get_emitted_js(card_ts.as_str().to_owned())
            .expect("expected emitted JS for card.component.ts");
        assert!(card_js.contains("border-radius: 12px"));
        assert!(card_js.contains("#1e293b"));
        assert!(card_js.contains(".card[_ngcontent-%COMP%]"));
    }

    #[test]
    fn ngrs_program_one_shot_deferred_typecheck_fast_path() {
        let proj = TempProjectGuard::new("oneshot_deferred");
        proj.write(
            "src/styles/_tokens.scss",
            "$accent: #0b57d0;\n",
        );
        proj.write(
            "src/app/hero.component.scss",
            "@use '../styles/tokens' as *;\n.hero { color: $accent; }\n",
        );
        proj.write(
            "src/app/hero.component.html",
            "<header class=\"hero\">{{ heading }}</header>",
        );
        let hero_ts = proj.write(
            "src/app/hero.component.ts",
            r"
            import { Component } from '@angular/core';
            @Component({
                selector: 'app-hero',
                templateUrl: './hero.component.html',
                styleUrl: './hero.component.scss',
            })
            export class HeroComponent {
                heading = 'Fast Build';
            }
            ",
        );
        let tsconfig = proj.write(
            "tsconfig.app.json",
            r#"{
                "compilerOptions": {
                    "target": "ES2022",
                    "module": "ES2022",
                    "moduleResolution": "bundler",
                    "experimentalDecorators": true,
                    "strict": true,
                    "noLib": true
                },
                "files": ["src/app/hero.component.ts"],
                "angularCompilerOptions": {
                    "strictTemplates": true
                }
            }"#,
        );

        let mut compiler = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(false),
                source_map: Some(false),
                emit_dts: Some(false),
                defer_typecheck: Some(true),
                one_shot: Some(true),
                track_resources: Some(false),
                ..NgrsProgramOptions::default()
            }),
            true,
        )
        .expect("one_shot open_internal should succeed");

        let emitted = compiler
            .get_emitted_module(hero_ts.as_str().to_owned())
            .expect("expected emitted module in one_shot mode");
        assert!(emitted.code.contains("ɵɵdefineComponent"));
        assert!(emitted.code.contains(".hero[_ngcontent-%COMP%]"));
        assert!(emitted.code.contains("#0b57d0"));
        assert!(emitted.map.is_none());

        let real_hero_ts = proj.os_fs.realpath(&hero_ts).unwrap();
        assert_eq!(
            compiler
                .get_emitted_module(real_hero_ts.as_str().to_owned())
                .map(|m| m.code),
            Some(emitted.code)
        );

        let diags = compiler
            .finish_deferred_typecheck()
            .expect("finish_deferred_typecheck should succeed");
        assert!(diags.is_empty(), "expected zero diagnostics, got: {diags:#?}");

        // Also verify strict template errors still surface accurately in one_shot + defer_typecheck!
        proj.write(
            "src/app/hero.component.html",
            "<header class=\"hero\">{{ missingProp }}</header>",
        );
        let mut bad_compiler = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(false),
                source_map: Some(false),
                emit_dts: Some(false),
                defer_typecheck: Some(true),
                one_shot: Some(true),
                track_resources: Some(false),
                ..NgrsProgramOptions::default()
            }),
            true,
        )
        .expect("one_shot open_internal should succeed");
        let bad_diags = bad_compiler
            .finish_deferred_typecheck()
            .expect("finish_deferred_typecheck should return diagnostics");
        assert!(
            bad_diags.iter().any(|d| d.code == 2339),
            "expected TS2339 in one_shot deferred diagnostics, got: {bad_diags:#?}"
        );
    }

    #[test]
    fn compile_sass_source_with_deps_supports_node_modules_tilde_and_url_rebasing() {
        let proj = TempProjectGuard::new("sass_source_deps_rebase");
        proj.write(
            "node_modules/@acme/design-tokens/_index.scss",
            "$brand-color: #6366f1;\n",
        );
        proj.write(
            "node_modules/legacy-ui/_vars.scss",
            "$legacy-border: #10b981;\n",
        );
        proj.write("src/styles/fonts/Inter.woff2", "FAKEFONT");
        let fonts_partial = proj.write(
            "src/styles/fonts/_typography.scss",
            r#"
            @font-face {
                font-family: 'Inter';
                src: url('./Inter.woff2?v=4#iefix') format('woff2'),
                     url('/static/abs.woff2') format('woff2'),
                     url('data:font/woff2;base64,AAAA') format('woff2');
            }
            "#,
        );
        let styles_entry = proj.os_fs.join_str(proj.dir.as_str(), &["src/styles.scss"]);

        let source = r#"
            @use '@acme/design-tokens' as dt;
            @use './styles/fonts/typography';
            $injected: 16px;
            @import '~legacy-ui/vars';

            body {
                font-size: $injected;
                color: dt.$brand-color;
                border-color: $legacy-border;
            }
        "#;

        let res = compile_sass_source_with_deps(
            source.to_owned(),
            styles_entry.as_str().to_owned(),
            None,
            Some(false),
            Some(false),
        )
        .expect("compile_sass_source_with_deps should succeed without JS sass");

        assert!(res.css.contains("#6366f1"), "expected @acme/design-tokens color in CSS: {}", res.css);
        assert!(res.css.contains("#10b981"), "expected ~legacy-ui/vars color in CSS: {}", res.css);
        assert!(res.css.contains("font-size: 16px"), "expected in-memory source variable: {}", res.css);
        assert!(
            res.css.contains("./styles/fonts/Inter.woff2?v=4#iefix")
                || res.css.contains("styles/fonts/Inter.woff2?v=4#iefix"),
            "expected subdirectory relative url() to be rebased to src/styles.scss root, got:\n{}",
            res.css
        );
        assert!(res.css.contains("/static/abs.woff2"));
        assert!(res.css.contains("data:font/woff2;base64,AAAA"));

        let canon_fonts = normalize_forward_slashes(
            &std::fs::canonicalize(fonts_partial.as_str())
                .unwrap()
                .to_string_lossy(),
        );
        assert!(
            res.loaded_files.contains(&canon_fonts),
            "expected _typography.scss in loaded_files, got: {:?}",
            res.loaded_files
        );
        assert!(
            !res.loaded_files.iter().any(|f| f.ends_with("/src/styles.scss")),
            "in-memory entry_override should not duplicate entry path in loaded_files: {:?}",
            res.loaded_files
        );
    }

    #[test]
    fn compile_sass_source_with_deps_resolves_explicit_css_and_scss_extensions_via_load_paths() {
        let proj = TempProjectGuard::new("sass_explicit_ext_load_paths");
        proj.write("node_modules/primeicons/fonts/primeicons.woff2", "FAKEWOFF2");
        let primeicons_css = proj.write(
            "node_modules/primeicons/primeicons.css",
            "@font-face { font-family: 'primeicons'; src: url('./fonts/primeicons.woff2?v=7') format('woff2'); }\n.pi { speak: none; }\n",
        );
        proj.write(
            "node_modules/primeflex/src/_variables.scss",
            "$pf-gap: 12px;\n",
        );
        let primeflex_scss = proj.write(
            "node_modules/primeflex/primeflex.scss",
            "@import './src/variables';\n.flex-gap { gap: $pf-gap; }\n",
        );
        let ckeditor_css = proj.write(
            "node_modules/ckeditor5/dist/ckeditor5.css",
            ".ck-editor__editable { min-height: 120px; }\n",
        );
        let local_ck_scss = proj.write(
            "src/app/shared/ui/ck-editor/ck-editor.scss",
            ".ck-wrapper { border-radius: 6px; }\n",
        );
        let styles_entry = proj.os_fs.join_str(proj.dir.as_str(), &["src/styles.scss"]);

        let source = r#"
            @use 'primeicons/primeicons.css';
            @use 'primeflex/primeflex.scss';
            @use 'node_modules/ckeditor5/dist/ckeditor5.css';
            @use 'src/app/shared/ui/ck-editor/ck-editor.scss';
        "#;

        let res = compile_sass_source_with_deps(
            source.to_owned(),
            styles_entry.as_str().to_owned(),
            Some(vec![proj.dir.as_str().to_owned()]),
            Some(false),
            Some(false),
        )
        .expect("compile_sass_source_with_deps should resolve explicit .css/.scss via load_paths");

        assert!(res.css.contains(".pi"), "expected primeicons CSS: {}", res.css);
        assert!(
            res.css.contains("../node_modules/primeicons/fonts/primeicons.woff2?v=7"),
            "expected primeicons.woff2 url() rebased relative to src/styles.scss: {}",
            res.css
        );
        assert!(res.css.contains("gap: 12px"), "expected primeflex SCSS: {}", res.css);
        assert!(res.css.contains(".ck-editor__editable"), "expected ckeditor5 CSS: {}", res.css);
        assert!(res.css.contains(".ck-wrapper"), "expected workspace-relative SCSS: {}", res.css);

        for expected_file in [primeicons_css, primeflex_scss, ckeditor_css, local_ck_scss] {
            let canon = normalize_forward_slashes(
                &std::fs::canonicalize(expected_file.as_str())
                    .unwrap()
                    .to_string_lossy(),
            );
            assert!(
                res.loaded_files.contains(&canon),
                "expected {canon} in loaded_files, got: {:?}",
                res.loaded_files
            );
        }
    }

    #[test]
    fn ngrs_program_auto_detects_angular_19_and_supports_emit_on_error_for_dev_server() {
        let proj = TempProjectGuard::new("ng19_compat_and_emit_on_error");
        let core_v19_dts = DEFAULT_ANGULAR_CORE_DTS.replace(
            "export declare function ɵassertType<T>(value: unknown): asserts value is T;",
            "",
        );
        proj.write("node_modules/@angular/core/index.d.ts", &core_v19_dts);
        proj.write(
            "node_modules/@angular/core/package.json",
            r#"{"name": "@angular/core", "version": "19.2.21", "typings": "./index.d.ts"}"#,
        );
        proj.write(
            "__dom_stub.d.ts",
            r#"
            interface Event { target: EventTarget | null; }
            interface EventTarget {}
            interface KeyboardEvent extends Event { key: string; }
            interface HTMLElementEventMap { input: Event; keyup: KeyboardEvent; }
            interface HTMLElement extends EventTarget {
                addEventListener<K extends keyof HTMLElementEventMap>(type: K, listener: (ev: HTMLElementEventMap[K]) => any): void;
                addEventListener(type: string, listener: (ev: Event) => void): void;
            }
            interface HTMLInputElement extends HTMLElement { value: string; }
            interface HTMLElementTagNameMap { input: HTMLInputElement; }
            declare var document: { createElement<K extends keyof HTMLElementTagNameMap>(tag: K): HTMLElementTagNameMap[K]; createElement(tag: string): HTMLElement; };
            "#,
        );
        let app_ts = proj.write(
            "src/app/app.component.ts",
            r#"
            import { Component, Directive, HostListener } from '@angular/core';

            @Directive({ selector: '[appEnter]' })
            export class EnterDirective {
                @HostListener('keyup.enter', ['$event'])
                onEnter(event: KeyboardEvent) {}
            }

            @Component({
                selector: 'app-root',
                imports: [EnterDirective],
                template: `<input appEnter (input)="onInput($event)" />`,
            })
            export class AppComponent {
                onInput(_ev: Event) {}
            }
            "#,
        );
        let broken_svc_ts = proj.write(
            "src/app/broken.service.ts",
            r#"
            import { Injectable } from '@angular/core';

            @Injectable({ providedIn: 'root' })
            export class BrokenService {
                getItem<T>(): T {
                    return 'not-assignable-to-T';
                }
            }
            "#,
        );
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
                "compilerOptions": {
                    "target": "ES2022",
                    "module": "ES2022",
                    "moduleResolution": "bundler",
                    "strict": true,
                    "noLib": true,
                    "experimentalDecorators": true
                },
                "angularCompilerOptions": {
                    "strictTemplates": true
                },
                "files": ["__dom_stub.d.ts", "src/app/app.component.ts", "src/app/broken.service.ts"]
            }"#,
        );

        let mut compiler = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(true),
                emit_dts: Some(false),
                emit_on_error: Some(true),
                single_threaded: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal should succeed on Angular 19 project");

        let diags = compiler.get_diagnostics();
        // Zero false-positive `ɵassertType` or `@HostListener('keyup.enter')` diagnostics!
        assert!(
            !diags.iter().any(|d| d.message.contains("ɵassertType")),
            "Angular 19 project must NOT emit ɵassertType errors, got: {diags:#?}"
        );
        assert!(
            !diags.iter().any(|d| d.message.contains("KeyboardEvent")),
            "Angular 19 project must NOT type-check host bindings by default, got: {diags:#?}"
        );
        // Real user TS2322 error in `broken.service.ts` IS still reported!
        assert!(
            diags.iter().any(|d| d.code == 2322),
            "expected TS2322 from BrokenService, got: {diags:#?}"
        );

        // And with `emit_on_error: Some(true)`, Ivy JS IS still emitted for dev-server!
        let app_js = compiler
            .get_emitted_js(app_ts.as_str().to_owned())
            .expect("AppComponent Ivy JS should still be emitted when emit_on_error is true");
        assert!(app_js.contains("ɵcmp"), "expected compiled Ivy ɵcmp in AppComponent JS:\n{app_js}");
        let svc_js = compiler
            .get_emitted_js(broken_svc_ts.as_str().to_owned())
            .expect("BrokenService Ivy JS should still be emitted when emit_on_error is true");
        assert!(svc_js.contains("ɵprov"), "expected compiled Ivy ɵprov in BrokenService JS:\n{svc_js}");
    }

    #[test]
    fn two_way_binding_with_safe_navigation_emits_valid_lhs_for_ng19_and_ng22() {
        for (version, expect_legacy) in [("19.2.21", true), ("22.0.0", false)] {
            let proj = TempProjectGuard::new(&format!("safe_twoway_{version}"));
            proj.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
            proj.write(
                "node_modules/@angular/core/package.json",
                &format!(
                    r#"{{"name": "@angular/core", "version": "{version}", "typings": "./index.d.ts"}}"#
                ),
            );
            proj.write(
                "__dom_stub.d.ts",
                r#"
                interface Event {}
                interface HTMLElement {}
                "#,
            );
            let step_ts = proj.write(
                "src/app/step.component.ts",
                r#"
                import { Component, Directive, EventEmitter, Input, Output } from '@angular/core';

                @Directive({ selector: '[appModel]' })
                export class ModelDirective {
                    @Input() appModel: string = '';
                    @Output() appModelChange = new EventEmitter<string>();
                }

                export interface StepModel {
                    restApiInfo?: { _headers: string; _body: string };
                }

                @Component({
                    selector: 'app-step',
                    imports: [ModelDirective],
                    template: `
                        @if (step) {
                            <input [(appModel)]="step?.restApiInfo!._headers" (click)="step?.restApiInfo!._body = 'x'" />
                        }
                    `,
                })
                export class StepComponent {
                    step?: StepModel;
                }
                "#,
            );
            let tsconfig = proj.write(
                "tsconfig.json",
                r#"{
                    "compilerOptions": {
                        "target": "ES2022",
                        "module": "ES2022",
                        "moduleResolution": "bundler",
                        "strict": true,
                        "noLib": true,
                        "experimentalDecorators": true
                    },
                    "angularCompilerOptions": {
                        "strictTemplates": true
                    },
                    "files": ["__dom_stub.d.ts", "src/app/step.component.ts"]
                }"#,
            );

            let compiler = NgrsProgram::open_internal(
                tsconfig.as_str().to_owned(),
                Some(NgrsProgramOptions {
                    hmr: Some(false),
                    emit_dts: Some(false),
                    emit_on_error: Some(true),
                    single_threaded: Some(true),
                    ..NgrsProgramOptions::default()
                }),
                false,
            )
            .expect("NgrsProgram::open_internal should succeed");

            let step_js = compiler
                .get_emitted_js(step_ts.as_str().to_owned())
                .expect("StepComponent JS should be emitted");

            // Must NEVER emit invalid JS optional chain on assignment LHS (`?.restApiInfo._headers =`)!
            assert!(
                !step_js.contains("?.restApiInfo._headers =")
                    && !step_js.contains("?.restApiInfo._body ="),
                "must never emit unparenthesized optional chain on assignment LHS:\n{step_js}"
            );
            if expect_legacy {
                assert!(
                    step_js.contains("== null ? null :") && step_js.contains(")._headers = $event)"),
                    "expected legacy null-safe ternary parenthesized receiver on Ng 19:\n{step_js}"
                );
                assert!(
                    step_js.contains(")._body = \"x\""),
                    "expected parenthesized legacy receiver for click assignment on Ng 19:\n{step_js}"
                );
            } else {
                assert!(
                    step_js.contains("?.restApiInfo)._headers = $event)"),
                    "expected parenthesized optional-chain receiver `(x?.restApiInfo)._headers = $event` on Ng 22:\n{step_js}"
                );
                assert!(
                    step_js.contains("?.restApiInfo)._body = \"x\""),
                    "expected parenthesized optional-chain receiver `(x?.restApiInfo)._body = \"x\"` on Ng 22:\n{step_js}"
                );
            }
        }
    }

    #[test]
    fn multi_threaded_watch_rebuild_stress_never_dangles_scratch_arenas() {
        let proj = TempProjectGuard::new("mt_watch_rebuild_scratch_stress");
        proj.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
        proj.write(
            "node_modules/@angular/core/package.json",
            r#"{"name": "@angular/core", "version": "19.2.21", "typings": "./index.d.ts"}"#,
        );
        proj.write(
            "__dom_stub.d.ts",
            r#"
            interface Event {}
            interface HTMLElement {}
            "#,
        );

        // Shared generic directive exercising `SharedTcbAdapterCache` + `TransplantedType` + `temp_print`
        // across parallel worker chunks (`jobs.len() > 2`).
        proj.write(
            "src/app/shared.directive.ts",
            r#"
            import { Directive, Input } from '@angular/core';

            export interface BadgeConfig<T> {
                label: string;
                payload: T;
            }

            @Directive({ selector: '[appBadge]' })
            export class BadgeDirective<T = number> {
                @Input() appBadge!: BadgeConfig<T>;
            }
            "#,
        );

        let broken_svc = proj.write(
            "src/app/broken.service.ts",
            r#"
            import { Injectable } from '@angular/core';

            @Injectable({ providedIn: 'root' })
            export class BrokenService {
                read<T>(): T {
                    return 'broken-initial-return';
                }
            }
            "#,
        );

        let mut comp_ts_paths = Vec::new();
        let mut comp_html_paths = Vec::new();
        let mut files_json = vec![
            "\"__dom_stub.d.ts\"".to_owned(),
            "\"src/app/shared.directive.ts\"".to_owned(),
            "\"src/app/broken.service.ts\"".to_owned(),
        ];

        for idx in 0..12 {
            let rel_html = format!("src/app/cmp_{idx}.component.html");
            let rel_ts = format!("src/app/cmp_{idx}.component.ts");
            let abs_html = proj.write(
                &rel_html,
                &format!(
                    r#"<div [appBadge]="{{ label: title, payload: {idx} }}">{{{{ title }}}}</div>"#
                ),
            );
            let abs_ts = proj.write(
                &rel_ts,
                &format!(
                    r#"
                    import {{ Component }} from '@angular/core';
                    import {{ BadgeDirective }} from './shared.directive';

                    @Component({{
                        selector: 'app-cmp-{idx}',
                        imports: [BadgeDirective],
                        templateUrl: './cmp_{idx}.component.html',
                    }})
                    export class Cmp{idx}Component {{
                        title = 'init-{idx}';
                    }}
                    "#
                ),
            );
            comp_html_paths.push(abs_html);
            comp_ts_paths.push(abs_ts);
            files_json.push(format!("\"{rel_ts}\""));
        }

        let tsconfig = proj.write(
            "tsconfig.json",
            &format!(
                r#"{{
                    "compilerOptions": {{
                        "target": "ES2022",
                        "module": "ES2022",
                        "moduleResolution": "bundler",
                        "strict": true,
                        "noLib": true,
                        "experimentalDecorators": true
                    }},
                    "angularCompilerOptions": {{
                        "strictTemplates": true
                    }},
                    "files": [{}]
                }}"#,
                files_json.join(", ")
            ),
        );

        let mut compiler = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(true),
                emit_dts: Some(false),
                emit_on_error: Some(true),
                single_threaded: Some(false),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("initial multi-threaded open should succeed");

        assert!(
            compiler.get_diagnostics().iter().any(|d| d.code == 2322),
            "expected initial TS2322 from BrokenService"
        );

        // Hammer 10 consecutive multi-threaded incremental rebuilds across `.ts` and `.html` edits!
        for round in 0..10 {
            let idx = round % comp_ts_paths.len();
            if round % 2 == 0 {
                std::fs::write(
                    comp_ts_paths[idx].as_str(),
                    format!(
                        r#"
                        import {{ Component }} from '@angular/core';
                        import {{ BadgeDirective }} from './shared.directive';

                        @Component({{
                            selector: 'app-cmp-{idx}',
                            imports: [BadgeDirective],
                            templateUrl: './cmp_{idx}.component.html',
                        }})
                        export class Cmp{idx}Component {{
                            title = 'round-{round}';
                        }}
                        "#
                    ),
                )
                .unwrap();
                let res = compiler.rebuild(vec![comp_ts_paths[idx].as_str().to_owned()]);
                assert!(
                    compiler
                        .get_emitted_js(comp_ts_paths[idx].as_str().to_owned())
                        .is_some_and(|js| js.contains(&format!("round-{round}"))),
                    "round {round}: expected updated JS for Cmp{idx}Component, diags={:?}",
                    res.diagnostics
                );
            } else {
                std::fs::write(
                    comp_html_paths[idx].as_str(),
                    format!(
                        r#"<div [appBadge]="{{ label: title, payload: {round} }}">round-{round}: {{{{ title }}}}</div>"#
                    ),
                )
                .unwrap();
                let res = compiler.rebuild(vec![comp_html_paths[idx].as_str().to_owned()]);
                assert!(
                    compiler
                        .get_emitted_js(comp_ts_paths[idx].as_str().to_owned())
                        .is_some_and(|js| js.contains(&format!("round-{round}:"))),
                    "round {round}: expected updated template JS for Cmp{idx}Component, diags={:?}",
                    res.diagnostics
                );
            }
        }

        // Finally fix `broken.service.ts` and verify clean `exit_code == 0` recovery!
        std::fs::write(
            broken_svc.as_str(),
            r#"
            import { Injectable } from '@angular/core';

            @Injectable({ providedIn: 'root' })
            export class BrokenService {
                read<T>(fallback: T): T {
                    return fallback;
                }
            }
            "#,
        )
        .unwrap();
        let recovered = compiler.rebuild(vec![broken_svc.as_str().to_owned()]);
        assert_eq!(
            recovered.exit_code, 0,
            "expected clean recovery after fixing BrokenService, got: {:#?}",
            recovered.diagnostics
        );
    }

    #[test]
    fn napi_diagnostics_expose_related_info_source_line_text_and_sass_deprecation_warnings() {
        let dir = TempProjectGuard::new("napi-rich-diags");
        dir.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
        dir.write(
            "node_modules/@angular/core/package.json",
            r#"{ "name": "@angular/core", "version": "19.2.15", "typings": "./index.d.ts" }"#,
        );
        let tsconfig = dir.write(
            "tsconfig.json",
            r#"{
                "compilerOptions": {
                    "target": "ES2022",
                    "module": "ES2022",
                    "moduleResolution": "bundler",
                    "experimentalDecorators": true,
                    "strict": true
                },
                "angularCompilerOptions": {
                    "strictTemplates": true
                },
                "files": ["src/app.ts"]
            }"#,
        );
        dir.write(
            "src/app.html",
            "<div><used-cmp></used-cmp>{{ selectedImage?.id }}</div>\n",
        );
        dir.write(
            "src/app.scss",
            "$primary: #0252c6;\n.btn {\n  background: darken($primary, 8%);\n}\n",
        );
        dir.write(
            "src/app.ts",
            r#"import { Component } from '@angular/core';

@Component({
  selector: 'used-cmp',
  standalone: true,
  template: '<span>ok</span>',
})
export class UsedCmp {}

@Component({
  selector: 'unused-cmp',
  standalone: true,
  template: '<span>unused</span>',
})
export class UnusedCmp {}

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [UsedCmp, UnusedCmp],
  templateUrl: './app.html',
  styleUrl: './app.scss',
})
export class AppComponent {
  selectedImage!: { id: string };
}
"#,
        );

        let mut prog = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(true),
                track_resources: Some(true),
                emit_on_error: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal succeeded");

        let diags = prog.get_diagnostics();

        // 1. TS-998113 (`source != "ngtsc"`)
        let unused = diags
            .iter()
            .find(|d| d.code == -998113)
            .expect("expected -998113 UnusedStandaloneImports");
        assert_ne!(unused.source.as_deref(), Some("ngtsc"));
        assert!(
            unused
                .line_text
                .as_deref()
                .is_some_and(|l| l.contains("UnusedCmp"))
        );

        // 2. NG8107 (`source == "ngtsc"`, with `relatedInformation` pointing to `templateUrl: './app.html'`)
        let opt_chain = diags
            .iter()
            .find(|d| d.code == -998107)
            .expect("expected -998107 OptionalChainNotNullable");
        assert_eq!(opt_chain.source.as_deref(), Some("ngtsc"));
        let rel = opt_chain
            .related_information
            .as_ref()
            .expect("expected relatedInformation on external template NG8107");
        assert!(
            rel.iter()
                .any(|r| r.message.contains("occurs in the template of component AppComponent.")),
            "expected template relatedInformation, got: {rel:#?}"
        );

        // 3. Two `[plugin angular-sass]` Deprecation warnings on `darken($primary, 8%)`
        let sass_warns: Vec<_> = diags
            .iter()
            .filter(|d| d.plugin.as_deref() == Some("angular-sass"))
            .collect();
        assert_eq!(sass_warns.len(), 2, "expected 2 sass deprecation warnings, got: {diags:#?}");
        assert_eq!(sass_warns[0].message, "Deprecation");
        assert_eq!(sass_warns[0].line, Some(3));
        assert_eq!(sass_warns[0].character, Some(14));
    }

    #[test]
    fn ngrs_program_emits_ast_accurate_source_maps_after_typescript_erasure() {
        let proj = TempProjectGuard::new("ngrs_ast_sourcemap");
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "sourceMap": true
  },
  "files": ["src/sample.spec.ts"]
}"#,
        );
        proj.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
        // Put 25 lines of erased TypeScript interfaces at the top so generated JS line != TS line!
        let mut spec_src = String::new();
        spec_src.push_str("export interface DummyConfig {\n");
        for i in 0..22 {
            spec_src.push_str(&format!("  field{i}: string;\n"));
        }
        spec_src.push_str("}\n");
        // Line 25 (0-indexed 24) is blank, line 26 (0-indexed 25) has `export function runSpecCheck()`
        spec_src.push('\n');
        spec_src.push_str("export function runSpecCheck(input: DummyConfig): number {\n");
        spec_src.push_str("  const failingAssertionLine = input.field0.length + 1;\n");
        spec_src.push_str("  return failingAssertionLine;\n");
        spec_src.push_str("}\n");
        let spec_path = proj.write("src/sample.spec.ts", &spec_src);

        let prog = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                source_map: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal succeeded");

        let emitted = prog
            .get_emitted_module(spec_path.as_str().to_owned())
            .expect("expected emitted module for sample.spec.ts");
        let map_json = emitted
            .map
            .as_deref()
            .expect("expected VLQ source map JSON");
        let raw_map = RawSourceMap::from_json(map_json).expect("valid Source Map v3 JSON");
        let decoded = raw_map.decode_mappings().expect("valid VLQ mappings");

        let gen_lines: Vec<&str> = emitted.code.lines().collect();
        let gen_line_idx = gen_lines
            .iter()
            .position(|l| l.contains("failingAssertionLine ="))
            .expect("expected failingAssertionLine in emitted JS");
        // Because 24 lines of `interface DummyConfig` were erased, `gen_line_idx` is ~1 while TS line is 26 (0-indexed)!
        assert!(
            gen_line_idx < 5,
            "expected interface erasure to place statement near top of JS, got line {gen_line_idx}:\n{}",
            emitted.code
        );
        let expected_orig_line = spec_src
            .lines()
            .position(|l| l.contains("failingAssertionLine ="))
            .unwrap();
        let segs_on_line = &decoded[gen_line_idx];
        assert!(
            segs_on_line
                .iter()
                .any(|seg| seg.source_line == Some(expected_orig_line)),
            "expected generated line {gen_line_idx} to map to TS line {expected_orig_line}, got segments: {segs_on_line:?}"
        );
    }

    #[test]
    fn ngrs_program_separates_external_template_sourcemap_and_excludes_decorator_and_comment_lines() {
        let proj = TempProjectGuard::new("ngrs_coverage_sourcemap_parity");
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "useDefineForClassFields": false,
    "sourceMap": true
  },
  "files": ["src/layout.component.ts"]
}"#,
        );
        proj.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);

        let mut html_src = String::from(
            "<div class=\"wrap\">\n  <button (click)=\"onAction()\">One</button>\n  <button (click)=\"onOther()\">Two</button>\n",
        );
        for i in 0..35 {
            html_src.push_str(&format!(
                "  <p class=\"row-{i}\">Long template line {i} exceeding TypeScript file length</p>\n"
            ));
        }
        html_src.push_str("</div>\n");
        proj.write("src/layout.component.html", &html_src);

        let ts_src = [
            "// 1: header comment",
            "import { Component } from '@angular/core';",
            "",
            "@Component({",
            "  selector: 'app-layout',",
            "  standalone: true,",
            "  templateUrl: './layout.component.html',",
            "})",
            "export class LayoutComponent {",
            "  count = 0;",
            "  // 11: comment inside class body",
            "  onAction() {",
            "    this.count += 1;",
            "  }",
            "  /* 15: block comment */",
            "  onOther() {",
            "    return this.count;",
            "  }",
            "}",
            "",
        ]
        .join("\n");
        let ts_path = proj.write("src/layout.component.ts", &ts_src);

        let prog = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                source_map: Some(true),
                support_test_bed: Some(true),
                support_jit_mode: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal succeeded");

        let emitted = prog
            .get_emitted_module(ts_path.as_str().to_owned())
            .expect("expected emitted module for layout.component.ts");
        let map_json = emitted.map.as_deref().expect("expected source map JSON");
        let raw_map = RawSourceMap::from_json(map_json).expect("valid Source Map v3 JSON");
        assert_eq!(
            raw_map.sources,
            vec![
                "layout.component.ts".to_owned(),
                "layout.component.html".to_owned()
            ],
            "expected both .ts and external .html in sources"
        );

        let decoded = raw_map.decode_mappings().expect("valid VLQ mappings");
        let gen_lines: Vec<&str> = emitted.code.lines().collect();

        // Template listener functions MUST map to source_idx == 1 (`layout.component.html`), never 0 (`layout.component.ts`)
        let listener_lines: Vec<usize> = gen_lines
            .iter()
            .enumerate()
            .filter_map(|(idx, l)| l.contains("_listener(").then_some(idx))
            .collect();
        assert_eq!(listener_lines.len(), 2, "expected 2 template click listeners");
        for l_idx in listener_lines {
            assert!(
                decoded[l_idx].iter().all(|seg| seg.source_index != Some(0)),
                "template listener line {l_idx} must not map to .ts: {:?}",
                decoded[l_idx]
            );
            assert!(
                decoded[l_idx].iter().any(|seg| seg.source_index == Some(1)),
                "template listener line {l_idx} must map to .html: {:?}",
                decoded[l_idx]
            );
        }

        // Collect all 1-based `.ts` lines referenced by `source_index == Some(0)`
        let mut ts_lines_1based: Vec<usize> = decoded
            .iter()
            .flat_map(|row| row.iter())
            .filter(|seg| seg.source_index == Some(0))
            .filter_map(|seg| seg.source_line.map(|l| l + 1))
            .collect();
        ts_lines_1based.sort_unstable();
        ts_lines_1based.dedup();

        // Decorator lines 4..=8, comment/blank lines 1, 3, 11, 15, and post-EOF line 20 must have ZERO mappings!
        for forbidden in [1usize, 3, 4, 5, 6, 7, 8, 11, 15, 20] {
            assert!(
                !ts_lines_1based.contains(&forbidden),
                "forbidden non-code/decorator .ts line {forbidden} received source-map segment! mapped lines: {ts_lines_1based:?}"
            );
        }
    }

    #[test]
    fn ngrs_program_wraps_circular_ng_module_imports_in_forward_ref() {
        let proj = TempProjectGuard::new("ngrs_circular_ngmodule");
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true
  },
  "files": ["src/index.ts", "src/direct-a.ts", "src/direct-b.ts", "src/acyclic.ts"]
}"#,
        );
        proj.write(
            "node_modules/@angular/core/index.d.ts",
            &format!(
                "{DEFAULT_ANGULAR_CORE_DTS}\n\
export interface NgModule {{ declarations?: any[]; imports?: any[]; exports?: any[]; providers?: any[]; }}\n\
export declare function NgModule(meta?: NgModule): ClassDecorator;\n\
export declare function forwardRef(fn: () => any): any;\n\
export declare function ɵɵdefineNgModule(def: any): any;\n\
export declare function ɵɵdefineInjector(def: any): any;\n\
export declare function ɵɵsetNgModuleScope(type: any, scope: any): void;\n"
            ),
        );

        // 1. Barrel-mediated cycle: index.ts re-exports mod-a & mod-b; mod-a imports ModuleB via ./index
        let mod_a = proj.write(
            "src/mod-a.ts",
            r#"import { NgModule } from '@angular/core';
import { ModuleB } from './index';

@NgModule({ imports: [ModuleB] })
export class ModuleA {}
"#,
        );
        proj.write(
            "src/mod-b.ts",
            r#"import { NgModule } from '@angular/core';
@NgModule({})
export class ModuleB {}
"#,
        );
        proj.write(
            "src/index.ts",
            r#"export * from './mod-a';
export * from './mod-b';
"#,
        );

        // 2. Direct non-barrel cycle: direct-a <-> direct-b
        let direct_a = proj.write(
            "src/direct-a.ts",
            r#"import { NgModule } from '@angular/core';
import { DirectB } from './direct-b';

@NgModule({ imports: [DirectB] })
export class DirectA {}
"#,
        );
        proj.write(
            "src/direct-b.ts",
            r#"import { NgModule } from '@angular/core';
import { DirectA } from './direct-a';

export const DIRECT_REF = () => DirectA;

@NgModule({})
export class DirectB {}
"#,
        );

        // 3. Acyclic module: should NOT wrap in forwardRef
        proj.write(
            "src/leaf.ts",
            r#"import { NgModule } from '@angular/core';
@NgModule({})
export class LeafModule {}
"#,
        );
        let acyclic = proj.write(
            "src/acyclic.ts",
            r#"import { NgModule } from '@angular/core';
import { LeafModule } from './leaf';

@NgModule({ imports: [LeafModule] })
export class AcyclicModule {}
"#,
        );

        let prog = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                support_jit_mode: Some(true),
                support_test_bed: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal succeeded");

        let mod_a_js = prog
            .get_emitted_module(mod_a.as_str().to_owned())
            .expect("emitted mod-a.ts")
            .code;
        assert!(
            mod_a_js.contains("forwardRef(() => ModuleB)"),
            "expected barrel-cyclic ModuleA ɵinj.imports to use forwardRef, got:\n{mod_a_js}"
        );
        assert!(
            mod_a_js.contains("imports: () => [ModuleB]"),
            "expected barrel-cyclic ModuleA ɵɵsetNgModuleScope to use lazy getter, got:\n{mod_a_js}"
        );

        let direct_a_js = prog
            .get_emitted_module(direct_a.as_str().to_owned())
            .expect("emitted direct-a.ts")
            .code;
        assert!(
            direct_a_js.contains("forwardRef(() => DirectB)"),
            "expected direct-cyclic DirectA ɵinj.imports to use forwardRef, got:\n{direct_a_js}"
        );
        assert!(
            direct_a_js.contains("imports: () => [DirectB]"),
            "expected direct-cyclic DirectA ɵɵsetNgModuleScope to use lazy getter, got:\n{direct_a_js}"
        );

        let acyclic_js = prog
            .get_emitted_module(acyclic.as_str().to_owned())
            .expect("emitted acyclic.ts")
            .code;
        assert!(
            !acyclic_js.contains("forwardRef"),
            "acyclic module should NOT wrap imports in forwardRef, got:\n{acyclic_js}"
        );
    }

    #[test]
    fn transform_angular_files_handles_stub_classes_without_nameresolver_panic() {
        let out = transform_angular_files(
            vec![VirtualFile {
                path: "/src/stub.spec.ts".to_owned(),
                content: r#"
import { Component, Input } from '@angular/core';
class BaseStub {}

@Component({ selector: 'stub-cmp', standalone: true, template: '' })
class StubCmp extends BaseStub {
  @Input() label = 'hi';
  constructor(public name: string) { super(); }
  greet() { return this.name + this.label; }
}

const mockProvider = {
  provide: 'SVC',
  useClass: class MockSvc<T> {
    val!: T;
    run(x: T) { return x; }
  }
};
export { StubCmp, mockProvider };
"#
                .to_owned(),
            }],
            None,
        );
        assert_eq!(out.files.len(), 1);
        assert!(out.files[0].js.contains("StubCmp"));
        assert!(out.files[0].js.contains("MockSvc"));
    }
}
