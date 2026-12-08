//! Ivy Partial-Declaration Linker & i18n Extraction N-API Bindings.

use super::*;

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
pub(crate) fn linker_worker_pool() -> &'static rayon::ThreadPool {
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

