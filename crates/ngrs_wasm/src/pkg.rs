use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use tar::Archive;

const MAX_UNPACKED_TOTAL_BYTES: usize = 24 * 1024 * 1024; // 24 MiB safety cap per tarball
const MAX_SINGLE_FILE_BYTES: usize = 2 * 1024 * 1024; // 2 MiB per text file

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnpackedPackage {
    pub name: String,
    pub version: String,
    pub main_entry: Option<String>,
    pub is_partial_ivy: bool,
    pub files_count: usize,
    pub files: BTreeMap<String, String>,
}

fn has_ext_ci(path: &str, expected: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

fn is_kept_package_file(rel: &str) -> bool {
    rel == "package.json"
        || has_ext_ci(rel, "mjs")
        || has_ext_ci(rel, "js")
        || has_ext_ci(rel, "cjs")
        || rel.ends_with(".d.ts")
        || has_ext_ci(rel, "css")
        || has_ext_ci(rel, "json")
}

fn resolve_package_entry(pkg_json: &serde_json::Value) -> Option<String> {
    for key in ["fesm2022", "module", "esm2022", "main"] {
        if let Some(s) = pkg_json.get(key).and_then(|v| v.as_str()) {
            return Some(s.trim_start_matches("./").to_string());
        }
    }
    if let Some(exports) = pkg_json.get("exports").and_then(|v| v.get(".")) {
        if let Some(s) = exports.as_str() {
            return Some(s.trim_start_matches("./").to_string());
        }
        for key in ["import", "default", "browser", "module"] {
            if let Some(s) = exports.get(key).and_then(|v| v.as_str()) {
                return Some(s.trim_start_matches("./").to_string());
            }
        }
    }
    None
}

/// Pure-Rust npm `.tgz` tarball unpacker (`flate2` + `tar`) for browser WASM VFS.
pub fn unpack_npm_tgz(pkg_name: &str, tgz_bytes: &[u8]) -> Result<UnpackedPackage, String> {
    let gz = GzDecoder::new(tgz_bytes);
    let mut archive = Archive::new(gz);
    let entries = archive
        .entries()
        .map_err(|e| format!("Failed to read tar archive for {pkg_name}: {e}"))?;

    let mut files = BTreeMap::new();
    let mut total_bytes = 0usize;
    let mut is_partial_ivy = false;
    let mut pkg_version = String::from("latest");
    let mut main_entry: Option<String> = None;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("Corrupt tar entry in {pkg_name}: {e}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let size = entry.header().size().unwrap_or(0) as usize;
        if size > MAX_SINGLE_FILE_BYTES {
            continue;
        }
        let raw_path = entry
            .path()
            .map_err(|e| format!("Invalid path in {pkg_name}: {e}"))?
            .to_string_lossy()
            .replace('\\', "/");

        let rel = raw_path
            .strip_prefix("package/")
            .unwrap_or(&raw_path)
            .trim_start_matches('/')
            .to_string();
        if rel.is_empty() || !is_kept_package_file(&rel) {
            continue;
        }
        let is_meta_or_dts = rel == "package.json" || rel.ends_with(".d.ts");
        if !is_meta_or_dts && total_bytes + size > MAX_UNPACKED_TOTAL_BYTES {
            continue;
        }

        let mut buf = Vec::with_capacity(size);
        if entry.read_to_end(&mut buf).is_err() {
            continue;
        }
        let Ok(text) = String::from_utf8(buf) else {
            continue;
        };
        total_bytes += text.len();

        if rel == "package.json" {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(v) = parsed.get("version").and_then(|v| v.as_str()) {
                    pkg_version = v.to_string();
                }
                main_entry = resolve_package_entry(&parsed);
            }
        } else if (has_ext_ci(&rel, "mjs") || has_ext_ci(&rel, "js")) && text.contains("ɵɵngDeclare") {
            is_partial_ivy = true;
        }

        let vfs_path = format!("/node_modules/{pkg_name}/{rel}");
        files.insert(vfs_path, text);
    }

    Ok(UnpackedPackage {
        name: pkg_name.to_string(),
        version: pkg_version,
        main_entry: main_entry.map(|e| format!("/node_modules/{pkg_name}/{e}")),
        is_partial_ivy,
        files_count: files.len(),
        files,
    })
}
