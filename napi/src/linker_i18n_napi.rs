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
    let want_wrap_pure = opts.wrap_pure_decorators.unwrap_or(false)
        && source.contains("__decorate")
        && (path.trim().is_empty() || is_package_side_effect_free(&path));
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
        if want_wrap_pure
            && let Some(wrapped) = wrap_pure_decorated_classes_inner(&source)
        {
            return LinkResult {
                code: wrapped,
                source_map: None,
                linked: true,
                diagnostics: Vec::new(),
            };
        }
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
        Ok(res) => {
            let mut out_code = res.code;
            let mut has_linked = res.has_linked_declarations;
            if want_wrap_pure
                && let Some(wrapped) = wrap_pure_decorated_classes_inner(&out_code)
            {
                out_code = wrapped;
                has_linked = true;
            }
            LinkResult {
                code: out_code,
                source_map: res.map_json,
                linked: has_linked,
                diagnostics,
            }
        }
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
        tsrs_ast::use_id_blocks();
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
            .map_or(4, std::num::NonZeroUsize::get);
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
    let opts = options.unwrap_or_default();
    let opts_key = format_linker_options_key(&opts);
    let disk: Option<Arc<disk_cache::NativeDiskCache>> = opts
        .cache_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(disk_cache::NativeDiskCache::open_for);
    let run_one = |f: VirtualFile| -> LinkResult {
        if let Some(ref d) = disk {
            link_file_cached_with_disk(Some(Arc::clone(d)), &opts_key, f.path, Some(f.content), &opts)
        } else {
            link_file(f.path, f.content, Some(opts.clone()))
        }
    };
    if files.len() <= 1 {
        return files.into_iter().map(run_one).collect();
    }
    let mut indexed: Vec<(usize, VirtualFile)> = files.into_iter().enumerate().collect();
    indexed.sort_unstable_by_key(|a| std::cmp::Reverse(a.1.content.len()));
    let mut ordered_results: Vec<(usize, LinkResult)> = linker_worker_pool().install(|| {
        indexed
            .into_par_iter()
            .with_max_len(1)
            .map(|(orig_idx, f)| {
                tsrs_ast::use_id_blocks();
                let res = run_one(f);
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


type LinkerMemEntry = (Arc<str>, Option<Arc<str>>, bool);

static LINKER_MEM_CACHE: std::sync::LazyLock<RwLock<FxHashMap<String, LinkerMemEntry>>> =
    std::sync::LazyLock::new(|| RwLock::new(FxHashMap::default()));

static LINKER_STAT_CACHE: std::sync::LazyLock<RwLock<FxHashMap<String, (u64, u128, String)>>> =
    std::sync::LazyLock::new(|| RwLock::new(FxHashMap::default()));

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedLinkerStat {
    len: u64,
    mtime_ns: u128,
    content_key: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedLinkerOutput {
    code: String,
    source_map: Option<String>,
    linked: bool,
}

const LINKER_STAT_BIN_MAGIC: &[u8; 8] = b"NGRSLST1";
const LINKER_OUT_BIN_MAGIC: &[u8; 8] = b"NGRSLNK1";

fn encode_linker_stat(stat: &PersistedLinkerStat) -> Vec<u8> {
    let mut out = Vec::with_capacity(36 + stat.content_key.len());
    out.extend_from_slice(LINKER_STAT_BIN_MAGIC);
    out.extend_from_slice(&stat.len.to_le_bytes());
    out.extend_from_slice(&stat.mtime_ns.to_le_bytes());
    out.extend_from_slice(&(stat.content_key.len() as u32).to_le_bytes());
    out.extend_from_slice(stat.content_key.as_bytes());
    out
}

fn decode_linker_stat(raw: &[u8]) -> Option<PersistedLinkerStat> {
    if raw.len() >= 36 && &raw[..8] == LINKER_STAT_BIN_MAGIC {
        let len = u64::from_le_bytes(raw[8..16].try_into().ok()?);
        let mtime_ns = u128::from_le_bytes(raw[16..32].try_into().ok()?);
        let klen = u32::from_le_bytes(raw[32..36].try_into().ok()?) as usize;
        let content_key = std::str::from_utf8(raw.get(36..36 + klen)?).ok()?.to_owned();
        return Some(PersistedLinkerStat {
            len,
            mtime_ns,
            content_key,
        });
    }
    serde_json::from_slice::<PersistedLinkerStat>(raw).ok()
}

fn encode_linker_output(code: &str, source_map: Option<&str>, linked: bool) -> Vec<u8> {
    let map_len = source_map.map_or(u32::MAX, |m| m.len() as u32);
    let mut out = Vec::with_capacity(17 + code.len() + source_map.map_or(0, str::len));
    out.extend_from_slice(LINKER_OUT_BIN_MAGIC);
    out.push(u8::from(linked));
    out.extend_from_slice(&(code.len() as u32).to_le_bytes());
    out.extend_from_slice(code.as_bytes());
    out.extend_from_slice(&map_len.to_le_bytes());
    if let Some(m) = source_map {
        out.extend_from_slice(m.as_bytes());
    }
    out
}

fn decode_linker_output(raw: &[u8]) -> Option<PersistedLinkerOutput> {
    if raw.len() >= 17 && &raw[..8] == LINKER_OUT_BIN_MAGIC {
        let linked = raw[8] != 0;
        let mut off = 9usize;
        let clen = u32::from_le_bytes(raw.get(off..off + 4)?.try_into().ok()?) as usize;
        off += 4;
        let code = std::str::from_utf8(raw.get(off..off + clen)?).ok()?.to_owned();
        off += clen;
        let mlen = u32::from_le_bytes(raw.get(off..off + 4)?.try_into().ok()?);
        off += 4;
        let source_map = if mlen == u32::MAX {
            None
        } else {
            Some(
                std::str::from_utf8(raw.get(off..off + mlen as usize)?)
                    .ok()?
                    .to_owned(),
            )
        };
        return Some(PersistedLinkerOutput {
            code,
            source_map,
            linked,
        });
    }
    serde_json::from_slice::<PersistedLinkerOutput>(raw).ok()
}

fn linker_file_len_and_mtime_ns(path: &str) -> Option<(u64, u128)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Some((meta.len(), mtime_ns))
}

fn format_linker_options_key(opts: &LinkerOptions) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}",
        env!("CARGO_PKG_VERSION"),
        u8::from(opts.source_mapping.unwrap_or(false)),
        u8::from(opts.linker_jit_mode.unwrap_or(false)),
        opts.unknown_declaration_version_handling
            .as_deref()
            .unwrap_or("error"),
        u8::from(opts.optimize_for_bundling.unwrap_or(false)),
        match opts.enable_css_var_namespacing {
            Some(true) => "1",
            Some(false) => "0",
            None => "auto",
        },
        u8::from(opts.wrap_pure_decorators.unwrap_or(false))
    )
}

fn lookup_cached_linker_output(
    disk: Option<&disk_cache::NativeDiskCache>,
    content_key: &str,
) -> Option<LinkResult> {
    if let Some((code, map, linked)) = LINKER_MEM_CACHE.read().unwrap().get(content_key) {
        return Some(LinkResult {
            code: code.to_string(),
            source_map: map.as_ref().map(ToString::to_string),
            linked: *linked,
            diagnostics: Vec::new(),
        });
    }
    let disk_ref = disk?;
    let bytes = disk_ref.get_bytes("linker-v2", content_key)?;
    let parsed = decode_linker_output(&bytes)?;
    let code_arc: Arc<str> = Arc::from(parsed.code.as_str());
    let map_arc: Option<Arc<str>> = parsed.source_map.as_deref().map(Arc::from);
    LINKER_MEM_CACHE.write().unwrap().insert(
        content_key.to_owned(),
        (Arc::clone(&code_arc), map_arc, parsed.linked),
    );
    Some(LinkResult {
        code: parsed.code,
        source_map: parsed.source_map,
        linked: parsed.linked,
        diagnostics: Vec::new(),
    })
}

/// Fast native-cached Partial-Ivy linker: checks `(size, mtime_ns)` -> in-memory Rust cache ->
/// `ngrs-cache.bin` (`linker-v2`) without hashing or copying multi-MB `.mjs` payloads in JS.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn link_file_cached(
    cache_dir: String,
    path: String,
    source: Option<String>,
    options: Option<LinkerOptions>,
) -> LinkResult {
    let opts = options.unwrap_or_default();
    let opts_key = format_linker_options_key(&opts);
    let disk = (!cache_dir.trim().is_empty()).then(|| disk_cache::NativeDiskCache::open_for(&cache_dir));
    link_file_cached_with_disk(disk, &opts_key, path, source, &opts)
}

fn link_file_cached_with_disk(
    disk: Option<Arc<disk_cache::NativeDiskCache>>,
    opts_key: &str,
    path: String,
    source: Option<String>,
    opts: &LinkerOptions,
) -> LinkResult {
    let effective_wrap_pure = opts.wrap_pure_decorators.unwrap_or(false)
        && (path.trim().is_empty() || is_package_side_effect_free(&path));
    let file_opts_key = format!("{opts_key}|wp={}", u8::from(effective_wrap_pure));
    let stat_info = (!path.trim().is_empty())
        .then(|| linker_file_len_and_mtime_ns(&path))
        .flatten()
        .filter(|(len, _)| source.as_ref().is_none_or(|s| s.len() as u64 == *len));
    let stat_key = format!("{file_opts_key}|{path}");

    // 1. O(1) stat-index hit (avoids reading or hashing multi-MB FESM2022 files completely!)
    if let Some((file_len, mtime_ns)) = stat_info {
        let mut matched_content_key: Option<String> = None;
        if let Some((s_len, s_mtime, c_key)) = LINKER_STAT_CACHE.read().unwrap().get(&stat_key)
            && *s_len == file_len
            && *s_mtime == mtime_ns
        {
            matched_content_key = Some(c_key.clone());
        } else if let Some(ref d) = disk
            && let Some(raw_stat) = d.get_bytes("linker-stat", &stat_key)
            && let Some(p_stat) = decode_linker_stat(&raw_stat)
            && p_stat.len == file_len
            && p_stat.mtime_ns == mtime_ns
        {
            LINKER_STAT_CACHE.write().unwrap().insert(
                stat_key.clone(),
                (file_len, mtime_ns, p_stat.content_key.clone()),
            );
            matched_content_key = Some(p_stat.content_key);
        }

        if let Some(ref c_key) = matched_content_key
            && let Some(mut hit) = lookup_cached_linker_output(disk.as_deref(), c_key)
        {
            if !hit.linked && hit.code.is_empty()
                && let Some(s) = source
            {
                hit.code = s;
            }
            return hit;
        }
    }

    // 2. Load source if caller passed `None`
    let source_was_none = source.is_none();
    let raw_source = match source {
        Some(s) => s,
        None => match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(err) => {
                return LinkResult {
                    code: String::new(),
                    source_map: None,
                    linked: false,
                    diagnostics: vec![NgrsDiagnostic {
                        code: DEFAULT_ERROR_CODE,
                        category: NgDiagnosticCategory::Error.as_str().to_owned(),
                        message: format!("Failed to read '{path}': {err}"),
                        file: (!path.is_empty()).then_some(path),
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
        },
    };

    // 3. Content-addressed lookup using fast 128-bit FNV-1a in Rust
    let content_key = fnv1a_128_hex(&[&file_opts_key, &raw_source]);
    if let Some(mut hit) = lookup_cached_linker_output(disk.as_deref(), &content_key) {
        if !hit.linked && hit.code.is_empty() && !source_was_none {
            hit.code = raw_source;
        }
        if let Some((file_len, mtime_ns)) = stat_info {
            LINKER_STAT_CACHE.write().unwrap().insert(
                stat_key.clone(),
                (file_len, mtime_ns, content_key.clone()),
            );
            if let Some(ref d) = disk {
                let stat_bytes = encode_linker_stat(&PersistedLinkerStat {
                    len: file_len,
                    mtime_ns,
                    content_key,
                });
                d.set_bytes("linker-stat", &stat_key, &stat_bytes);
            }
        }
        return hit;
    }

    // 4. Execute full Partial-Ivy linker & persist clean binary result
    let mut res = link_file(path, raw_source, Some(opts.clone()));
    if res.diagnostics.is_empty() {
        if res.linked {
            let code_arc: Arc<str> = Arc::from(res.code.as_str());
            let map_arc: Option<Arc<str>> = res.source_map.as_deref().map(Arc::from);
            LINKER_MEM_CACHE.write().unwrap().insert(
                content_key.clone(),
                (code_arc, map_arc, true),
            );
            if let Some(ref d) = disk {
                let out_bytes =
                    encode_linker_output(&res.code, res.source_map.as_deref(), true);
                d.set_bytes("linker-v2", &content_key, &out_bytes);
                if let Some((file_len, mtime_ns)) = stat_info {
                    let stat_bytes = encode_linker_stat(&PersistedLinkerStat {
                        len: file_len,
                        mtime_ns,
                        content_key: content_key.clone(),
                    });
                    LINKER_STAT_CACHE.write().unwrap().insert(
                        stat_key.clone(),
                        (file_len, mtime_ns, content_key),
                    );
                    d.set_bytes("linker-stat", &stat_key, &stat_bytes);
                }
            }
        } else {
            // Remember unlinked pass-through without retaining multi-MB vendor JS in RAM.
            LINKER_MEM_CACHE
                .write()
                .unwrap()
                .insert(content_key.clone(), (Arc::from(""), None, false));
            if let Some((file_len, mtime_ns)) = stat_info {
                LINKER_STAT_CACHE
                    .write()
                    .unwrap()
                    .insert(stat_key, (file_len, mtime_ns, content_key));
            }
            if source_was_none {
                res.code.clear();
            }
        }
    }
    res
}

pub struct LinkFileCachedAsyncTask {
    cache_dir: String,
    path: String,
    source: Option<String>,
    options: Option<LinkerOptions>,
}

#[napi]
impl napi::Task for LinkFileCachedAsyncTask {
    type Output = LinkResult;
    type JsValue = LinkResult;

    fn compute(&mut self) -> napi::Result<Self::Output> {
        tsrs_ast::use_id_blocks();
        let res = link_file_cached(
            std::mem::take(&mut self.cache_dir),
            std::mem::take(&mut self.path),
            self.source.take(),
            self.options.take(),
        );
        tsrs_core::ptr::release_own_arena();
        Ok(res)
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> napi::Result<Self::JsValue> {
        Ok(output)
    }
}

/// Asynchronous worker-pool variant of [`link_file_cached`] returning `Promise<LinkResult>`.
#[napi]
pub fn link_file_cached_async(
    cache_dir: String,
    path: String,
    source: Option<String>,
    options: Option<LinkerOptions>,
) -> napi::bindgen_prelude::AsyncTask<LinkFileCachedAsyncTask> {
    napi::bindgen_prelude::AsyncTask::new(LinkFileCachedAsyncTask {
        cache_dir,
        path,
        source,
        options,
    })
}

/// Multi-core Rayon batch variant of [`link_file_cached`] that links & caches all files against
/// `ngrs-cache.bin` (`NGRSLST1` stat index + `NGRSLNK1` binary output) in one N-API call.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn link_files_cached(
    cache_dir: String,
    files: Vec<LinkerBatchFile>,
    options: Option<LinkerOptions>,
) -> Vec<LinkResult> {
    use rayon::prelude::*;
    let opts = options.unwrap_or_default();
    let opts_key = format_linker_options_key(&opts);
    let disk = (!cache_dir.trim().is_empty())
        .then(|| disk_cache::NativeDiskCache::open_for(&cache_dir));

    if files.len() <= 1 {
        return files
            .into_iter()
            .map(|f| {
                link_file_cached_with_disk(
                    disk.clone(),
                    &opts_key,
                    f.path,
                    f.content,
                    &opts,
                )
            })
            .collect();
    }

    let mut indexed: Vec<(usize, LinkerBatchFile)> = files.into_iter().enumerate().collect();
    indexed.sort_unstable_by_key(|a| {
        std::cmp::Reverse(a.1.content.as_ref().map_or(4096, String::len))
    });
    let mut ordered: Vec<(usize, LinkResult)> = linker_worker_pool().install(|| {
        indexed
            .into_par_iter()
            .with_max_len(1)
            .map(|(idx, f)| {
                tsrs_ast::use_id_blocks();
                let res = link_file_cached_with_disk(
                    disk.clone(),
                    &opts_key,
                    f.path,
                    f.content,
                    &opts,
                );
                tsrs_core::ptr::release_own_arena();
                (idx, res)
            })
            .collect()
    });
    ordered.sort_unstable_by_key(|(idx, _)| *idx);
    ordered.into_iter().map(|(_, r)| r).collect()
}

pub struct LinkFilesCachedAsyncTask {
    cache_dir: String,
    files: Vec<LinkerBatchFile>,
    options: Option<LinkerOptions>,
}

#[napi]
impl napi::Task for LinkFilesCachedAsyncTask {
    type Output = Vec<LinkResult>;
    type JsValue = Vec<LinkResult>;

    fn compute(&mut self) -> napi::Result<Self::Output> {
        Ok(link_files_cached(
            std::mem::take(&mut self.cache_dir),
            std::mem::take(&mut self.files),
            self.options.take(),
        ))
    }

    fn resolve(&mut self, _env: napi::Env, output: Self::Output) -> napi::Result<Self::JsValue> {
        Ok(output)
    }
}

/// Asynchronous multi-core Rayon variant of [`link_files_cached`] returning `Promise<LinkResult[]>`.
#[napi]
pub fn link_files_cached_async(
    cache_dir: String,
    files: Vec<LinkerBatchFile>,
    options: Option<LinkerOptions>,
) -> napi::bindgen_prelude::AsyncTask<LinkFilesCachedAsyncTask> {
    napi::bindgen_prelude::AsyncTask::new(LinkFilesCachedAsyncTask {
        cache_dir,
        files,
        options,
    })
}

static CSS_VAR_NS_CACHE: std::sync::LazyLock<RwLock<FxHashMap<String, bool>>> =
    std::sync::LazyLock::new(|| RwLock::new(FxHashMap::default()));

/// Detects whether the workspace installed under or above `start_dir` uses an Angular runtime
/// supporting `%NS%` CSS custom-property namespacing (`provideCssVarNamespacing` / Angular >= 22.4).
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn detect_workspace_css_var_namespacing(start_dir: String) -> bool {
    let base = if start_dir.trim().is_empty() {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    } else {
        PathBuf::from(&start_dir)
    };
    let root = strip_windows_verbatim_path(std::fs::canonicalize(&base).unwrap_or(base));
    let key = root.to_string_lossy().into_owned();
    if let Some(&cached) = CSS_VAR_NS_CACHE.read().unwrap().get(&key) {
        return cached;
    }

    let mut cur: Option<&Path> = Some(root.as_path());
    let mut supported = false;
    while let Some(dir) = cur {
        let pb_pkg = dir.join("node_modules/@angular/platform-browser/package.json");
        if pb_pkg.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&pb_pkg)
                && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            {
                let ver = val
                    .get("version")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .trim();
                let major: u32 = ver
                    .split('.')
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                if !ver.is_empty() && !ver.starts_with("0.0.0") && major < 22 {
                    supported = false;
                    break;
                }
                for rel in [
                    "types/platform-browser.d.ts",
                    "index.d.ts",
                    "fesm2022/platform-browser.mjs",
                ] {
                    let cand = dir.join("node_modules/@angular/platform-browser").join(rel);
                    if let Ok(text) = std::fs::read_to_string(&cand) {
                        supported = text.contains("provideCssVarNamespacing")
                            || text.contains("CSS_VAR_NAMESPACE");
                        break;
                    }
                }
            }
            break;
        }

        let core_pkg = dir.join("node_modules/@angular/core/package.json");
        if core_pkg.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&core_pkg)
                && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            {
                let ver = val
                    .get("version")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .trim();
                let mut parts = ver.split('.');
                let major: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                let minor: u32 = parts
                    .next()
                    .and_then(|s| {
                        s.chars()
                            .take_while(char::is_ascii_digit)
                            .collect::<String>()
                            .parse()
                            .ok()
                    })
                    .unwrap_or(0);
                supported = !ver.starts_with("0.0.0") && (major > 22 || (major == 22 && minor >= 4));
            }
            break;
        }
        cur = dir.parent();
    }

    CSS_VAR_NS_CACHE.write().unwrap().insert(key, supported);
    supported
}

type SideEffectDirCacheEntry = (Option<(String, u64, u128)>, bool);

static SIDE_EFFECT_FREE_DIR_CACHE: std::sync::LazyLock<
    RwLock<FxHashMap<String, SideEffectDirCacheEntry>>,
> = std::sync::LazyLock::new(|| RwLock::new(FxHashMap::default()));

pub(crate) fn is_package_side_effect_free(abs_file_path: &str) -> bool {
    let Some(start_dir) = Path::new(abs_file_path).parent() else {
        return false;
    };
    let dir_key = start_dir.to_string_lossy().into_owned();
    if let Some((pkg_meta, cached)) = SIDE_EFFECT_FREE_DIR_CACHE
        .read()
        .unwrap()
        .get(&dir_key)
        .cloned()
    {
        match pkg_meta {
            Some((ref pkg_str, len, mtime_ns)) => {
                if linker_file_len_and_mtime_ns(pkg_str) == Some((len, mtime_ns)) {
                    return cached;
                }
            }
            None => return cached,
        }
    }
    let mut cur: Option<&Path> = Some(start_dir);
    let mut result = false;
    let mut found_meta: Option<(String, u64, u128)> = None;
    for _ in 0..6 {
        let Some(d) = cur else { break };
        let pkg_path = d.join("package.json");
        if pkg_path.is_file() {
            let pkg_str = pkg_path.to_string_lossy().into_owned();
            if let Some((len, mtime_ns)) = linker_file_len_and_mtime_ns(&pkg_str) {
                found_meta = Some((pkg_str, len, mtime_ns));
            }
            if let Ok(raw) = std::fs::read_to_string(&pkg_path)
                && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            {
                result = val.get("sideEffects") == Some(&serde_json::Value::Bool(false));
            }
            break;
        }
        cur = d.parent();
    }
    SIDE_EFFECT_FREE_DIR_CACHE
        .write()
        .unwrap()
        .insert(dir_key, (found_meta, result));
    result
}

fn is_js_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_js_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

fn find_matching_js_delim(bytes: &[u8], open_idx: usize, open_ch: u8, close_ch: u8) -> Option<usize> {
    let mut depth = 1usize;
    let mut i = open_idx + 1;
    while i < bytes.len() {
        let ch = bytes[i];
        if ch == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if ch == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if ch == b'\'' || ch == b'"' || ch == b'`' {
            let q = ch;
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
        if ch == open_ch {
            depth += 1;
        } else if ch == close_ch {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn parse_js_ident(code: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = code.as_bytes();
    if start >= bytes.len() || !is_js_ident_start(bytes[start]) {
        return None;
    }
    let mut end = start + 1;
    while end < bytes.len() && is_js_ident_cont(bytes[end]) {
        end += 1;
    }
    Some((&code[start..end], end))
}

fn skip_inline_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    i
}

fn skip_all_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn call_body_targets_class(call_body: &str, class_name: &str) -> bool {
    let bytes = call_body.as_bytes();
    let mut i = 0usize;
    while let Some(rel_comma) = call_body[i..].find(',') {
        let comma_pos = i + rel_comma;
        let after_ws = skip_all_ws(bytes, comma_pos + 1);
        if call_body[after_ws..].starts_with(class_name) {
            let after_cls = after_ws + class_name.len();
            if after_cls >= bytes.len() || !is_js_ident_cont(bytes[after_cls]) {
                return true;
            }
        }
        i = comma_pos + 1;
    }
    false
}

pub(crate) fn wrap_pure_decorated_classes_inner(code: &str) -> Option<String> {
    if !code.contains("__decorate") {
        return None;
    }
    let bytes = code.as_bytes();
    let mut out = String::with_capacity(code.len() + 128);
    let mut cursor = 0usize;
    let mut line_start = 0usize;
    let mut changed = false;

    while line_start < bytes.len() {
        if line_start < cursor {
            if let Some(nl) = code[cursor..].find('\n') {
                line_start = cursor + nl + 1;
                continue;
            }
            break;
        }
        let indent_end = skip_inline_ws(bytes, line_start);
        let indent = &code[line_start..indent_end];
        let mut p = indent_end;

        let mut export_prefix = "";
        if let Some(("export", after_exp)) = parse_js_ident(code, p)
            && after_exp < bytes.len()
            && (bytes[after_exp] == b' ' || bytes[after_exp] == b'\t')
        {
            let after_exp_ws = skip_inline_ws(bytes, after_exp);
            export_prefix = &code[p..after_exp_ws];
            p = after_exp_ws;
        }

        let mut matched_class: Option<(&str, usize)> = None;
        if let Some((kw, after_kw)) = parse_js_ident(code, p) {
            if matches!(kw, "let" | "var" | "const") {
                let after_kw_ws = skip_inline_ws(bytes, after_kw);
                if after_kw_ws > after_kw
                    && let Some((cls_name, after_name)) = parse_js_ident(code, after_kw_ws)
                {
                    let eq_pos = skip_inline_ws(bytes, after_name);
                    if bytes.get(eq_pos) == Some(&b'=') {
                        let rhs = skip_inline_ws(bytes, eq_pos + 1);
                        if let Some(("class", after_cls_kw)) = parse_js_ident(code, rhs)
                            && let Some(rel_brace) = code[after_cls_kw..].find('{')
                        {
                            let brace_idx = after_cls_kw + rel_brace;
                            if !code[after_cls_kw..brace_idx].contains(';') {
                                matched_class = Some((cls_name, brace_idx));
                            }
                        }
                    }
                }
            } else if kw == "class" {
                let after_kw_ws = skip_inline_ws(bytes, after_kw);
                if after_kw_ws > after_kw
                    && let Some((cls_name, after_name)) = parse_js_ident(code, after_kw_ws)
                    && let Some(rel_brace) = code[after_name..].find('{')
                {
                    let brace_idx = after_name + rel_brace;
                    if !code[after_name..brace_idx].contains(';') {
                        matched_class = Some((cls_name, brace_idx));
                    }
                }
            }
        }

        if let Some((class_name, open_brace_idx)) = matched_class
            && let Some(close_brace_idx) =
                find_matching_js_delim(bytes, open_brace_idx, b'{', b'}')
        {
            let mut after_class = close_brace_idx + 1;
            if bytes.get(after_class) == Some(&b';') {
                after_class += 1;
            }

            let mut tail_cursor = after_class;
            let mut decorate_count = 0usize;
            while tail_cursor < bytes.len() {
                let mut q = skip_all_ws(bytes, tail_cursor);
                let Some((first_ident, after_first)) = parse_js_ident(code, q) else {
                    break;
                };
                q = skip_all_ws(bytes, after_first);
                let dec_ident = if bytes.get(q) == Some(&b'=') {
                    if first_ident != class_name {
                        break;
                    }
                    q = skip_all_ws(bytes, q + 1);
                    let Some((id2, after_id2)) = parse_js_ident(code, q) else {
                        break;
                    };
                    q = after_id2;
                    if bytes.get(q) == Some(&b'.') {
                        let Some((id3, after_id3)) = parse_js_ident(code, q + 1) else {
                            break;
                        };
                        q = after_id3;
                        id3
                    } else {
                        id2
                    }
                } else if bytes.get(q) == Some(&b'.') {
                    let Some((id2, after_id2)) = parse_js_ident(code, q + 1) else {
                        break;
                    };
                    q = after_id2;
                    id2
                } else {
                    first_ident
                };

                if dec_ident != "__decorate" {
                    break;
                }
                let open_paren = skip_all_ws(bytes, q);
                if bytes.get(open_paren) != Some(&b'(') {
                    break;
                }
                let Some(close_paren) =
                    find_matching_js_delim(bytes, open_paren, b'(', b')')
                else {
                    break;
                };
                let call_body = &code[open_paren + 1..close_paren];
                if !call_body_targets_class(call_body, class_name) {
                    break;
                }
                let mut next_tail = close_paren + 1;
                if bytes.get(next_tail) == Some(&b';') {
                    next_tail += 1;
                }
                tail_cursor = next_tail;
                decorate_count += 1;
            }

            if decorate_count > 0 {
                out.push_str(&code[cursor..line_start]);
                let raw_class_decl =
                    code[line_start + indent.len() + export_prefix.len()..after_class].trim();
                let inner_decl = if let Some(rest) = raw_class_decl.strip_prefix("var ") {
                    format!("let {rest}")
                } else if let Some(rest) = raw_class_decl.strip_prefix("const ") {
                    format!("let {rest}")
                } else if raw_class_decl.starts_with("let ") {
                    raw_class_decl.to_owned()
                } else {
                    format!("let {class_name} = {};", raw_class_decl.trim_end_matches(';'))
                };
                let decorate_block = code[after_class..tail_cursor].trim();
                use std::fmt::Write as _;
                let _ = write!(
                    out,
                    "{indent}{export_prefix}let {class_name} = /*#__PURE__*/ (() => {{\n  {inner_decl}\n  {decorate_block}\n  return {class_name};\n}})();"
                );
                cursor = tail_cursor;
                line_start = tail_cursor;
                changed = true;
                continue;
            }
        }

        if let Some(nl) = code[line_start..].find('\n') {
            line_start += nl + 1;
        } else {
            break;
        }
    }

    if !changed {
        return None;
    }
    out.push_str(&code[cursor..]);
    Some(out)
}

/// Wraps top-level TypeScript `__decorate([...], ClassName...)` class sequences in
/// `/*#__PURE__*/ (() => { ... })()` for tree-shaking in `sideEffects: false` packages.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn wrap_pure_decorated_classes(code: String) -> String {
    wrap_pure_decorated_classes_inner(&code).unwrap_or(code)
}
