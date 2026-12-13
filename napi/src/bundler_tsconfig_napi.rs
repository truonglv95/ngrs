//! Native Rust JSONC Stripper, Bundler `tsconfig` Normalizer, `paths` / APF Resolver & Linked Package Scanner.

use super::*;
use serde_json::{Map, Value};

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiTsconfigPathMapping {
    pub pattern: String,
    pub has_wildcard: bool,
    pub is_base_url_fallback: bool,
    pub prefix: String,
    pub suffix: String,
    pub targets: Vec<String>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiMissingNodeModulesAlias {
    pub pkg_name: String,
    pub target_dir: String,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiLinkedPackagesResult {
    pub allow_dirs: Vec<String>,
    pub js_package_names: Vec<String>,
    pub js_real_dirs: Vec<String>,
    pub missing_node_modules_aliases: Vec<NapiMissingNodeModulesAlias>,
}

fn to_posix(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn normalize_path_lexically(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn resolve_abs(base_dir: &Path, target: &str) -> PathBuf {
    let p = Path::new(target);
    if p.is_absolute() {
        normalize_path_lexically(p)
    } else {
        normalize_path_lexically(&base_dir.join(p))
    }
}

fn relative_posix(from_dir: &Path, to_path: &Path) -> String {
    use std::path::Component;
    let from_norm = normalize_path_lexically(from_dir);
    let to_norm = normalize_path_lexically(to_path);
    let from_comps: Vec<Component<'_>> = from_norm.components().collect();
    let to_comps: Vec<Component<'_>> = to_norm.components().collect();

    if from_comps.first() != to_comps.first() {
        return to_posix(&to_norm);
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
    for c in &to_comps[common..] {
        parts.push(c.as_os_str().to_string_lossy().into_owned());
    }
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

fn has_dts_suffix(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    lower.ends_with(".d.ts") || lower.ends_with(".d.mts") || lower.ends_with(".d.cts")
}

/// String-aware JSONC stripper for `tsconfig*.json` that preserves `/*`, `//`, and `,` inside
/// `"..."` string literals while stripping line comments, block comments, and trailing commas.
#[napi(js_name = "stripJsonc")]
#[allow(clippy::needless_pass_by_value)]
pub fn strip_jsonc(text: String) -> String {
    strip_jsonc_str(&text)
}

pub(crate) fn strip_jsonc_str(text: &str) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = Vec::with_capacity(len);
    let mut i = 0usize;
    let mut in_string = false;

    while i < len {
        let ch = bytes[i];
        if in_string {
            out.push(ch);
            if ch == b'\\' && i + 1 < len {
                out.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if ch == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        if ch == b'"' {
            in_string = true;
            out.push(ch);
            i += 1;
            continue;
        }

        if ch == b'/' && i + 1 < len {
            let next = bytes[i + 1];
            if next == b'/' {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if next == b'*' {
                i += 2;
                while i < len {
                    if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    if bytes[i] == b'\n' {
                        out.push(b'\n');
                    }
                    i += 1;
                }
                continue;
            }
        }

        if ch == b',' {
            let mut look = i + 1;
            while look < len {
                let ws = bytes[look];
                if matches!(ws, b' ' | b'\t' | b'\r' | b'\n') {
                    look += 1;
                    continue;
                }
                if ws == b'/' && look + 1 < len && bytes[look + 1] == b'/' {
                    look += 2;
                    while look < len && bytes[look] != b'\n' {
                        look += 1;
                    }
                    continue;
                }
                if ws == b'/' && look + 1 < len && bytes[look + 1] == b'*' {
                    look += 2;
                    while look < len
                        && !(bytes[look] == b'*' && look + 1 < len && bytes[look + 1] == b'/')
                    {
                        look += 1;
                    }
                    if look < len {
                        look += 2;
                    }
                    continue;
                }
                break;
            }
            if look < len && (bytes[look] == b'}' || bytes[look] == b']') {
                i += 1;
                continue;
            }
        }

        out.push(ch);
        i += 1;
    }

    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

fn resolve_extended_tsconfig_path(from_config_file: &Path, extends_spec: &str) -> Option<PathBuf> {
    if extends_spec.is_empty() {
        return None;
    }
    let config_dir = from_config_file.parent()?;
    if extends_spec.starts_with('.') || Path::new(extends_spec).is_absolute() {
        let base = resolve_abs(config_dir, extends_spec);
        for cand in [
            base.clone(),
            PathBuf::from(format!("{}.json", base.display())),
            base.join("tsconfig.json"),
        ] {
            if cand.is_file() {
                return Some(cand);
            }
        }
        return None;
    }

    // Walk up `node_modules` from `config_dir` (matching Node `require.resolve(extendsSpec)`)
    let mut cur: Option<&Path> = Some(config_dir);
    while let Some(dir) = cur {
        let nm_target = dir.join("node_modules").join(extends_spec);
        for cand in [
            nm_target.clone(),
            PathBuf::from(format!("{}.json", nm_target.display())),
            nm_target.join("tsconfig.json"),
        ] {
            if cand.is_file() {
                return Some(cand);
            }
        }
        let pkg_json = nm_target.join("package.json");
        if pkg_json.is_file()
            && let Ok(raw) = std::fs::read_to_string(&pkg_json)
            && let Ok(val) = serde_json::from_str::<Value>(&raw)
            && let Some(ts_rel) = val
                .get("tsconfig")
                .or_else(|| val.get("main"))
                .and_then(Value::as_str)
        {
            let resolved = resolve_abs(&nm_target, ts_rel);
            if resolved.is_file() {
                return Some(resolved);
            }
        }
        cur = dir.parent();
    }

    let fallback = if Path::new(extends_spec)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        resolve_abs(config_dir, extends_spec)
    } else {
        resolve_abs(config_dir, &format!("{extends_spec}.json"))
    };
    fallback.is_file().then_some(fallback)
}

fn pick_package_export_runtime_rel(exp_node: &Value) -> Option<&str> {
    match exp_node {
        Value::String(s) => (!has_dts_suffix(s)).then_some(s.as_str()),
        Value::Object(map) => {
            for key in [
                "es2022", "esm2022", "fesm2022", "es2020", "import", "module", "browser",
                "default", "require",
            ] {
                if let Some(v) = map.get(key)
                    && let Some(picked) = pick_package_export_runtime_rel(v)
                {
                    return Some(picked);
                }
            }
            None
        }
        _ => None,
    }
}

fn resolve_local_apf_runtime_entry(abs_target: &Path) -> Option<PathBuf> {
    let target_str = to_posix(abs_target);
    if target_str.is_empty() || target_str.contains('*') || target_str.contains("/node_modules/") {
        return None;
    }

    let dir: PathBuf = if abs_target.is_dir() {
        abs_target.to_path_buf()
    } else if has_dts_suffix(&target_str)
        || [".d.ts", ".d.mts", ".d.cts"]
            .iter()
            .any(|ext| PathBuf::from(format!("{}{ext}", abs_target.display())).is_file())
    {
        let p = abs_target.parent()?;
        if !p.is_dir() {
            return None;
        }
        p.to_path_buf()
    } else {
        return None;
    };

    // 1. Check `package.json` directly inside `dir`
    let own_pkg = dir.join("package.json");
    if own_pkg.is_file()
        && let Ok(raw) = std::fs::read_to_string(&own_pkg)
        && let Ok(pkg) = serde_json::from_str::<Value>(&raw)
    {
        let exp_root = pkg
            .get("exports")
            .and_then(|e| e.get(".").or(Some(e)));
        let rel_opt = exp_root
            .and_then(pick_package_export_runtime_rel)
            .or_else(|| {
                ["fesm2022", "es2022", "esm2022", "module", "main"]
                    .into_iter()
                    .find_map(|k| pkg.get(k).and_then(Value::as_str))
            });
        if let Some(rel) = rel_opt
            && !has_dts_suffix(rel)
        {
            let resolved = resolve_abs(&dir, rel);
            if resolved.is_file() {
                return Some(resolved);
            }
        }
    }

    // 2. Check parent package's `exports["./<subpath>"]` for APF secondary entry points
    let mut parent_dir = dir.as_path();
    for _ in 0..3 {
        let Some(next_parent) = parent_dir.parent() else {
            break;
        };
        if next_parent == parent_dir {
            break;
        }
        parent_dir = next_parent;
        let parent_pkg = parent_dir.join("package.json");
        if !parent_pkg.is_file() {
            continue;
        }
        if let Ok(raw) = std::fs::read_to_string(&parent_pkg)
            && let Ok(pkg) = serde_json::from_str::<Value>(&raw)
            && let Some(exports_obj) = pkg.get("exports").and_then(Value::as_object)
        {
            let sub_rel = relative_posix(parent_dir, &dir);
            let sub_key = format!("./{sub_rel}");
            if let Some(sub_exp) = exports_obj.get(&sub_key)
                && let Some(rel) = pick_package_export_runtime_rel(sub_exp)
            {
                let resolved = resolve_abs(parent_dir, rel);
                if resolved.is_file() {
                    return Some(resolved);
                }
            }
        }
    }

    None
}

fn is_dts_only_runtime_target(abs_target: &Path) -> bool {
    let target_str = to_posix(abs_target);
    if has_dts_suffix(&target_str) {
        return true;
    }
    if target_str.contains('*') {
        return false;
    }
    for ext in ["", ".ts", ".tsx", ".mts", ".mjs", ".js", ".cjs"] {
        let cand_str = format!("{}{ext}", abs_target.display());
        if !has_dts_suffix(&cand_str) && Path::new(&cand_str).is_file() {
            return false;
        }
    }
    for dts_ext in [".d.ts", ".d.mts", ".d.cts"] {
        if PathBuf::from(format!("{}{dts_ext}", abs_target.display())).is_file() {
            return true;
        }
    }
    if target_str.contains("/node_modules/")
        && abs_target.is_dir()
        && !abs_target.join("package.json").exists()
    {
        let has_idx = ["index.mjs", "index.js", "index.cjs", "index.ts", "index.mts"]
            .iter()
            .any(|idx| abs_target.join(idx).exists());
        if !has_idx {
            return true;
        }
    }
    false
}

struct TsconfigChainNode {
    file: PathBuf,
    dir: PathBuf,
    mtime_ns: u128,
    size: u64,
    compiler_options: Map<String, Value>,
}

fn collect_tsconfig_chain(
    cfg_path: &Path,
    visited: &mut FxHashSet<PathBuf>,
    chain: &mut Vec<TsconfigChainNode>,
) {
    let abs = normalize_path_lexically(cfg_path);
    if !visited.insert(abs.clone()) || !abs.is_file() {
        return;
    }
    let Ok(meta) = std::fs::metadata(&abs) else {
        return;
    };
    let Ok(raw_text) = std::fs::read_to_string(&abs) else {
        return;
    };
    let clean_text = raw_text.trim_start_matches('\u{feff}');
    let Ok(parsed) = serde_json::from_str::<Value>(&strip_jsonc_str(clean_text)) else {
        return;
    };

    if let Some(ext_val) = parsed.get("extends") {
        match ext_val {
            Value::String(s) => {
                if let Some(ext_cand) = resolve_extended_tsconfig_path(&abs, s) {
                    collect_tsconfig_chain(&ext_cand, visited, chain);
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    if let Some(s) = item.as_str()
                        && let Some(ext_cand) = resolve_extended_tsconfig_path(&abs, s)
                    {
                        collect_tsconfig_chain(&ext_cand, visited, chain);
                    }
                }
            }
            _ => {}
        }
    }

    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let compiler_options = parsed
        .get("compilerOptions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let dir = abs.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    chain.push(TsconfigChainNode {
        file: abs,
        dir,
        mtime_ns,
        size: meta.len(),
        compiler_options,
    });
}

static BUNDLER_TSCONFIG_CACHE: std::sync::LazyLock<RwLock<FxHashMap<String, (String, String)>>> =
    std::sync::LazyLock::new(|| RwLock::new(FxHashMap::default()));

/// Returns a bundler-safe `tsconfig.json` path for `tsconfig_file` (stripping `.d.ts`-only
/// `node_modules` `paths` targets and resolving local APF directories to runtime FESM `.mjs` files).
#[napi(js_name = "prepareBundlerTsconfig")]
#[allow(clippy::needless_pass_by_value)]
pub fn prepare_bundler_tsconfig(tsconfig_file: String) -> Option<String> {
    if tsconfig_file.trim().is_empty() {
        return None;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let abs_root = resolve_abs(&cwd, &tsconfig_file);
    if !abs_root.is_file() {
        return None;
    }
    let abs_root_str = abs_root.to_string_lossy().into_owned();

    let mut chain = Vec::new();
    let mut visited = FxHashSet::default();
    collect_tsconfig_chain(&abs_root, &mut visited, &mut chain);
    if chain.is_empty() {
        return Some(abs_root_str);
    }

    let sig: String = chain
        .iter()
        .map(|c| format!("{}:{}:{}", c.file.display(), c.mtime_ns, c.size))
        .collect::<Vec<_>>()
        .join("|");

    if let Some((cached_sig, cached_out)) = BUNDLER_TSCONFIG_CACHE.read().unwrap().get(&abs_root_str)
        && *cached_sig == sig
        && (*cached_out == abs_root_str || Path::new(cached_out).is_file())
    {
        return Some(cached_out.clone());
    }

    let leaf_dir = chain.last().unwrap().dir.clone();
    let mut merged_opts = Map::new();
    let mut effective_base_dir = leaf_dir.clone();
    let mut paths_owner_base_dir: Option<PathBuf> = None;
    let mut effective_raw_paths: Option<Map<String, Value>> = None;

    for item in &chain {
        for (k, v) in &item.compiler_options {
            if matches!(
                k.as_str(),
                "baseUrl" | "paths" | "outDir" | "rootDir" | "rootDirs" | "typeRoots"
            ) {
                continue;
            }
            merged_opts.insert(k.clone(), v.clone());
        }
        if let Some(bu) = item.compiler_options.get("baseUrl").and_then(Value::as_str)
            && !bu.is_empty()
        {
            effective_base_dir = resolve_abs(&item.dir, bu);
        }
        if let Some(p_obj) = item.compiler_options.get("paths").and_then(Value::as_object) {
            effective_raw_paths = Some(p_obj.clone());
            paths_owner_base_dir = Some(
                if let Some(bu) = item.compiler_options.get("baseUrl").and_then(Value::as_str)
                    && !bu.is_empty()
                {
                    resolve_abs(&item.dir, bu)
                } else {
                    effective_base_dir.clone()
                },
            );
        }
    }

    let Some(raw_paths) = effective_raw_paths else {
        BUNDLER_TSCONFIG_CACHE
            .write()
            .unwrap()
            .insert(abs_root_str.clone(), (sig, abs_root_str.clone()));
        return Some(abs_root_str);
    };

    let paths_base = paths_owner_base_dir.unwrap_or_else(|| effective_base_dir.clone());
    let leaf_dir_str = leaf_dir.to_string_lossy();
    let mut sanitized_paths = Map::new();
    let mut stripped_any = false;

    for (pattern, raw_targets_val) in &raw_paths {
        let Some(raw_targets) = raw_targets_val.as_array() else {
            continue;
        };
        let mut kept_targets = Vec::new();
        for raw_t in raw_targets {
            let Some(t_str) = raw_t.as_str() else {
                continue;
            };
            let expanded = t_str.replace("${configDir}", &leaf_dir_str);
            let raw_abs_target = resolve_abs(&paths_base, &expanded);
            let local_apf = resolve_local_apf_runtime_entry(&raw_abs_target);
            if let Some(ref apf) = local_apf
                && apf != &raw_abs_target
            {
                stripped_any = true;
            }
            let abs_target = local_apf.clone().unwrap_or(raw_abs_target);
            if local_apf.is_none() && is_dts_only_runtime_target(&abs_target) {
                stripped_any = true;
                continue;
            }
            let mut rel = relative_posix(&effective_base_dir, &abs_target);
            if !rel.starts_with('.') && !Path::new(&rel).is_absolute() {
                rel = format!("./{rel}");
            }
            kept_targets.push(Value::String(rel));
        }
        if !kept_targets.is_empty() {
            sanitized_paths.insert(pattern.clone(), Value::Array(kept_targets));
        } else if !raw_targets.is_empty() {
            stripped_any = true;
        }
    }

    if !stripped_any {
        BUNDLER_TSCONFIG_CACHE
            .write()
            .unwrap()
            .insert(abs_root_str.clone(), (sig, abs_root_str.clone()));
        return Some(abs_root_str);
    }

    let mod_res_lower = merged_opts
        .get("moduleResolution")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if mod_res_lower.is_empty()
        || matches!(mod_res_lower.as_str(), "node" | "node10" | "classic")
    {
        merged_opts.insert(
            "moduleResolution".to_owned(),
            Value::String("bundler".to_owned()),
        );
    }
    merged_opts.insert(
        "baseUrl".to_owned(),
        Value::String(to_posix(&effective_base_dir)),
    );
    merged_opts.insert("paths".to_owned(), Value::Object(sanitized_paths));

    let mut root_obj = Map::new();
    root_obj.insert("compilerOptions".to_owned(), Value::Object(merged_opts));
    let sanitized_json =
        serde_json::to_string_pretty(&Value::Object(root_obj)).unwrap_or_default();

    let hash = &super::fnv1a_128_hex(&[&abs_root_str, "\0", &sanitized_json])[..16];
    let out_dir = std::env::temp_dir().join("ngrs-bundler-tsconfig");
    let out_path = out_dir.join(format!("tsconfig-{hash}.json"));
    if std::fs::create_dir_all(&out_dir).is_ok() {
        if !out_path.is_file() && std::fs::write(&out_path, &sanitized_json).is_err() {
            return Some(abs_root_str);
        }
        let out_str = out_path.to_string_lossy().into_owned();
        BUNDLER_TSCONFIG_CACHE
            .write()
            .unwrap()
            .insert(abs_root_str, (sig, out_str.clone()));
        Some(out_str)
    } else {
        Some(abs_root_str)
    }
}

fn is_ignored_baseurl_dir(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | "dist" | "coverage" | "out-tsc" | "tmp" | "e2e"
    )
}

fn load_tsconfig_path_mappings_inner(
    tsconfig_file: &Path,
    visited: &mut FxHashSet<PathBuf>,
) -> Vec<NapiTsconfigPathMapping> {
    let abs_file = normalize_path_lexically(tsconfig_file);
    if !visited.insert(abs_file.clone()) || !abs_file.is_file() {
        return Vec::new();
    }
    let Ok(raw_text) = std::fs::read_to_string(&abs_file) else {
        return Vec::new();
    };
    let clean = raw_text.trim_start_matches('\u{feff}');
    let Ok(parsed) = serde_json::from_str::<Value>(&strip_jsonc_str(clean)) else {
        return Vec::new();
    };

    let config_dir = abs_file.parent().unwrap_or_else(|| Path::new("."));
    let mut inherited = Vec::new();
    if let Some(ext_val) = parsed.get("extends") {
        let specs: Vec<&str> = match ext_val {
            Value::String(s) => vec![s.as_str()],
            Value::Array(arr) => arr.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        for spec in specs {
            if let Some(ext_cand) = resolve_extended_tsconfig_path(&abs_file, spec) {
                inherited.extend(load_tsconfig_path_mappings_inner(&ext_cand, visited));
            }
        }
    }

    let Some(opts) = parsed.get("compilerOptions").and_then(Value::as_object) else {
        return inherited;
    };
    let raw_paths = opts.get("paths").and_then(Value::as_object);
    let base_url_opt = opts
        .get("baseUrl")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    if raw_paths.is_none() && base_url_opt.is_none() {
        return inherited;
    }

    let base_dir = base_url_opt.map_or_else(|| config_dir.to_path_buf(), |bu| resolve_abs(config_dir, bu));
    let config_dir_str = config_dir.to_string_lossy();
    let mut own_paths = Vec::new();
    if let Some(p_map) = raw_paths {
        for (pattern, targets_val) in p_map {
            let Some(targets_arr) = targets_val.as_array() else {
                continue;
            };
            let resolved_targets: Vec<String> = targets_arr
                .iter()
                .filter_map(Value::as_str)
                .map(|t| {
                    let abs = resolve_abs(&base_dir, &t.replace("${configDir}", &config_dir_str));
                    resolve_local_apf_runtime_entry(&abs).unwrap_or(abs)
                })
                .filter(|abs_t| !is_dts_only_runtime_target(abs_t))
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            if resolved_targets.is_empty() {
                continue;
            }
            if let Some(star_idx) = pattern.find('*') {
                own_paths.push(NapiTsconfigPathMapping {
                    pattern: pattern.clone(),
                    has_wildcard: true,
                    is_base_url_fallback: false,
                    prefix: pattern[..star_idx].to_owned(),
                    suffix: pattern[star_idx + 1..].to_owned(),
                    targets: resolved_targets,
                });
            } else {
                own_paths.push(NapiTsconfigPathMapping {
                    pattern: pattern.clone(),
                    has_wildcard: false,
                    is_base_url_fallback: false,
                    prefix: pattern.clone(),
                    suffix: String::new(),
                    targets: resolved_targets,
                });
            }
        }
    }

    let mut own_baseurl_dirs = Vec::new();
    if base_url_opt.is_some()
        && let Ok(entries) = std::fs::read_dir(&base_dir)
    {
        let mut dir_names: Vec<String> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|ft| ft.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.') && !is_ignored_baseurl_dir(name))
            .collect();
        dir_names.sort_unstable();
        for dir_name in dir_names {
            own_baseurl_dirs.push(NapiTsconfigPathMapping {
                pattern: format!("{dir_name}/*"),
                has_wildcard: true,
                is_base_url_fallback: true,
                prefix: format!("{dir_name}/"),
                suffix: String::new(),
                targets: vec![base_dir.join(&dir_name).join("*").to_string_lossy().into_owned()],
            });
        }
    }

    let mut out = if raw_paths.is_some() {
        own_paths
    } else {
        inherited
            .iter()
            .filter(|e| !e.is_base_url_fallback)
            .cloned()
            .collect()
    };
    out.extend(own_baseurl_dirs);
    out.extend(inherited.into_iter().filter(|e| e.is_base_url_fallback));
    out
}

/// Loads flattened `compilerOptions.paths` + `baseUrl` fallback mappings across `extends` chains.
#[napi(js_name = "loadTsconfigPathMappings")]
#[allow(clippy::needless_pass_by_value)]
pub fn load_tsconfig_path_mappings(tsconfig_file: String) -> Vec<NapiTsconfigPathMapping> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let abs = resolve_abs(&cwd, &tsconfig_file);
    let mut visited = FxHashSet::default();
    load_tsconfig_path_mappings_inner(&abs, &mut visited)
}

fn resolve_candidate_module_target(abs_candidate: &str) -> Option<String> {
    if has_dts_suffix(abs_candidate) {
        return None;
    }
    for ext in ["", ".ts", ".tsx", ".mts", ".mjs", ".js"] {
        let with_ext = format!("{abs_candidate}{ext}");
        if !has_dts_suffix(&with_ext) && Path::new(&with_ext).is_file() {
            return Some(with_ext.replace('\\', "/"));
        }
    }

    let dir = Path::new(abs_candidate);
    if dir.is_dir() {
        if let Some(apf) = resolve_local_apf_runtime_entry(dir) {
            return Some(to_posix(&apf));
        }
        let pkg_json = dir.join("package.json");
        if pkg_json.is_file()
            && let Ok(raw) = std::fs::read_to_string(&pkg_json)
            && let Ok(pkg) = serde_json::from_str::<Value>(&raw)
        {
            let dot_exp = pkg.get("exports").and_then(|e| e.get("."));
            let entry_rel = dot_exp
                .and_then(|d| {
                    ["es2022", "esm2022", "import", "default"]
                        .into_iter()
                        .find_map(|k| d.get(k).and_then(Value::as_str))
                })
                .or_else(|| {
                    ["fesm2022", "es2022", "module", "main"]
                        .into_iter()
                        .find_map(|k| pkg.get(k).and_then(Value::as_str))
                });
            if let Some(rel) = entry_rel {
                let resolved = resolve_abs(dir, rel);
                if resolved.exists() {
                    return Some(to_posix(&resolved));
                }
            }
        }
        for idx in ["index.ts", "index.mts", "index.mjs", "index.js", "src/index.ts"] {
            let cand = dir.join(idx);
            if cand.is_file() {
                return Some(to_posix(&cand));
            }
        }
    }
    None
}

/// Resolves an import `source` specifier against pre-loaded `NapiTsconfigPathMapping[]`.
#[napi(js_name = "resolveViaTsconfigPaths")]
#[allow(clippy::needless_pass_by_value)]
pub fn resolve_via_tsconfig_paths(
    source: String,
    mappings: Vec<NapiTsconfigPathMapping>,
) -> Option<String> {
    for entry in &mappings {
        if !entry.has_wildcard && source == entry.pattern {
            for target_abs in &entry.targets {
                if let Some(hit) = resolve_candidate_module_target(target_abs) {
                    return Some(hit);
                }
            }
        }
    }

    let mut wildcard_matches: Vec<&NapiTsconfigPathMapping> = mappings
        .iter()
        .filter(|entry| {
            entry.has_wildcard
                && source.starts_with(&entry.prefix)
                && source.ends_with(&entry.suffix)
                && source.len() >= entry.prefix.len() + entry.suffix.len()
        })
        .collect();
    wildcard_matches.sort_by(|a, b| {
        a.is_base_url_fallback
            .cmp(&b.is_base_url_fallback)
            .then_with(|| b.prefix.len().cmp(&a.prefix.len()))
    });

    for entry in wildcard_matches {
        let matched = &source[entry.prefix.len()..source.len() - entry.suffix.len()];
        for target_pat in &entry.targets {
            let substituted = target_pat.replace('*', matched);
            if let Some(hit) = resolve_candidate_module_target(&substituted) {
                return Some(hit);
            }
        }
    }
    None
}

fn is_remote_dep_spec(spec: &str) -> bool {
    let lower = spec.to_ascii_lowercase();
    [
        "npm:",
        "git:",
        "git+http:",
        "git+https:",
        "git+ssh:",
        "http:",
        "https:",
        "github:",
        "gitlab:",
        "bitbucket:",
        "workspace:",
        "jsr:",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
}

fn has_js_ext(s: &str) -> bool {
    std::path::Path::new(s)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("js") || e.eq_ignore_ascii_case("mjs") || e.eq_ignore_ascii_case("cjs"))
}

fn has_ts_ext(s: &str) -> bool {
    std::path::Path::new(s).extension().is_some_and(|e| {
        e.eq_ignore_ascii_case("ts")
            || e.eq_ignore_ascii_case("tsx")
            || e.eq_ignore_ascii_case("mts")
            || e.eq_ignore_ascii_case("cts")
    })
}

fn is_js_linked_package_dir(abs_dir: &Path) -> bool {
    let pkg_path = abs_dir.join("package.json");
    if pkg_path.is_file()
        && let Ok(raw) = std::fs::read_to_string(&pkg_path)
        && let Ok(pkg) = serde_json::from_str::<Value>(&raw)
    {
        let mut cands: Vec<&str> = Vec::new();
        for f in ["fesm2022", "es2022", "es2020", "module", "browser", "main"] {
            if let Some(s) = pkg.get(f).and_then(Value::as_str) {
                cands.push(s);
            }
        }
        if let Some(exp) = pkg.get("exports") {
            match exp {
                Value::String(s) => cands.push(s.as_str()),
                Value::Object(map) => {
                    let root_exp = map.get(".").unwrap_or(exp);
                    match root_exp {
                        Value::String(s) => cands.push(s.as_str()),
                        Value::Object(rm) => {
                            for k in [
                                "es2022", "es2020", "import", "module", "browser", "default",
                                "require",
                            ] {
                                if let Some(s) = rm.get(k).and_then(Value::as_str) {
                                    cands.push(s);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if !cands.is_empty() {
            return cands.iter().any(|c| has_js_ext(c)) && !cands.iter().all(|c| has_ts_ext(c));
        }
    }
    abs_dir.join("index.js").exists()
        || abs_dir.join("index.mjs").exists()
        || abs_dir.join("index.cjs").exists()
        || abs_dir.join("build").exists()
}

fn collect_exported_js_subpaths(pkg_name: &str, abs_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let pkg_path = abs_dir.join("package.json");
    if let Ok(raw) = std::fs::read_to_string(pkg_path)
        && let Ok(pkg) = serde_json::from_str::<Value>(&raw)
        && let Some(exports_map) = pkg.get("exports").and_then(Value::as_object)
    {
        for key in exports_map.keys() {
            if key == "." || key == "./package.json" || key.contains('*') {
                continue;
            }
            if let Some(sub) = key.strip_prefix("./") {
                out.push(format!("{pkg_name}/{sub}"));
            }
        }
    }
    out
}

/// Discovers local folder-linked packages (`file:`, `link:`, `portal:`, relative paths, or
/// symlinks in `node_modules/`) across `search_dirs`.
#[napi(js_name = "discoverLocalLinkedPackages")]
#[allow(clippy::needless_pass_by_value)]
pub fn discover_local_linked_packages(search_dirs: Vec<String>) -> NapiLinkedPackagesResult {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut allow_dirs = IndexSet::new();
    let mut js_package_names = IndexSet::new();
    let mut js_real_dirs = IndexSet::new();
    let mut missing_node_modules_aliases = Vec::new();
    let mut seen_base_dirs = FxHashSet::default();

    let mut register_linked_dir =
        |pkg_name: &str, raw_dir: &Path, check_missing_nm_from: Option<&Path>| {
            if !raw_dir.is_dir() {
                return;
            }
            allow_dirs.insert(raw_dir.to_string_lossy().into_owned());
            let real_dir = std::fs::canonicalize(raw_dir)
                .map(strip_windows_verbatim_path)
                .unwrap_or_else(|_| raw_dir.to_path_buf());
            allow_dirs.insert(real_dir.to_string_lossy().into_owned());
            let posix_real = to_posix(&real_dir).trim_end_matches('/').to_owned();

            if let Some(nm_base) = check_missing_nm_from {
                let mut nm_cand = nm_base.join("node_modules");
                for seg in pkg_name.split('/') {
                    nm_cand.push(seg);
                }
                if !nm_cand.exists() {
                    missing_node_modules_aliases.push(NapiMissingNodeModulesAlias {
                        pkg_name: pkg_name.to_owned(),
                        target_dir: real_dir.to_string_lossy().into_owned(),
                    });
                }
            }

            if !pkg_name.starts_with("@ngrs/")
                && !posix_real.contains("/node_modules/")
                && is_js_linked_package_dir(&real_dir)
            {
                js_package_names.insert(pkg_name.to_owned());
                js_real_dirs.insert(posix_real);
                for sub in collect_exported_js_subpaths(pkg_name, &real_dir) {
                    js_package_names.insert(sub);
                }
            }
        };

    for raw_base in search_dirs {
        if raw_base.trim().is_empty() {
            continue;
        }
        let base_dir = resolve_abs(&cwd, &raw_base);
        if !seen_base_dirs.insert(base_dir.clone()) {
            continue;
        }

        let pkg_json = base_dir.join("package.json");
        if pkg_json.is_file()
            && let Ok(raw) = std::fs::read_to_string(&pkg_json)
            && let Ok(pkg) = serde_json::from_str::<Value>(&raw)
        {
            for section in ["dependencies", "devDependencies", "optionalDependencies"] {
                let Some(deps) = pkg.get(section).and_then(Value::as_object) else {
                    continue;
                };
                for (pkg_name, spec_val) in deps {
                    let Some(spec) = spec_val.as_str() else {
                        continue;
                    };
                    let trimmed = spec.trim();
                    if trimmed.is_empty() || is_remote_dep_spec(trimmed) {
                        continue;
                    }
                    let lower = trimmed.to_ascii_lowercase();
                    let rel_path = if let Some(r) = lower.strip_prefix("file:") {
                        &trimmed[trimmed.len() - r.len()..]
                    } else if let Some(r) = lower.strip_prefix("link:") {
                        &trimmed[trimmed.len() - r.len()..]
                    } else if let Some(r) = lower.strip_prefix("portal:") {
                        &trimmed[trimmed.len() - r.len()..]
                    } else if trimmed.starts_with("./")
                        || trimmed.starts_with("../")
                        || trimmed.starts_with('/')
                        || trimmed.contains('/')
                    {
                        trimmed
                    } else {
                        continue;
                    };
                    let is_tarball = Path::new(rel_path)
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("tgz") || e.eq_ignore_ascii_case("gz"));
                    if rel_path.is_empty() || is_tarball {
                        continue;
                    }
                    let target = resolve_abs(&base_dir, rel_path);
                    register_linked_dir(pkg_name, &target, Some(&base_dir));
                }
            }
        }

        let nm_dir = base_dir.join("node_modules");
        if let Ok(entries) = std::fs::read_dir(&nm_dir) {
            for ent in entries.flatten() {
                let Ok(name) = ent.file_name().into_string() else {
                    continue;
                };
                if name.starts_with('.') {
                    continue;
                }
                let ent_path = ent.path();
                let Ok(ft) = ent.file_type() else {
                    continue;
                };
                if ft.is_symlink() {
                    register_linked_dir(&name, &ent_path, None);
                } else if name.starts_with('@')
                    && ft.is_dir()
                    && let Ok(scoped_entries) = std::fs::read_dir(&ent_path)
                {
                    for scoped in scoped_entries.flatten() {
                        if scoped.file_type().is_ok_and(|sft| sft.is_symlink())
                            && let Ok(sname) = scoped.file_name().into_string()
                        {
                            register_linked_dir(
                                &format!("{name}/{sname}"),
                                &scoped.path(),
                                None,
                            );
                        }
                    }
                }
            }
        }
    }

    NapiLinkedPackagesResult {
        allow_dirs: allow_dirs.into_iter().collect(),
        js_package_names: js_package_names.into_iter().collect(),
        js_real_dirs: js_real_dirs.into_iter().collect(),
        missing_node_modules_aliases,
    }
}
