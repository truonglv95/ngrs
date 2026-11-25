//! Node.js / Vite / Bundler N-API bindings for the `ngrs` Angular compiler.
//!
//! Exposes native in-process bindings for:
//! - Direct HTML template + style compilation (`compile_template`)
//! - Fast `ViewEncapsulation.Emulated` CSS shimming (`shim_styles`)
//! - In-memory TypeScript + Angular transformation (`transform_angular_files` in `full`, `partial`,
//!   and `experimental-local` modes)
//! - Full disk-based `tsconfig.json` compilation (`compile_project_on_disk`)
//! - Template i18n message extraction (`extract_i18n_from_template` in `xlf`, `xlf2`, and `xmb`)
//! - Native Angular Ivy partial-declaration linking (`needs_linking` and `link_file`)

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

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
};
use ngrs_ngtsc::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, ng_error_code,
};
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileSystem, OsFileSystem, ReadonlyFileSystem, set_file_system,
};
use ngrs_ngtsc::linker::{LinkerPluginOptions, UnknownDeclarationVersionHandling};
use ngrs_ngtsc::logging::{Logger, MockLogger};
use ngrs_ngtsc::perform_compile::{
    DEFAULT_ERROR_CODE, PerformCompilationOptions, exit_code_from_result, perform_compilation,
    read_configuration_with_fs,
};
use ngrs_ngtsc::transform::CompilationMode;
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    compute_ecma_line_starts, position_to_line_and_byte_offset,
};

const CONTENT_ATTR_PLACEHOLDER: &str = "_ngcontent-%COMP%";
const HOST_ATTR_PLACEHOLDER: &str = "_nghost-%COMP%";

// ============================================================================
// N-API Data Structures
// ============================================================================

/// Compiler or template diagnostic returned across the N-API boundary.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NapiDiagnostic {
    pub code: i32,
    pub category: String,
    pub message: String,
    pub file: Option<String>,
    pub start: Option<u32>,
    pub length: Option<u32>,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

/// Options controlling standalone HTML template compilation via [`compile_template`].
#[napi(object)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NapiTemplateOptions {
    pub preserve_whitespaces: Option<bool>,
    pub encapsulation: Option<String>,
    pub styles: Option<Vec<String>>,
    pub is_standalone: Option<bool>,
    pub compilation_mode: Option<String>,
}

/// Output of [`compile_template`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NapiTemplateCompileResult {
    pub js_code: String,
    pub styles: Vec<String>,
    pub diagnostics: Vec<NapiDiagnostic>,
}

/// Options controlling in-memory Angular file transformation via [`transform_angular_files`].
#[napi(object)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NapiTransformOptions {
    pub compilation_mode: Option<String>,
    pub source_map: Option<bool>,
    pub strict_templates: Option<bool>,
    pub additional_files: Option<Vec<NapiVirtualFile>>,
}

/// Virtual file entry (`path` + UTF-8 `content`) for in-memory compilation.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NapiVirtualFile {
    pub path: String,
    pub content: String,
}

/// Emitted JavaScript (and optional `.d.ts` declaration) artifact for a compiled source file.
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NapiEmittedFile {
    pub path: String,
    pub js: String,
    pub dts: Option<String>,
}

/// Full compilation output returned by [`transform_angular_files`] and [`compile_project_on_disk`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NapiCompileResult {
    pub files: Vec<NapiEmittedFile>,
    pub diagnostics: Vec<NapiDiagnostic>,
    pub exit_code: i32,
}

/// Output of [`extract_i18n_from_template`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NapiI18nResult {
    pub bundle_content: String,
    pub message_count: u32,
    pub diagnostics: Vec<NapiDiagnostic>,
}

/// Options controlling Angular Ivy partial-declaration linking via [`link_file`].
#[napi(object)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NapiLinkerOptions {
    pub source_mapping: Option<bool>,
    pub linker_jit_mode: Option<bool>,
    pub unknown_declaration_version_handling: Option<String>,
}

/// Output of [`link_file`].
#[napi(object)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NapiLinkResult {
    pub code: String,
    pub source_map: Option<String>,
    pub linked: bool,
    pub diagnostics: Vec<NapiDiagnostic>,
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
    options: Option<NapiTemplateOptions>,
) -> NapiTemplateCompileResult {
    let opts = options.unwrap_or_default();
    let encapsulation = parse_view_encapsulation(opts.encapsulation.as_deref());
    let is_standalone = opts.is_standalone.unwrap_or(true);
    let mode = parse_compilation_mode(opts.compilation_mode.as_deref());
    let template_url = format!("{component_name}.html");

    let parsed = parse_template(
        &template,
        &template_url,
        ParseTemplateOptions {
            preserve_whitespaces: opts.preserve_whitespaces,
            ..ParseTemplateOptions::default()
        },
    );

    let mut diagnostics: Vec<NapiDiagnostic> = Vec::new();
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

    let namespaced_styles: Vec<String> = raw_styles
        .iter()
        .map(|s| namespace_css_variables(s))
        .collect();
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
        return NapiTemplateCompileResult {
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
            nodes: parsed.nodes.clone(),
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
        let mut binding_parser = make_binding_parser();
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

    NapiTemplateCompileResult {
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
    files: Vec<NapiVirtualFile>,
    options: Option<NapiTransformOptions>,
) -> NapiCompileResult {
    if files.is_empty() {
        return NapiCompileResult {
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
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    });

    let mut ng_options = NgCompilerOptions::with_ts_options(ts_options);
    ng_options.compilation_mode = mode;
    ng_options.strict_templates = opts.strict_templates.unwrap_or(true);
    ng_options.strict_injection_parameters = ng_options.strict_templates;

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
pub fn compile_project_on_disk(tsconfig_path: String) -> NapiCompileResult {
    let os_fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());
    set_file_system(Arc::clone(&os_fs));

    let config = read_configuration_with_fs(&tsconfig_path, None, None, &os_fs);
    if !config.errors.is_empty() {
        let exit_code = exit_code_from_result(&config.errors);
        let diagnostics = deduplicate_napi_diagnostics(&config.errors, &*os_fs);
        return NapiCompileResult {
            files: Vec::new(),
            diagnostics,
            exit_code,
        };
    }

    let res = perform_compilation(
        PerformCompilationOptions::from_config(&config).with_fs(Arc::clone(&os_fs)),
    );
    let exit_code = exit_code_from_result(&res.diagnostics);
    let diagnostics = deduplicate_napi_diagnostics(&res.diagnostics, &*os_fs);
    let files = res
        .emit_result
        .as_ref()
        .map_or_else(Vec::new, collect_emitted_files);

    NapiCompileResult {
        files,
        diagnostics,
        exit_code,
    }
}

/// Extracts `i18n` messages from an Angular HTML template and serializes them into `xlf`
/// (XLIFF 1.2, default), `xlf2` (XLIFF 2.0), or `xmb`.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn extract_i18n_from_template(
    html: String,
    format: Option<String>,
    locale: Option<String>,
) -> NapiI18nResult {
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
            return NapiI18nResult {
                bundle_content: String::new(),
                message_count: 0,
                diagnostics: vec![NapiDiagnostic {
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
        return NapiI18nResult {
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
        Ok(bundle_content) => NapiI18nResult {
            bundle_content,
            message_count,
            diagnostics,
        },
        Err(err_msg) => {
            diagnostics.push(NapiDiagnostic {
                code: ng_error_code(ErrorCode::TemplateParseError),
                category: NgDiagnosticCategory::Error.as_str().to_owned(),
                message: err_msg,
                file: Some("template.html".to_owned()),
                start: None,
                length: None,
                line: None,
                column: None,
            });
            NapiI18nResult {
                bundle_content: String::new(),
                message_count: 0,
                diagnostics,
            }
        }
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
    options: Option<NapiLinkerOptions>,
) -> NapiLinkResult {
    let opts = options.unwrap_or_default();
    let file_opt = (!path.trim().is_empty()).then(|| path.clone());

    let version_handling = match parse_unknown_declaration_version_handling(
        opts.unknown_declaration_version_handling.as_deref(),
    ) {
        Ok(handling) => handling,
        Err(bad_value) => {
            return NapiLinkResult {
                code: source,
                source_map: None,
                linked: false,
                diagnostics: vec![NapiDiagnostic {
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
                }],
            };
        }
    };

    if file_opt.is_some()
        && !ngrs_ngtsc::linker::needs_linking(&path, &source)
        && !source.contains("\\u0275")
    {
        return NapiLinkResult {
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

    let link_outcome = ngrs_ngtsc::linker::link_file(&path, &source, &plugin_opts);
    let recorded_logs = logger.logs();

    let mut diagnostics =
        Vec::with_capacity(recorded_logs.warn.len() + recorded_logs.error.len() + 1);
    for warn_parts in recorded_logs.warn {
        diagnostics.push(NapiDiagnostic {
            code: DEFAULT_ERROR_CODE,
            category: NgDiagnosticCategory::Warning.as_str().to_owned(),
            message: warn_parts.join(" "),
            file: file_opt.clone(),
            start: None,
            length: None,
            line: None,
            column: None,
        });
    }
    for err_parts in recorded_logs.error {
        diagnostics.push(NapiDiagnostic {
            code: DEFAULT_ERROR_CODE,
            category: NgDiagnosticCategory::Error.as_str().to_owned(),
            message: err_parts.join(" "),
            file: file_opt.clone(),
            start: None,
            length: None,
            line: None,
            column: None,
        });
    }

    match link_outcome {
        Ok(res) => NapiLinkResult {
            code: res.code,
            source_map: res.map.map(|m| m.to_json()),
            linked: res.has_linked_declarations,
            diagnostics,
        },
        Err(err) => {
            let err_text = err.to_string();
            let (line, column, start) = extract_linker_error_location(&err_text, &source);
            let length = start.map(|s| u32::from((s as usize) < source.len()));
            diagnostics.push(NapiDiagnostic {
                code: DEFAULT_ERROR_CODE,
                category: NgDiagnosticCategory::Error.as_str().to_owned(),
                message: err_text,
                file: file_opt,
                start,
                length,
                line,
                column,
            });
            NapiLinkResult {
                code: source,
                source_map: None,
                linked: false,
                diagnostics,
            }
        }
    }
}

/// Returns the `ngrs_napi` crate version.
#[napi]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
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
) -> Vec<NapiDiagnostic> {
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
) -> NapiCompileResult {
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

    NapiCompileResult {
        files,
        diagnostics,
        exit_code,
    }
}

fn collect_emitted_files(emit_result: &NgEmitResult) -> Vec<NapiEmittedFile> {
    let mut out = Vec::new();
    let mut consumed_dts: HashSet<String> = HashSet::new();

    for (js_path, js_code) in emit_result.js_files() {
        let dts_path = matching_dts_path(js_path);
        let dts = emit_result.get(&dts_path).map(|text| {
            consumed_dts.insert(dts_path);
            text.to_owned()
        });
        out.push(NapiEmittedFile {
            path: js_path.to_owned(),
            js: js_code.to_owned(),
            dts,
        });
    }

    for (dts_path, dts_code) in emit_result.dts_files() {
        if !consumed_dts.contains(dts_path) {
            out.push(NapiEmittedFile {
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

fn napi_diagnostic_from_parse_error(err: &ParseError, code: i32) -> NapiDiagnostic {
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

    NapiDiagnostic {
        code,
        category,
        message,
        file,
        start: Some(start),
        length: Some(length),
        line: Some((err.span.start.line as u32).saturating_add(1)),
        column: Some((err.span.start.col as u32).saturating_add(1)),
    }
}

fn napi_diagnostic_from_ng(diag: &NgDiagnostic, fs: &dyn FileSystem) -> NapiDiagnostic {
    let file = diag
        .file
        .map(|sf| sf.file_name().to_owned())
        .or_else(|| diag.file_name.clone());

    let (line, column) = match diag.start {
        Some(pos) => {
            if let Some(sf) = diag.file {
                let text_len = sf.text().len() as u32;
                let clamped = pos.min(text_len);
                let (l, c) = position_to_line_and_byte_offset(clamped, sf.ecma_line_map());
                (
                    Some((l as u32).saturating_add(1)),
                    Some(c.saturating_add(1)),
                )
            } else if let Some(file_name) = &file
                && let Ok(text) = fs.read_file(&fs.resolve(&[file_name.as_str()]))
            {
                let starts = compute_ecma_line_starts(&text);
                let clamped = pos.min(text.len() as u32);
                let (l, c) = position_to_line_and_byte_offset(clamped, &starts);
                (
                    Some((l as u32).saturating_add(1)),
                    Some(c.saturating_add(1)),
                )
            } else {
                (None, None)
            }
        }
        None => (None, None),
    };

    NapiDiagnostic {
        code: diag.code,
        category: diag.category.as_str().to_owned(),
        message: diag.flatten_message(),
        file,
        start: diag.start,
        length: diag.length,
        line,
        column,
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
            Some(NapiTemplateOptions {
                preserve_whitespaces: Some(false),
                encapsulation: Some("Emulated".to_owned()),
                styles: Some(vec![":host { display: inline-block; } .cta { color: red; }".to_owned()]),
                is_standalone: Some(true),
                compilation_mode: Some("full".to_owned()),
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
            Some(NapiTemplateOptions {
                preserve_whitespaces: Some(true),
                encapsulation: Some("None".to_owned()),
                styles: Some(vec![".badge { padding: 4px; }".to_owned()]),
                is_standalone: Some(false),
                compilation_mode: Some("partial".to_owned()),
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
            Some(NapiTemplateOptions {
                compilation_mode: Some("experimental-local".to_owned()),
                ..NapiTemplateOptions::default()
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
                NapiVirtualFile {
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
                NapiVirtualFile {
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
            Some(NapiTransformOptions {
                compilation_mode: Some("full".to_owned()),
                source_map: Some(false),
                strict_templates: Some(true),
                additional_files: Some(vec![
                    NapiVirtualFile {
                        path: "/src/hero.component.html".to_owned(),
                        content: "<h1>{{ heading | shout }}</h1>".to_owned(),
                    },
                    NapiVirtualFile {
                        path: "/src/hero.component.css".to_owned(),
                        content: "h1 { color: teal; }".to_owned(),
                    },
                ]),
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
            vec![NapiVirtualFile {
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
            Some(NapiTransformOptions {
                compilation_mode: Some("partial".to_owned()),
                source_map: None,
                strict_templates: Some(true),
                additional_files: None,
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
            vec![NapiVirtualFile {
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
            Some(NapiTransformOptions {
                compilation_mode: Some("experimental-local".to_owned()),
                source_map: Some(true),
                strict_templates: Some(false),
                additional_files: None,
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
                NapiVirtualFile {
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
                NapiVirtualFile {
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
            Some(NapiTransformOptions {
                compilation_mode: Some("full".to_owned()),
                source_map: None,
                strict_templates: Some(true),
                additional_files: None,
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
            Some(NapiLinkerOptions {
                source_mapping: Some(true),
                linker_jit_mode: Some(false),
                unknown_declaration_version_handling: Some("error".to_owned()),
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
            Some(NapiLinkerOptions {
                source_mapping: Some(false),
                ..NapiLinkerOptions::default()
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
            vec![NapiVirtualFile {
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
            Some(NapiTransformOptions {
                compilation_mode: Some("partial".to_owned()),
                source_map: Some(false),
                strict_templates: Some(true),
                additional_files: None,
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
            Some(NapiLinkerOptions {
                source_mapping: Some(false),
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("warn".to_owned()),
            }),
        );
        assert!(warn_res.linked);
        assert_eq!(warn_res.diagnostics.len(), 1);
        assert_eq!(warn_res.diagnostics[0].category, "warning");

        let err_res = link_file(
            "/node_modules/@ui/pipes/future.mjs".to_owned(),
            future_ver_pipe,
            Some(NapiLinkerOptions {
                source_mapping: Some(false),
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("error".to_owned()),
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
            Some(NapiLinkerOptions {
                source_mapping: None,
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("bogus".to_owned()),
            }),
        );
        assert!(!invalid_opt_res.linked);
        assert_eq!(invalid_opt_res.diagnostics.len(), 1);
        assert_eq!(invalid_opt_res.diagnostics[0].category, "error");
    }
}
