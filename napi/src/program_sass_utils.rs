//! Workspace Configuration, Native `grass_compiler` Sass Resource Pipeline, and Path/SourceMap
//! Helpers for [`crate::NgrsProgram`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

use indexmap::IndexMap;
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileSystem, OsFileSystem, PathManipulation, ReadonlyFileSystem,
};
use ngrs_ngtsc::perform_compile::{
    ParsedConfiguration, calc_project_file_and_base_path, read_configuration_with_fs,
};
use ngrs_ngtsc::sourcemaps::{RawSourceMap, SourceMapSegment, encode_vlq_mappings};
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::SourceFile;
use tsrs_compiler::Program;
use tsrs_core::{CompilerOptions, P, Tristate};
use tsrs_tsoptions::outputpaths::{self, ForceEmitPaths};

use crate::program_napi::ProjectOverlayFileSystem;
use crate::program_snapshot::{fnv1a_128_hex, stat_mtime_and_size};
use crate::sass_napi::{
    CollectingSassLogger, SharedSassFsCache, TrackingSassFs,
    collect_all_sass_warnings_for_compilation,
};
use crate::{
    CompilationMode, NgrsDiagnostic, NgrsProgramOptions, NgrsRelatedInformation, disk_cache,
    is_typescript_source_path, parse_compilation_mode,
};

pub(crate) struct DiskSassCacheEntry {
    css: String,
    partials: Vec<(String, u64, u32, u64)>,
}

const SASS_CACHE_MAGIC: &[u8; 8] = b"NGRSSAS1";

fn encode_disk_sass_entry(entry: &DiskSassCacheEntry) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + entry.css.len() + entry.partials.len() * 64);
    out.extend_from_slice(SASS_CACHE_MAGIC);
    out.extend_from_slice(&(entry.css.len() as u32).to_le_bytes());
    out.extend_from_slice(entry.css.as_bytes());
    out.extend_from_slice(&(entry.partials.len() as u32).to_le_bytes());
    for (p, secs, nanos, sz) in &entry.partials {
        out.extend_from_slice(&(p.len() as u32).to_le_bytes());
        out.extend_from_slice(p.as_bytes());
        out.extend_from_slice(&secs.to_le_bytes());
        out.extend_from_slice(&nanos.to_le_bytes());
        out.extend_from_slice(&sz.to_le_bytes());
    }
    out
}

fn decode_disk_sass_entry(raw: &[u8]) -> Option<DiskSassCacheEntry> {
    if raw.len() < 16 || &raw[..8] != SASS_CACHE_MAGIC {
        return None;
    }
    let mut off = 8usize;
    let css_len = u32::from_le_bytes(raw.get(off..off + 4)?.try_into().ok()?) as usize;
    off += 4;
    let css = std::str::from_utf8(raw.get(off..off + css_len)?).ok()?.to_owned();
    off += css_len;
    let part_len = u32::from_le_bytes(raw.get(off..off + 4)?.try_into().ok()?) as usize;
    off += 4;
    if part_len > 100_000 {
        return None;
    }
    let mut partials = Vec::with_capacity(part_len.min(256));
    for _ in 0..part_len {
        let plen = u32::from_le_bytes(raw.get(off..off + 4)?.try_into().ok()?) as usize;
        off += 4;
        let path = std::str::from_utf8(raw.get(off..off + plen)?).ok()?.to_owned();
        off += plen;
        let secs = u64::from_le_bytes(raw.get(off..off + 8)?.try_into().ok()?);
        off += 8;
        let nanos = u32::from_le_bytes(raw.get(off..off + 4)?.try_into().ok()?);
        off += 4;
        let sz = u64::from_le_bytes(raw.get(off..off + 8)?.try_into().ok()?);
        off += 8;
        partials.push((path, secs, nanos, sz));
    }
    Some(DiskSassCacheEntry { css, partials })
}

struct SassPermitGuard<'a>(&'a (Mutex<usize>, Condvar));

impl Drop for SassPermitGuard<'_> {
    fn drop(&mut self) {
        let (lock, cvar) = self.0;
        let mut permits = lock.lock().unwrap();
        *permits += 1;
        cvar.notify_one();
    }
}

pub(crate) fn append_unique_sass_warnings(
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

    let mut extra_paths: Vec<PathBuf> = include_paths.iter().map(PathBuf::from).collect();
    let base_pb = PathBuf::from(base_path.as_str());
    if !extra_paths.contains(&base_pb) {
        extra_paths.push(base_pb.clone());
    }
    let mut cursor: Option<&Path> = Some(base_pb.as_path());
    while let Some(dir) = cursor {
        let nm = dir.join("node_modules");
        if nm.is_dir() && !extra_paths.contains(&nm) {
            extra_paths.push(nm);
        }
        cursor = dir.parent();
    }

    let shared_sass_cache = Arc::new(SharedSassFsCache::default());
    let default_sass_concurrency = std::thread::available_parallelism()
        .map_or(8, |n| n.get().clamp(4, 16));
    let sass_max_concurrency = std::env::var("NGRS_SASS_CONCURRENCY")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(default_sass_concurrency);
    let sass_semaphore = Arc::new((Mutex::new(sass_max_concurrency), Condvar::new()));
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
                    .canonicalize_cached(Path::new(res_file)).map_or_else(|_| norm_style.clone(), |p| normalize_forward_slashes(&p.to_string_lossy()));

                let cache_key = fnv1a_128_hex(&[
                    "ngrs-sass-v2",
                    &canon_style,
                    data,
                    &extra_paths_key,
                    &silence_key,
                ]);
                if let Some(ref disk_cache) = sass_disk_cache
                    && let Some(raw_entry) = disk_cache.get_bytes("sass", &cache_key)
                    && let Some(cached) = decode_disk_sass_entry(&raw_entry)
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
                    let _permit = SassPermitGuard(&sass_semaphore);
                    grass_compiler::from_path(res_file, &opts)
                };

                if let Ok(css) = sass_result {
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
                        if has_warnings {
                            warn_guard.insert(canon_style.clone(), style_warnings);
                        } else {
                            warn_guard.shift_remove(&canon_style);
                        }
                    }
                    if !has_warnings && let Some(ref disk_cache) = sass_disk_cache {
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
                            disk_cache.set_bytes("sass", &cache_key, &encode_disk_sass_entry(&disk_entry));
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
                } else {
                    failed_external_sass
                        .lock()
                        .unwrap()
                        .insert(normalize_forward_slashes(res_file));
                    Ok(None)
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

pub(crate) fn detect_workspace_root_for_tsconfig(
    tsconfig_path: &str,
    fs: &dyn FileSystem,
) -> Option<String> {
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
    if let Some(strip) = project_options.strip_styles {
        config.ng_options.strip_styles = strip;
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
        std::env::var("NGRS_FAST").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    });
    if fast_mode {
        tsrs_core::fast::set_enabled(true);
        tsrs_compiler::enable_lazy_dts();
    }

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
                config.ts_options.checkers = None;
            } else if project_options.one_shot == Some(true) || fast_mode {
                config.ts_options.checkers = Some(4);
            } else {
                config.ts_options.checkers = Some(2);
            }
        }
    }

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
    config.ts_options.no_emit = Tristate::False;
    config.ts_options.out_dir.clear();
    if config.ng_options.compilation_mode == CompilationMode::Local {
        config.ts_options.no_emit_on_error = Tristate::False;
    }
    config.ng_options.ts_options = P::new(config.ts_options.clone());
    config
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
            let mut rebuilt = crate::strip_windows_verbatim_str(real_ancestor.as_str()).to_owned();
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
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..=i + 2])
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
    if js_path.is_empty() {
        default_stem_js_path(sf.file_name())
    } else {
        js_path.to_owned()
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
