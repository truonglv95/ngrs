//! Multi-core Rayon 3rd-Party License Extractor & Bundle Analyzer Treemap Engine.

use super::*;
use flate2::Compression;
use flate2::write::GzEncoder;
use std::io::Write;

const LICENSE_FILES: [&str; 3] = ["LICENSE", "LICENSE.txt", "LICENSE.md"];
const CUSTOM_LICENSE_PREFIX: &str = "see license in ";

fn strip_query_and_hash(id: &str) -> &str {
    let end = id.find(['?', '#']).unwrap_or(id.len());
    &id[..end]
}

fn find_node_modules_package_dir(clean_path: &str, workspace_root: &Path) -> Option<(String, PathBuf)> {
    let abs = if Path::new(clean_path).is_absolute() {
        PathBuf::from(clean_path)
    } else {
        workspace_root.join(clean_path)
    };

    let mut cur = abs.as_path();
    let mut name_or_scope: Option<&str> = None;
    let mut name_or_file: Option<&str> = None;
    let mut nm_dir: Option<&Path> = None;

    while let Some(parent) = cur.parent() {
        if parent == cur {
            break;
        }
        let seg = cur.file_name().and_then(|s| s.to_str())?;
        if seg == "node_modules" {
            nm_dir = Some(cur);
            break;
        }
        name_or_file = name_or_scope;
        name_or_scope = Some(seg);
        cur = parent;
    }

    let base_nm = nm_dir?;
    let first = name_or_scope?;
    let pkg_name = if first.starts_with('@') {
        let second = name_or_file?;
        format!("{first}/{second}")
    } else {
        first.to_owned()
    };
    let pkg_dir = base_nm.join(&pkg_name);
    Some((pkg_name, pkg_dir))
}

fn read_package_license_entry(pkg_dir: &Path) -> Option<(String, String)> {
    let pkg_json_path = pkg_dir.join("package.json");
    let raw_json = std::fs::read_to_string(pkg_json_path).ok()?;
    let pkg_val: serde_json::Value = serde_json::from_str(&raw_json).ok()?;

    let pkg_name = pkg_val
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    let pkg_ver = pkg_val
        .get("version")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let pkg_id = format!("{pkg_name}@{pkg_ver}");

    let license_val = pkg_val.get("license").cloned().unwrap_or(serde_json::Value::Null);
    let mut license_text = String::new();

    if let Some(lic_str) = license_val.as_str()
        && lic_str
            .to_ascii_lowercase()
            .starts_with(CUSTOM_LICENSE_PREFIX)
    {
        let custom_rel = lic_str[CUSTOM_LICENSE_PREFIX.len()..].trim();
        let custom_path = Path::new(custom_rel);
        if !custom_rel.starts_with("..") && !custom_path.is_absolute() {
            license_text = std::fs::read_to_string(pkg_dir.join(custom_path)).unwrap_or_default();
        }
    } else {
        for cand in LICENSE_FILES {
            if let Ok(txt) = std::fs::read_to_string(pkg_dir.join(cand)) {
                license_text = txt;
                break;
            }
        }
    }

    let lic_display = if license_val.is_null() {
        "undefined".to_owned()
    } else {
        serde_json::to_string_pretty(&license_val).unwrap_or_else(|_| "null".to_owned())
    };
    let sep = "-".repeat(80);
    let entry = format!("Package: {pkg_name}\nLicense: {lic_display}\n\n{license_text}\n{sep}\n");
    Some((pkg_id, entry))
}

/// Extracts `3rdpartylicenses.txt` across all bundled `node_modules` module paths in parallel via Rayon.
#[napi(js_name = "extractThirdPartyLicenses")]
#[allow(clippy::needless_pass_by_value)]
pub fn extract_third_party_licenses(input_paths: Vec<String>, workspace_root: String) -> String {
    use rayon::prelude::*;

    let ws_root = PathBuf::from(&workspace_root);
    let mut seen_paths = FxHashSet::default();
    let mut unique_pkg_dirs = Vec::new();
    let mut seen_pkg_dirs = FxHashSet::default();

    for raw in &input_paths {
        if raw.is_empty() || raw.starts_with('\0') {
            continue;
        }
        let clean = strip_windows_verbatim_str(strip_query_and_hash(raw));
        if !clean.contains("node_modules") || !seen_paths.insert(clean.to_owned()) {
            continue;
        }
        if let Some((_, pkg_dir)) = find_node_modules_package_dir(clean, &ws_root)
            && seen_pkg_dirs.insert(pkg_dir.clone())
        {
            unique_pkg_dirs.push(pkg_dir);
        }
    }

    let sep = "-".repeat(80);
    let mut content = format!("\n{sep}\n");
    if unique_pkg_dirs.is_empty() {
        return content;
    }

    let resolved: Vec<Option<(String, String)>> = unique_pkg_dirs
        .par_iter()
        .map(|d| read_package_license_entry(d))
        .collect();

    let mut seen_pkg_ids = FxHashSet::default();
    for (pkg_id, entry_block) in resolved.into_iter().flatten() {
        if seen_pkg_ids.insert(pkg_id) {
            content.push_str(&entry_block);
        }
    }
    content
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiBundleModuleWeight {
    pub mod_id: String,
    pub weight: f64,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiBundleChunkInput {
    pub path: String,
    pub name: Option<String>,
    pub initial: Option<bool>,
    pub size: u32,
    pub contents: Option<String>,
    pub brotli_size: Option<u32>,
    pub modules: Option<Vec<NapiBundleModuleWeight>>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiBundleAnalysisInput {
    pub project_name: Option<String>,
    pub workspace_root: Option<String>,
    pub chunks: Vec<NapiBundleChunkInput>,
}

fn classify_module_id(raw_id: &str, ws_posix_prefix: &str) -> (String, String, bool) {
    let trimmed_nul = raw_id.trim_start_matches('\0');
    let clean = strip_query_and_hash(trimmed_nul).replace('\\', "/");
    if clean.is_empty() {
        return ("(runtime)".to_owned(), "(runtime)".to_owned(), false);
    }
    if let Some(nm_idx) = clean.rfind("/node_modules/") {
        let after = &clean[nm_idx + "/node_modules/".len()..];
        let mut parts = after.split('/');
        let first = parts.next().unwrap_or("vendor");
        let pkg_name = if first.starts_with('@') {
            if let Some(second) = parts.next() {
                format!("{first}/{second}")
            } else {
                first.to_owned()
            }
        } else {
            first.to_owned()
        };
        return (format!("node_modules/{after}"), pkg_name, true);
    }
    let rel = clean
        .strip_prefix(ws_posix_prefix)
        .unwrap_or(&clean)
        .to_owned();
    (rel, "(app)".to_owned(), false)
}

fn gzip_len_bytes(data: &[u8]) -> usize {
    if data.is_empty() {
        return 0;
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    if encoder.write_all(data).is_err() {
        return data.len();
    }
    encoder.finish().map_or(data.len(), |v| v.len())
}

/// Computes parallel gzip sizes (`flate2` across Rayon) and builds the JSON bundle analysis model.
#[napi(js_name = "buildBundleAnalysisModelJson")]
#[allow(clippy::needless_pass_by_value)]
pub fn build_bundle_analysis_model_json(input: NapiBundleAnalysisInput) -> String {
    use rayon::prelude::*;

    let ws_root = input
        .workspace_root
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .to_string_lossy()
                .into_owned()
        });
    let ws_abs = std::fs::canonicalize(&ws_root)
        .map(strip_windows_verbatim_path)
        .unwrap_or_else(|_| PathBuf::from(&ws_root));
    let ws_posix_prefix = format!(
        "{}/",
        ws_abs
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
    );

    let sized_chunks: Vec<(usize, usize, usize)> = input
        .chunks
        .par_iter()
        .map(|c| {
            if let Some(ref text) = c.contents {
                let raw = text.len();
                if raw == 0 {
                    (0, 0, 0)
                } else {
                    let gz = gzip_len_bytes(text.as_bytes());
                    let br = c
                        .brotli_size
                        .map_or_else(|| ((gz as f64) * 0.88).round() as usize, |b| b as usize);
                    (raw, gz, br)
                }
            } else {
                let raw = c.size as usize;
                let gz = ((raw as f64) * 0.35).round() as usize;
                let br = c
                    .brotli_size
                    .map_or_else(|| ((raw as f64) * 0.30).round() as usize, |b| b as usize);
                (raw, gz, br)
            }
        })
        .collect();

    let mut bundles = Vec::with_capacity(input.chunks.len());
    let mut package_totals: IndexMap<String, (bool, usize, usize, usize, usize)> = IndexMap::new();
    let mut total_raw = 0usize;
    let mut total_gzip = 0usize;
    let mut total_brotli = 0usize;
    let mut initial_raw = 0usize;
    let mut initial_gzip = 0usize;
    let mut initial_brotli = 0usize;

    for (chunk, (raw, gzip, brotli)) in input.chunks.iter().zip(sized_chunks) {
        let file_name = chunk.path.replace('\\', "/");
        let is_style = std::path::Path::new(&file_name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("css"));
        let initial = chunk.initial.unwrap_or(false);
        total_raw += raw;
        total_gzip += gzip;
        total_brotli += brotli;
        if initial {
            initial_raw += raw;
            initial_gzip += gzip;
            initial_brotli += brotli;
        }

        let mut modules_json = Vec::new();
        let raw_mods = chunk.modules.as_deref().unwrap_or(&[]);
        if !raw_mods.is_empty() && raw > 0 {
            let weight_sum: f64 = raw_mods.iter().map(|m| m.weight.max(1.0)).sum::<f64>().max(1.0);
            let mut mod_entries = Vec::with_capacity(raw_mods.len());
            for m in raw_mods {
                let ratio = m.weight.max(1.0) / weight_sum;
                let (label, pkg_name, is_vendor) =
                    classify_module_id(&m.mod_id, &ws_posix_prefix);
                let mod_raw = ((raw as f64) * ratio).round().max(1.0) as usize;
                let mod_gzip = ((gzip as f64) * ratio).round().max(1.0) as usize;
                let mod_brotli = ((brotli as f64) * ratio).round().max(1.0) as usize;
                mod_entries.push((
                    mod_raw,
                    serde_json::json!({
                        "id": label,
                        "pkg": pkg_name,
                        "vendor": is_vendor,
                        "raw": mod_raw,
                        "gzip": mod_gzip,
                        "brotli": mod_brotli,
                    }),
                ));
                let entry = package_totals
                    .entry(pkg_name)
                    .or_insert((is_vendor, 0, 0, 0, 0));
                entry.1 += mod_raw;
                entry.2 += mod_gzip;
                entry.3 += mod_brotli;
                entry.4 += 1;
            }
            mod_entries.sort_by_key(|a| std::cmp::Reverse(a.0));
            modules_json.extend(mod_entries.into_iter().map(|(_, v)| v));
        } else {
            let pkg_key = if is_style { "(styles)" } else { "(bundle)" };
            modules_json.push(serde_json::json!({
                "id": file_name,
                "pkg": pkg_key,
                "vendor": false,
                "raw": raw,
                "gzip": gzip,
                "brotli": brotli,
            }));
            let entry = package_totals
                .entry(pkg_key.to_owned())
                .or_insert((false, 0, 0, 0, 0));
            entry.1 += raw;
            entry.2 += gzip;
            entry.3 += brotli;
            entry.4 += 1;
        }

        let default_name = Path::new(&file_name)
            .file_name()
            .map_or_else(|| file_name.clone(), |s| s.to_string_lossy().into_owned());
        let kind = if is_style {
            "style"
        } else if initial {
            "initial"
        } else {
            "lazy"
        };
        bundles.push((
            raw,
            serde_json::json!({
                "file": file_name,
                "name": chunk.name.clone().unwrap_or(default_name),
                "kind": kind,
                "initial": initial,
                "raw": raw,
                "gzip": gzip,
                "brotli": brotli,
                "modules": modules_json,
            }),
        ));
    }

    bundles.sort_by_key(|a| std::cmp::Reverse(a.0));
    let bundles_val: Vec<serde_json::Value> = bundles.into_iter().map(|(_, v)| v).collect();

    let mut packages_vec: Vec<(usize, serde_json::Value)> = package_totals
        .into_iter()
        .map(|(name, (vendor, r, g, b, count))| {
            (
                r,
                serde_json::json!({
                    "name": name,
                    "vendor": vendor,
                    "raw": r,
                    "gzip": g,
                    "brotli": b,
                    "moduleCount": count,
                }),
            )
        })
        .collect();
    packages_vec.sort_by_key(|a| std::cmp::Reverse(a.0));
    let packages_val: Vec<serde_json::Value> = packages_vec.into_iter().map(|(_, v)| v).collect();

    let model = serde_json::json!({
        "projectName": input.project_name.unwrap_or_else(|| "angular-app".to_owned()),
        "totals": {
            "raw": total_raw,
            "gzip": total_gzip,
            "brotli": total_brotli,
            "initialRaw": initial_raw,
            "initialGzip": initial_gzip,
            "initialBrotli": initial_brotli,
            "bundleCount": bundles_val.len(),
        },
        "bundles": bundles_val,
        "packages": packages_val,
    });
    serde_json::to_string(&model).unwrap_or_else(|_| "{}".to_owned())
}
