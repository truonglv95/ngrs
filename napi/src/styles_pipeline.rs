//! 100% Native Rust Global Stylesheet Bundler (`@use`, `@forward`, `@import` SCSS/CSS + CSS
//! compression) and Critical CSS HTML Inliner (`optimization.styles.inlineCritical`), eliminating
//! external JavaScript dependencies (`beasties`, `postcss`, `htmlparser2`, `css-select`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use ngrs_compiler::ml_parser::ast::Node as HtmlNode;
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
use rustc_hash::FxHashSet;

use crate::{NgrsDiagnostic, SassResult, compile_sass_string, compile_sass_with_deps};

const CSP_MEDIA_ATTR: &str = "ngCspMedia";

const LINK_LOAD_SCRIPT_CONTENT: &str = "(() => {\n  const CSP_MEDIA_ATTR = 'ngCspMedia';\n  const documentElement = document.documentElement;\n  const listener = (e) => {\n    const target = e.target;\n    if (!target || target.tagName !== 'LINK' || !target.hasAttribute(CSP_MEDIA_ATTR)) {\n      return;\n    }\n    target.media = target.getAttribute(CSP_MEDIA_ATTR);\n    target.removeAttribute(CSP_MEDIA_ATTR);\n    if (!document.head.querySelector(`link[${CSP_MEDIA_ATTR}]`)) {\n      documentElement.removeEventListener('load', listener);\n    }\n  };\n  documentElement.addEventListener('load', listener, true);\n})();";

// ============================================================================
// 1. Native Rust Global Stylesheet Bundler (`styles.scss` / `styles.css` -> `.css`)
// ============================================================================

#[derive(Debug, Clone)]
pub struct GlobalStyleBundleInput {
    pub files: Vec<String>,
    pub workspace_root: String,
    pub project_root: Option<String>,
    pub project_source_root: Option<String>,
    pub include_paths: Vec<String>,
    pub minify: bool,
    pub remove_special_comments: bool,
    /// Optional mapping of normalized `angular.json` asset web destinations (e.g. `"assets/style.css"`)
    /// to their absolute source paths on disk (e.g. `"/app/public/assets/style.css"`).
    pub asset_map: HashMap<String, String>,
}

fn to_posix_string(path: &Path) -> String {
    let lossy = path.to_string_lossy();
    crate::strip_windows_verbatim_str(&lossy).replace('\\', "/")
}

fn resolve_entry_file(raw_file: &str, workspace_root: &Path, project_root: &Path) -> PathBuf {
    let p = Path::new(raw_file);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    let trimmed = raw_file.strip_prefix('~').unwrap_or(raw_file);
    let ws_cand = workspace_root.join(trimmed);
    if ws_cand.is_file() {
        return ws_cand;
    }
    let proj_cand = project_root.join(trimmed);
    if proj_cand.is_file() {
        return proj_cand;
    }
    let mut cur: Option<&Path> = Some(project_root);
    while let Some(dir) = cur {
        let nm = dir.join("node_modules").join(trimmed);
        if nm.is_file() {
            return nm;
        }
        cur = dir.parent();
    }
    let ws_nm = workspace_root.join("node_modules").join(trimmed);
    if ws_nm.is_file() {
        return ws_nm;
    }
    ws_cand
}

struct ResolvedCssImport {
    file_path: PathBuf,
    virtual_web_dir: Option<String>,
}

fn normalize_virtual_posix(raw: &str) -> String {
    let mut stack: Vec<&str> = Vec::new();
    let replaced = raw.replace('\\', "/");
    for seg in replaced.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    stack.join("/")
}

fn lookup_in_asset_map(
    spec: &str,
    asset_map: &HashMap<String, PathBuf>,
) -> Option<ResolvedCssImport> {
    if asset_map.is_empty() {
        return None;
    }
    let norm = normalize_virtual_posix(spec);
    if norm.is_empty() {
        return None;
    }
    let check_key = |key: &str| -> Option<ResolvedCssImport> {
        let src = asset_map.get(key)?;
        if !src.is_file() {
            return None;
        }
        let vdir = match key.rfind('/') {
            Some(idx) => key[..idx].to_owned(),
            None => String::new(),
        };
        Some(ResolvedCssImport {
            file_path: src.clone(),
            virtual_web_dir: Some(vdir),
        })
    };
    if let Some(hit) = check_key(&norm) {
        return Some(hit);
    }
    if Path::new(&norm).extension().is_none() {
        let with_css = format!("{norm}.css");
        if let Some(hit) = check_key(&with_css) {
            return Some(hit);
        }
    }
    None
}

fn resolve_css_import_specifier(
    specifier: &str,
    origin_dirs: &[PathBuf],
    current_virtual_web_dir: Option<&str>,
    include_paths: &[PathBuf],
    project_source_root: &Path,
    project_root: &Path,
    workspace_root: &Path,
    asset_map: &HashMap<String, PathBuf>,
) -> Option<ResolvedCssImport> {
    let clean = specifier.trim();
    if clean.is_empty()
        || clean.starts_with("http://")
        || clean.starts_with("https://")
        || clean.starts_with("//")
        || clean.starts_with("data:")
    {
        return None;
    }

    let try_with_css_ext = |cand: PathBuf| -> Option<PathBuf> {
        if cand.is_file() {
            return Some(cand);
        }
        if cand.extension().is_none() {
            let with_css = cand.with_extension("css");
            if with_css.is_file() {
                return Some(with_css);
            }
        }
        None
    };

    if clean.starts_with("./") || clean.starts_with("../") {
        if let Some(vdir) = current_virtual_web_dir {
            let combined = if vdir.is_empty() {
                clean.to_owned()
            } else {
                format!("{vdir}/{clean}")
            };
            if let Some(hit) = lookup_in_asset_map(&combined, asset_map) {
                return Some(hit);
            }
        }
        for dir in origin_dirs {
            if let Some(hit) = try_with_css_ext(dir.join(clean)) {
                return Some(ResolvedCssImport {
                    file_path: hit,
                    virtual_web_dir: None,
                });
            }
        }
    }

    let bare = clean
        .strip_prefix('~')
        .unwrap_or(clean)
        .trim_start_matches('/');
    if bare.is_empty() {
        return None;
    }

    if !clean.starts_with('/') {
        for dir in origin_dirs {
            if let Some(hit) = try_with_css_ext(dir.join(bare)) {
                return Some(ResolvedCssImport {
                    file_path: hit,
                    virtual_web_dir: None,
                });
            }
        }
    }

    if let Some(hit) = lookup_in_asset_map(bare, asset_map) {
        return Some(hit);
    }

    for inc in include_paths {
        if let Some(hit) = try_with_css_ext(inc.join(bare)) {
            return Some(ResolvedCssImport {
                file_path: hit,
                virtual_web_dir: None,
            });
        }
    }
    for root in [project_source_root, project_root, workspace_root] {
        if !root.as_os_str().is_empty()
            && let Some(hit) = try_with_css_ext(root.join(bare))
        {
            return Some(ResolvedCssImport {
                file_path: hit,
                virtual_web_dir: None,
            });
        }
    }

    let mut search_starts: Vec<&Path> = Vec::new();
    if let Some(first_origin) = origin_dirs.first() {
        search_starts.push(first_origin.as_path());
    }
    search_starts.push(project_root);
    search_starts.push(workspace_root);

    for start in search_starts {
        let mut cur: Option<&Path> = Some(start);
        while let Some(dir) = cur {
            if let Some(hit) = try_with_css_ext(dir.join("node_modules").join(bare)) {
                return Some(ResolvedCssImport {
                    file_path: hit,
                    virtual_web_dir: None,
                });
            }
            cur = dir.parent();
        }
    }

    None
}

fn relative_posix_path(from_dir: &Path, to_file: &Path) -> Option<String> {
    let from_abs = std::fs::canonicalize(from_dir)
        .map(crate::strip_windows_verbatim_path)
        .unwrap_or_else(|_| from_dir.to_path_buf());
    let to_abs = if let Some(parent) = to_file.parent() {
        let canon_parent = std::fs::canonicalize(parent)
            .map(crate::strip_windows_verbatim_path)
            .unwrap_or_else(|_| parent.to_path_buf());
        match to_file.file_name() {
            Some(name) => canon_parent.join(name),
            None => to_file.to_path_buf(),
        }
    } else {
        to_file.to_path_buf()
    };

    let from_comps: Vec<_> = from_abs.components().collect();
    let to_comps: Vec<_> = to_abs.components().collect();
    let mut common = 0usize;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }
    if common == 0 {
        return None;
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

fn rewrite_css_urls_with<F>(css_text: &str, mut map_url: F) -> String
where
    F: FnMut(&str) -> Option<String>,
{
    if !css_text.to_ascii_lowercase().contains("url(") {
        return css_text.to_owned();
    }

    let bytes = css_text.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 32);
    let mut i = 0usize;

    while i < len {
        // Preserve CSS block comments verbatim
        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            out.push_str(&css_text[start..i]);
            continue;
        }
        // Preserve quoted strings outside `url(...)`
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let quote = bytes[i];
            let start = i;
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
            out.push_str(&css_text[start..i]);
            continue;
        }

        // Match case-insensitive `url(` at identifier boundary
        let prev_is_ident = i > 0
            && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'-' || bytes[i - 1] == b'_');
        if !prev_is_ident
            && i + 4 <= len
            && css_text[i..i + 4].eq_ignore_ascii_case("url(")
        {
            let call_start = i;
            let mut p = i + 4;
            while p < len && bytes[p].is_ascii_whitespace() {
                p += 1;
            }
            if p < len {
                let quote_opt = if bytes[p] == b'\'' || bytes[p] == b'"' {
                    let q = bytes[p];
                    p += 1;
                    Some(q)
                } else {
                    None
                };
                let val_start = p;
                if let Some(q) = quote_opt {
                    while p < len {
                        if bytes[p] == b'\\' {
                            p = (p + 2).min(len);
                            continue;
                        }
                        if bytes[p] == q {
                            break;
                        }
                        p += 1;
                    }
                    let val_end = p;
                    if p < len && bytes[p] == q {
                        p += 1;
                        while p < len && bytes[p].is_ascii_whitespace() {
                            p += 1;
                        }
                        if p < len && bytes[p] == b')' {
                            p += 1;
                            let raw_url = css_text[val_start..val_end].trim();
                            if let Some(rebased) = map_url(raw_url) {
                                let q_ch = q as char;
                                out.push_str("url(");
                                out.push(q_ch);
                                out.push_str(&rebased);
                                out.push(q_ch);
                                out.push(')');
                            } else {
                                out.push_str(&css_text[call_start..p]);
                            }
                            i = p;
                            continue;
                        }
                    }
                } else {
                    while p < len && bytes[p] != b')' && !bytes[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    let val_end = p;
                    while p < len && bytes[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if p < len && bytes[p] == b')' {
                        p += 1;
                        let raw_url = css_text[val_start..val_end].trim();
                        if let Some(rebased) = map_url(raw_url) {
                            out.push_str("url(\"");
                            out.push_str(&rebased);
                            out.push_str("\")");
                        } else {
                            out.push_str(&css_text[call_start..p]);
                        }
                        i = p;
                        continue;
                    }
                }
            }
        }

        let ch = css_text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Rebases relative `url(...)` references in `css_text` from `from_dir` to `to_dir` while ignoring
/// `url(...)` inside comments or strings, external URLs, `data:` URIs, `#fragment`s, and `/root` paths.
pub fn rebase_css_urls_in_text(css_text: &str, from_dir: &Path, to_dir: &Path) -> String {
    if from_dir == to_dir {
        return css_text.to_owned();
    }
    rewrite_css_urls_with(css_text, |raw_url| try_rebase_single_url(raw_url, from_dir, to_dir))
}

fn rebase_virtual_web_urls_in_text(css_text: &str, virtual_web_dir: &str) -> String {
    if virtual_web_dir.is_empty() {
        return css_text.to_owned();
    }
    rewrite_css_urls_with(css_text, |raw_url| {
        let lower = raw_url.to_ascii_lowercase();
        if raw_url.is_empty()
            || raw_url.starts_with('/')
            || raw_url.starts_with('#')
            || lower.starts_with("data:")
            || lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("//")
            || lower.starts_with("blob:")
            || lower.starts_with("chrome:")
        {
            return None;
        }
        let split_idx = raw_url.find(['?', '#']);
        let (clean_rel, suffix) = match split_idx {
            Some(idx) => (&raw_url[..idx], &raw_url[idx..]),
            None => (raw_url, ""),
        };
        let norm = normalize_virtual_posix(&format!("{virtual_web_dir}/{clean_rel}"));
        if norm.is_empty() {
            return None;
        }
        Some(format!("./{norm}{suffix}"))
    })
}

fn try_rebase_single_url(raw_url: &str, from_dir: &Path, to_dir: &Path) -> Option<String> {
    let lower = raw_url.to_ascii_lowercase();
    if raw_url.is_empty()
        || raw_url.starts_with('/')
        || raw_url.starts_with('#')
        || lower.starts_with("data:")
        || lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("//")
        || lower.starts_with("blob:")
        || lower.starts_with("chrome:")
    {
        return None;
    }
    let split_idx = raw_url.find(['?', '#']);
    let (clean_rel, suffix) = match split_idx {
        Some(idx) => (&raw_url[..idx], &raw_url[idx..]),
        None => (raw_url, ""),
    };
    let abs_target = from_dir.join(clean_rel);
    let rebased = relative_posix_path(to_dir, &abs_target)?;
    Some(format!("{rebased}{suffix}"))
}

struct ParsedCssImport {
    full_start: usize,
    full_end: usize,
    specifier: String,
    media_query: String,
}

/// Scans top-level `@import` statements in `css` (outside comments and strings).
fn scan_css_imports(css: &str) -> Vec<ParsedCssImport> {
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut imports = Vec::new();
    let mut i = 0usize;
    let mut brace_depth = 0usize;

    while i < len {
        let b = bytes[i];
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        if b == b'\'' || b == b'"' {
            let q = b;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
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
        if b == b'{' {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if b == b'}' {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0
            && b == b'@'
            && i + 7 < len
            && css[i..i + 7].eq_ignore_ascii_case("@import")
            && (bytes[i + 7].is_ascii_whitespace()
                || bytes[i + 7] == b'"'
                || bytes[i + 7] == b'\''
                || css[i + 7..].to_ascii_lowercase().starts_with("url("))
        {
            let start = i;
            let mut p = i + 7;
            while p < len && bytes[p].is_ascii_whitespace() {
                p += 1;
            }
            let mut spec = String::new();
            if p < len && (bytes[p] == b'\'' || bytes[p] == b'"') {
                let q = bytes[p];
                p += 1;
                let s_start = p;
                while p < len && bytes[p] != q {
                    if bytes[p] == b'\\' {
                        p = (p + 2).min(len);
                    } else {
                        p += 1;
                    }
                }
                spec = css[s_start..p.min(len)].trim().to_owned();
                if p < len && bytes[p] == q {
                    p += 1;
                }
            } else if p + 4 <= len && css[p..p + 4].eq_ignore_ascii_case("url(") {
                p += 4;
                while p < len && bytes[p].is_ascii_whitespace() {
                    p += 1;
                }
                if p < len && (bytes[p] == b'\'' || bytes[p] == b'"') {
                    let q = bytes[p];
                    p += 1;
                    let s_start = p;
                    while p < len && bytes[p] != q {
                        if bytes[p] == b'\\' {
                            p = (p + 2).min(len);
                        } else {
                            p += 1;
                        }
                    }
                    spec = css[s_start..p.min(len)].trim().to_owned();
                    if p < len && bytes[p] == q {
                        p += 1;
                    }
                    while p < len && bytes[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if p < len && bytes[p] == b')' {
                        p += 1;
                    }
                } else {
                    let s_start = p;
                    while p < len && bytes[p] != b')' {
                        p += 1;
                    }
                    spec = css[s_start..p.min(len)].trim().to_owned();
                    if p < len && bytes[p] == b')' {
                        p += 1;
                    }
                }
            }

            let media_start = p;
            while p < len && bytes[p] != b';' && bytes[p] != b'\n' && bytes[p] != b'{' {
                if bytes[p] == b'\'' || bytes[p] == b'"' {
                    let q = bytes[p];
                    p += 1;
                    while p < len && bytes[p] != q {
                        p += 1;
                    }
                }
                if p < len {
                    p += 1;
                }
            }
            let media_end = p;
            if p < len && bytes[p] == b';' {
                p += 1;
            }
            if !spec.is_empty() {
                imports.push(ParsedCssImport {
                    full_start: start,
                    full_end: p,
                    specifier: spec,
                    media_query: css[media_start..media_end].trim().to_owned(),
                });
                i = p;
                continue;
            }
        }

        let ch = css[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }

    imports
}

#[allow(clippy::too_many_arguments)]
fn inline_css_imports_in_text(
    raw_css: &str,
    current_dir: &Path,
    extra_origin_dirs: &[PathBuf],
    current_virtual_web_dir: Option<&str>,
    root_entry_dir: &Path,
    include_paths: &[PathBuf],
    project_source_root: &Path,
    project_root: &Path,
    workspace_root: &Path,
    asset_map: &HashMap<String, PathBuf>,
    loaded_files: &mut IndexMap<String, ()>,
    visited: &mut FxHashSet<PathBuf>,
) -> String {
    let rebase_segment = |segment: &str| -> String {
        if let Some(vdir) = current_virtual_web_dir {
            rebase_virtual_web_urls_in_text(segment, vdir)
        } else {
            rebase_css_urls_in_text(segment, current_dir, root_entry_dir)
        }
    };

    let imports = scan_css_imports(raw_css);
    if imports.is_empty() {
        return rebase_segment(raw_css);
    }

    let mut origin_dirs = Vec::with_capacity(1 + extra_origin_dirs.len());
    origin_dirs.push(current_dir.to_path_buf());
    for d in extra_origin_dirs {
        if !origin_dirs.contains(d) {
            origin_dirs.push(d.clone());
        }
    }

    let mut external_imports: Vec<String> = Vec::new();
    let mut chunks: Vec<String> = Vec::new();
    let mut last_idx = 0usize;

    for imp in imports {
        let before = &raw_css[last_idx..imp.full_start];
        if !before.is_empty() {
            chunks.push(rebase_segment(before));
        }
        last_idx = imp.full_end;

        let Some(resolved) = resolve_css_import_specifier(
            &imp.specifier,
            &origin_dirs,
            current_virtual_web_dir,
            include_paths,
            project_source_root,
            project_root,
            workspace_root,
            asset_map,
        ) else {
            external_imports.push(raw_css[imp.full_start..imp.full_end].to_owned());
            continue;
        };

        let canon = std::fs::canonicalize(&resolved.file_path)
            .map(crate::strip_windows_verbatim_path)
            .unwrap_or_else(|_| resolved.file_path.clone());
        if !visited.insert(canon.clone()) {
            continue;
        }
        loaded_files.insert(to_posix_string(&canon), ());

        if let Ok(child_css) = std::fs::read_to_string(&canon) {
            let child_dir = canon.parent().unwrap_or(current_dir);
            let inlined = inline_css_imports_in_text(
                &child_css,
                child_dir,
                &[],
                resolved.virtual_web_dir.as_deref(),
                root_entry_dir,
                include_paths,
                project_source_root,
                project_root,
                workspace_root,
                asset_map,
                loaded_files,
                visited,
            );
            if imp.media_query.is_empty() {
                chunks.push(inlined);
            } else {
                chunks.push(format!("@media {} {{\n{}\n}}", imp.media_query, inlined));
            }
        } else {
            external_imports.push(raw_css[imp.full_start..imp.full_end].to_owned());
        }
    }

    let tail = &raw_css[last_idx..];
    if !tail.is_empty() {
        chunks.push(rebase_segment(tail));
    }

    let mut out = String::new();
    if !external_imports.is_empty() {
        out.push_str(&external_imports.join("\n"));
        out.push('\n');
    }
    out.push_str(&chunks.join("\n"));
    out
}

/// Strips CSS comments (`/* ... */`), optionally preserving `/*! ... */` license comments when
/// `remove_special_comments` is `false`, and compacts redundant whitespace outside strings and
/// `calc(...)` expressions.
pub fn minify_css_native(css: &str, remove_special_comments: bool) -> String {
    if css.trim().is_empty() {
        return String::new();
    }
    // Try `grass_compiler` compressed output first when special comments can be removed
    if remove_special_comments {
        if let Ok(compressed) = compile_sass_string(css.to_owned(), None, Some(true), Some(false)) {
            let stripped = strip_all_css_comments(&compressed, true);
            return stripped.trim().to_owned();
        }
    }
    compact_css_whitespace(&strip_all_css_comments(css, remove_special_comments))
}

fn strip_all_css_comments(css: &str, remove_special: bool) -> String {
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    while i < len {
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let q = bytes[i];
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else if bytes[i] == q {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push_str(&css[start..i]);
            continue;
        }
        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            let is_special = i + 2 < len && bytes[i + 2] == b'!';
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            if is_special && !remove_special {
                out.push_str(&css[start..i]);
            }
            continue;
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn compact_css_whitespace(css: &str) -> String {
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    let mut pending_space = false;

    while i < len {
        let b = bytes[i];
        if b == b'\'' || b == b'"' {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            let q = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else if bytes[i] == q {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push_str(&css[start..i]);
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            out.push_str(&css[start..i]);
            pending_space = false;
            continue;
        }
        if b.is_ascii_whitespace() {
            pending_space = !out.is_empty();
            i += 1;
            continue;
        }
        if matches!(b, b'{' | b'}' | b';' | b':' | b',' | b'>') {
            pending_space = false;
            if b == b'}' && out.ends_with(';') {
                out.pop();
            }
            out.push(b as char);
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out.trim().to_owned()
}

pub fn bundle_global_style_native(input: &GlobalStyleBundleInput) -> Result<SassResult, String> {
    let ws_root = PathBuf::from(&input.workspace_root);
    let proj_root = input
        .project_root
        .as_deref()
        .filter(|s| !s.is_empty())
        .map_or_else(|| ws_root.clone(), PathBuf::from);
    let proj_src_root = input
        .project_source_root
        .as_deref()
        .filter(|s| !s.is_empty())
        .map_or_else(|| proj_root.join("src"), PathBuf::from);
    let include_paths_buf: Vec<PathBuf> = input
        .include_paths
        .iter()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    let asset_map_buf: HashMap<String, PathBuf> = input
        .asset_map
        .iter()
        .filter_map(|(k, v)| {
            let nk = normalize_virtual_posix(k);
            if nk.is_empty() || v.is_empty() {
                None
            } else {
                Some((nk, PathBuf::from(v)))
            }
        })
        .collect();

    let mut loaded_files: IndexMap<String, ()> = IndexMap::new();
    let mut warnings: Vec<NgrsDiagnostic> = Vec::new();
    let mut parts: Vec<String> = Vec::new();

    for raw_file in &input.files {
        let abs_file = resolve_entry_file(raw_file, &ws_root, &proj_root);
        if !abs_file.is_file() {
            return Err(format!(
                "Global stylesheet \"{raw_file}\" could not be found at \"{}\".",
                abs_file.display()
            ));
        }
        let canon_entry = std::fs::canonicalize(&abs_file).unwrap_or_else(|_| abs_file.clone());
        loaded_files.insert(to_posix_string(&canon_entry), ());
        let entry_dir = abs_file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| ws_root.clone());

        let ext_lower = abs_file
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext_lower == "scss" || ext_lower == "sass" {
            let mut sass_load_paths: Vec<String> = Vec::new();
            let mut push_lp = |p: &Path| {
                let s = p.to_string_lossy().into_owned();
                if !s.is_empty() && !sass_load_paths.contains(&s) {
                    sass_load_paths.push(s);
                }
            };
            push_lp(&entry_dir);
            for inc in &include_paths_buf {
                push_lp(inc);
            }
            push_lp(&proj_src_root);
            push_lp(&proj_root);
            push_lp(&ws_root);

            let res = compile_sass_with_deps(
                abs_file.to_string_lossy().into_owned(),
                Some(sass_load_paths),
                Some(false),
            )
            .map_err(|e| e.reason)?;

            let mut partial_dirs: Vec<PathBuf> = Vec::new();
            for lf in &res.loaded_files {
                loaded_files.insert(lf.clone(), ());
                if let Some(parent) = Path::new(lf).parent() {
                    let pb = parent.to_path_buf();
                    if !partial_dirs.contains(&pb) {
                        partial_dirs.push(pb);
                    }
                }
            }
            warnings.extend(res.warnings);

            let mut visited = FxHashSet::default();
            visited.insert(canon_entry);
            let inlined = inline_css_imports_in_text(
                &res.css,
                &entry_dir,
                &partial_dirs,
                None,
                &entry_dir,
                &include_paths_buf,
                &proj_src_root,
                &proj_root,
                &ws_root,
                &asset_map_buf,
                &mut loaded_files,
                &mut visited,
            );
            parts.push(inlined);
        } else {
            let raw_css = std::fs::read_to_string(&abs_file)
                .map_err(|e| format!("Failed to read stylesheet \"{}\": {e}", abs_file.display()))?;
            let mut visited = FxHashSet::default();
            visited.insert(canon_entry);
            let inlined = inline_css_imports_in_text(
                &raw_css,
                &entry_dir,
                &[],
                None,
                &entry_dir,
                &include_paths_buf,
                &proj_src_root,
                &proj_root,
                &ws_root,
                &asset_map_buf,
                &mut loaded_files,
                &mut visited,
            );
            parts.push(inlined);
        }
    }

    let mut combined = parts.join("\n");
    if input.minify && !combined.trim().is_empty() {
        combined = minify_css_native(&combined, input.remove_special_comments);
    }

    Ok(SassResult {
        css: combined,
        loaded_files: loaded_files.into_keys().collect(),
        warnings,
    })
}

// ============================================================================
// 2. Native Rust Critical CSS Inliner (`index.html` + `styles.css`)
// ============================================================================

#[derive(Debug, Clone)]
struct DomElement {
    tag_lower: String,
    id: Option<String>,
    classes: FxHashSet<String>,
    attrs: HashMap<String, String>,
    parent: Option<usize>,
    prev_sibling: Option<usize>,
}

#[derive(Debug, Default)]
struct DomDocument {
    elements: Vec<DomElement>,
    csp_nonce: Option<String>,
}

impl DomDocument {
    fn from_html(html: &str) -> Self {
        let parser = HtmlParser::new();
        let parsed = parser.parse(html, "index.html", &TokenizeOptions::default());
        let mut doc = Self::default();
        Self::collect_nodes(&parsed.root_nodes, None, &mut doc);
        doc
    }

    fn collect_nodes(nodes: &[HtmlNode], parent: Option<usize>, doc: &mut Self) {
        let mut prev_elem: Option<usize> = None;
        for node in nodes {
            if let HtmlNode::Element(el) = node {
                let raw_tag = el
                    .name
                    .rsplit_once(':')
                    .map_or(el.name.as_str(), |(_, local)| local);
                let tag_lower = raw_tag.to_ascii_lowercase();
                let mut id = None;
                let mut classes = FxHashSet::default();
                let mut attrs = HashMap::new();

                for attr in &el.attrs {
                    let raw_attr = attr
                        .name
                        .rsplit_once(':')
                        .map_or(attr.name.as_str(), |(_, local)| local);
                    let name_lower = raw_attr.to_ascii_lowercase();
                    if name_lower == "ngcspnonce"
                        && doc.csp_nonce.is_none()
                        && !attr.value.is_empty()
                    {
                        doc.csp_nonce = Some(attr.value.clone());
                    }
                    if name_lower == "id" && !attr.value.is_empty() {
                        id = Some(attr.value.clone());
                    } else if name_lower == "class" {
                        for cls in attr.value.split_whitespace() {
                            if !cls.is_empty() {
                                classes.insert(cls.to_owned());
                            }
                        }
                    }
                    attrs.insert(name_lower, attr.value.clone());
                }

                let idx = doc.elements.len();
                doc.elements.push(DomElement {
                    tag_lower,
                    id,
                    classes,
                    attrs,
                    parent,
                    prev_sibling: prev_elem,
                });
                prev_elem = Some(idx);
                Self::collect_nodes(&el.children, Some(idx), doc);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
    NextSibling,
    SubsequentSibling,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AttrOp {
    Exists,
    Equals,
    Includes,
    DashMatch,
    Prefix,
    Suffix,
    Substring,
}

#[derive(Debug, Clone)]
struct AttrMatcher {
    name_lower: String,
    op: AttrOp,
    value: String,
}

#[derive(Debug, Clone, Default)]
struct CompoundSelector {
    universal: bool,
    is_root: bool,
    impossible: bool,
    tag_lower: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<AttrMatcher>,
    not_compounds: Vec<CompoundSelector>,
}

impl CompoundSelector {
    fn matches_element(&self, elem: &DomElement) -> bool {
        if self.impossible {
            return false;
        }
        if self.is_root && elem.tag_lower != "html" {
            return false;
        }
        if let Some(ref tag) = self.tag_lower
            && elem.tag_lower != *tag
        {
            return false;
        }
        if let Some(ref id) = self.id
            && elem.id.as_deref() != Some(id.as_str())
        {
            return false;
        }
        for cls in &self.classes {
            if !elem.classes.contains(cls) {
                return false;
            }
        }
        for attr in &self.attrs {
            let Some(actual) = elem.attrs.get(&attr.name_lower) else {
                return false;
            };
            let ok = match attr.op {
                AttrOp::Exists => true,
                AttrOp::Equals => actual == &attr.value,
                AttrOp::Includes => actual.split_whitespace().any(|w| w == attr.value),
                AttrOp::DashMatch => {
                    actual == &attr.value
                        || (actual.starts_with(&attr.value)
                            && actual.as_bytes().get(attr.value.len()) == Some(&b'-'))
                }
                AttrOp::Prefix => !attr.value.is_empty() && actual.starts_with(&attr.value),
                AttrOp::Suffix => !attr.value.is_empty() && actual.ends_with(&attr.value),
                AttrOp::Substring => !attr.value.is_empty() && actual.contains(&attr.value),
            };
            if !ok {
                return false;
            }
        }
        for neg in &self.not_compounds {
            if neg.matches_element(elem) {
                return false;
            }
        }
        true
    }
}

fn parse_compound_selector(raw: &str) -> CompoundSelector {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return CompoundSelector {
            impossible: true,
            ..CompoundSelector::default()
        };
    }

    let bytes = trimmed.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut sel = CompoundSelector::default();
    let mut matched_any_part = false;

    while i < len {
        let b = bytes[i];
        if b == b'*' {
            sel.universal = true;
            matched_any_part = true;
            i += 1;
            continue;
        }
        if b == b'.' || b == b'#' {
            let is_class = b == b'.';
            i += 1;
            let start = i;
            while i < len && is_css_ident_byte(bytes[i], bytes.get(i.wrapping_sub(1))) {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else {
                    i += 1;
                }
            }
            let ident = unescape_css_ident(&trimmed[start..i]);
            if ident.is_empty() {
                sel.impossible = true;
                return sel;
            }
            if is_class {
                sel.classes.push(ident);
            } else {
                sel.id = Some(ident);
            }
            matched_any_part = true;
            continue;
        }
        if b == b'[' {
            i += 1;
            let start = i;
            while i < len && bytes[i] != b']' {
                if bytes[i] == b'\'' || bytes[i] == b'"' {
                    let q = bytes[i];
                    i += 1;
                    while i < len && bytes[i] != q {
                        if bytes[i] == b'\\' {
                            i = (i + 2).min(len);
                        } else {
                            i += 1;
                        }
                    }
                }
                if i < len {
                    i += 1;
                }
            }
            let inner = trimmed[start..i.min(len)].trim();
            if i < len && bytes[i] == b']' {
                i += 1;
            }
            if let Some(attr_m) = parse_attr_matcher(inner) {
                sel.attrs.push(attr_m);
                matched_any_part = true;
            } else {
                sel.impossible = true;
                return sel;
            }
            continue;
        }
        if b == b':' {
            // Pseudo-element `::...` -> strip remainder of pseudo-element
            if i + 1 < len && bytes[i + 1] == b':' {
                i += 2;
                i = skip_pseudo_token(bytes, i);
                if !matched_any_part {
                    sel.universal = true;
                    matched_any_part = true;
                }
                continue;
            }
            i += 1;
            let p_start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
                i += 1;
            }
            let pseudo_name = trimmed[p_start..i].to_ascii_lowercase();
            let mut paren_arg: Option<&str> = None;
            if i < len && bytes[i] == b'(' {
                i += 1;
                let arg_start = i;
                let mut depth = 1usize;
                while i < len && depth > 0 {
                    if bytes[i] == b'(' {
                        depth += 1;
                    } else if bytes[i] == b')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    i += 1;
                }
                paren_arg = Some(&trimmed[arg_start..i.min(len)]);
                if i < len && bytes[i] == b')' {
                    i += 1;
                }
            }

            match pseudo_name.as_str() {
                "root" => {
                    sel.is_root = true;
                    matched_any_part = true;
                }
                "not" => {
                    if let Some(arg) = paren_arg {
                        for part in split_top_level_commas(arg) {
                            let neg = parse_compound_selector(part);
                            if !neg.impossible {
                                sel.not_compounds.push(neg);
                            }
                        }
                    }
                    if !matched_any_part {
                        sel.universal = true;
                        matched_any_part = true;
                    }
                }
                // Legacy single-colon pseudo-elements and runtime interaction pseudo-classes
                "before" | "after" | "first-line" | "first-letter" | "hover" | "focus"
                | "focus-visible" | "focus-within" | "active" | "visited" | "link" | "any-link"
                | "target" | "disabled" | "enabled" | "checked" | "indeterminate" | "valid"
                | "invalid" | "required" | "optional" | "read-only" | "read-write"
                | "placeholder-shown" | "autofill" | "-webkit-autofill" | "empty"
                | "first-child" | "last-child" | "only-child" | "nth-child" | "nth-last-child"
                | "first-of-type" | "last-of-type" | "only-of-type" | "nth-of-type" => {
                    if !matched_any_part {
                        sel.universal = true;
                        matched_any_part = true;
                    }
                }
                "host" | "host-context" => {
                    sel.impossible = true;
                    return sel;
                }
                _ => {
                    if !matched_any_part {
                        sel.universal = true;
                        matched_any_part = true;
                    }
                }
            }
            continue;
        }

        // Element tag name at start of compound selector
        if !matched_any_part && (b.is_ascii_alphabetic() || b == b'_' || b == b'-') {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_') {
                i += 1;
            }
            sel.tag_lower = Some(trimmed[start..i].to_ascii_lowercase());
            matched_any_part = true;
            continue;
        }

        // Unrecognized syntax -> conservatively reject
        sel.impossible = true;
        return sel;
    }

    if !matched_any_part {
        sel.impossible = true;
    }
    sel
}

fn is_css_ident_byte(b: u8, prev: Option<&u8>) -> bool {
    b.is_ascii_alphanumeric()
        || b == b'-'
        || b == b'_'
        || b == b'\\'
        || b >= 0x80
        || prev == Some(&b'\\')
}

fn unescape_css_ident(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn skip_pseudo_token(bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_') {
        i += 1;
    }
    if i < len && bytes[i] == b'(' {
        let mut depth = 1usize;
        i += 1;
        while i < len && depth > 0 {
            if bytes[i] == b'(' {
                depth += 1;
            } else if bytes[i] == b')' {
                depth -= 1;
            }
            i += 1;
        }
    }
    i
}

fn parse_attr_matcher(inner: &str) -> Option<AttrMatcher> {
    if inner.is_empty() {
        return None;
    }
    let ops = [
        ("~=", AttrOp::Includes),
        ("|=", AttrOp::DashMatch),
        ("^=", AttrOp::Prefix),
        ("$=", AttrOp::Suffix),
        ("*=", AttrOp::Substring),
        ("=", AttrOp::Equals),
    ];
    for (tok, op) in ops {
        if let Some((lhs, rhs)) = inner.split_once(tok) {
            let name_lower = lhs.trim().to_ascii_lowercase();
            if name_lower.is_empty() {
                return None;
            }
            let mut val = rhs.trim();
            // Strip optional case-sensitivity flag (` i` / ` s`) after quoted value
            if (val.ends_with(" i") || val.ends_with(" I") || val.ends_with(" s") || val.ends_with(" S"))
                && val.len() > 2
            {
                let before_flag = val[..val.len() - 2].trim();
                if (before_flag.starts_with('"') && before_flag.ends_with('"'))
                    || (before_flag.starts_with('\'') && before_flag.ends_with('\''))
                {
                    val = before_flag;
                }
            }
            if ((val.starts_with('"') && val.ends_with('"'))
                || (val.starts_with('\'') && val.ends_with('\'')))
                && val.len() >= 2
            {
                val = &val[1..val.len() - 1];
            }
            return Some(AttrMatcher {
                name_lower,
                op,
                value: val.to_owned(),
            });
        }
    }
    Some(AttrMatcher {
        name_lower: inner.trim().to_ascii_lowercase(),
        op: AttrOp::Exists,
        value: String::new(),
    })
}

/// Splits a complex selector (`html body > app-root .hero`) into `(CompoundSelector, Combinator)` chains.
fn parse_complex_selector(selector: &str) -> Option<(Vec<CompoundSelector>, Vec<Combinator>)> {
    let trimmed = selector.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Expand top-level `:is(...)` / `:where(...)` single-argument wrappers when present
    let bytes = trimmed.as_bytes();
    let len = bytes.len();
    let mut compounds: Vec<CompoundSelector> = Vec::new();
    let mut combinators: Vec<Combinator> = Vec::new();
    let mut seg_start = 0usize;
    let mut i = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    while i < len {
        let b = bytes[i];
        if b == b'\'' || b == b'"' {
            let q = b;
            i += 1;
            while i < len && bytes[i] != q {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else {
                    i += 1;
                }
            }
            i = (i + 1).min(len);
            continue;
        }
        if b == b'(' {
            paren_depth += 1;
            i += 1;
            continue;
        }
        if b == b')' {
            paren_depth = paren_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if b == b'[' {
            bracket_depth += 1;
            i += 1;
            continue;
        }
        if b == b']' {
            bracket_depth = bracket_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if paren_depth == 0
            && bracket_depth == 0
            && (b.is_ascii_whitespace() || matches!(b, b'>' | b'+' | b'~'))
        {
            let seg = trimmed[seg_start..i].trim();
            if !seg.is_empty() {
                compounds.push(parse_compound_selector(seg));
            }
            let mut comb = Combinator::Descendant;
            while i < len && (bytes[i].is_ascii_whitespace() || matches!(bytes[i], b'>' | b'+' | b'~'))
            {
                match bytes[i] {
                    b'>' => comb = Combinator::Child,
                    b'+' => comb = Combinator::NextSibling,
                    b'~' => comb = Combinator::SubsequentSibling,
                    _ => {}
                }
                i += 1;
            }
            if !compounds.is_empty() && i < len {
                combinators.push(comb);
            }
            seg_start = i;
            continue;
        }

        i += 1;
    }

    let tail = trimmed[seg_start..].trim();
    if !tail.is_empty() {
        compounds.push(parse_compound_selector(tail));
    }
    if compounds.is_empty() || combinators.len() + 1 != compounds.len() {
        return None;
    }
    if compounds.iter().any(|c| c.impossible) {
        return None;
    }
    Some((compounds, combinators))
}

fn complex_selector_matches_at(
    doc: &DomDocument,
    elem_idx: usize,
    compounds: &[CompoundSelector],
    combinators: &[Combinator],
    comp_idx: usize,
) -> bool {
    if !compounds[comp_idx].matches_element(&doc.elements[elem_idx]) {
        return false;
    }
    if comp_idx == 0 {
        return true;
    }
    match combinators[comp_idx - 1] {
        Combinator::Child => doc.elements[elem_idx]
            .parent
            .is_some_and(|p| complex_selector_matches_at(doc, p, compounds, combinators, comp_idx - 1)),
        Combinator::Descendant => {
            let mut cur = doc.elements[elem_idx].parent;
            while let Some(anc) = cur {
                if complex_selector_matches_at(doc, anc, compounds, combinators, comp_idx - 1) {
                    return true;
                }
                cur = doc.elements[anc].parent;
            }
            false
        }
        Combinator::NextSibling => doc.elements[elem_idx]
            .prev_sibling
            .is_some_and(|prev| complex_selector_matches_at(doc, prev, compounds, combinators, comp_idx - 1)),
        Combinator::SubsequentSibling => {
            let mut cur = doc.elements[elem_idx].prev_sibling;
            while let Some(prev) = cur {
                if complex_selector_matches_at(doc, prev, compounds, combinators, comp_idx - 1) {
                    return true;
                }
                cur = doc.elements[prev].prev_sibling;
            }
            false
        }
    }
}

fn selector_matches_document(doc: &DomDocument, selector: &str) -> bool {
    if doc.elements.is_empty() {
        return false;
    }
    let Some((compounds, combinators)) = parse_complex_selector(selector) else {
        return false;
    };
    let last = compounds.len() - 1;
    (0..doc.elements.len())
        .any(|idx| complex_selector_matches_at(doc, idx, &compounds, &combinators, last))
}

fn split_top_level_commas(input: &str) -> Vec<&str> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;

    while i < len {
        let b = bytes[i];
        if b == b'\'' || b == b'"' {
            let q = b;
            i += 1;
            while i < len && bytes[i] != q {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                } else {
                    i += 1;
                }
            }
            i = (i + 1).min(len);
            continue;
        }
        match b {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b',' if paren == 0 && bracket == 0 => {
                out.push(input[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = input[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

enum TopCssItem<'a> {
    AtStatement,
    AtBlock { header: &'a str, body: &'a str },
    StyleRule { prelude: &'a str, body: &'a str },
}

fn parse_css_items(css: &str) -> Vec<TopCssItem<'_>> {
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut items = Vec::new();
    let mut i = 0usize;

    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }

        let rule_start = i;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        while i < len {
            let b = bytes[i];
            if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(len);
                continue;
            }
            if b == b'\'' || b == b'"' {
                let q = b;
                i += 1;
                while i < len && bytes[i] != q {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(len);
                    } else {
                        i += 1;
                    }
                }
                i = (i + 1).min(len);
                continue;
            }
            match b {
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b'[' => bracket += 1,
                b']' => bracket = bracket.saturating_sub(1),
                b';' if paren == 0 && bracket == 0 => {
                    let stmt = css[rule_start..=i].trim();
                    if stmt.starts_with('@') {
                        items.push(TopCssItem::AtStatement);
                    }
                    i += 1;
                    break;
                }
                b'{' if paren == 0 && bracket == 0 => {
                    let header = css[rule_start..i].trim();
                    i += 1;
                    let body_start = i;
                    let mut depth = 1usize;
                    while i < len && depth > 0 {
                        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                            i += 2;
                            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                                i += 1;
                            }
                            i = (i + 2).min(len);
                            continue;
                        }
                        if bytes[i] == b'\'' || bytes[i] == b'"' {
                            let q = bytes[i];
                            i += 1;
                            while i < len && bytes[i] != q {
                                if bytes[i] == b'\\' {
                                    i = (i + 2).min(len);
                                } else {
                                    i += 1;
                                }
                            }
                            i = (i + 1).min(len);
                            continue;
                        }
                        if bytes[i] == b'{' {
                            depth += 1;
                        } else if bytes[i] == b'}' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        i += 1;
                    }
                    let body = &css[body_start..i.min(len)];
                    if i < len && bytes[i] == b'}' {
                        i += 1;
                    }
                    if header.starts_with('@') {
                        items.push(TopCssItem::AtBlock { header, body });
                    } else if !header.is_empty() {
                        items.push(TopCssItem::StyleRule {
                            prelude: header,
                            body,
                        });
                    }
                    break;
                }
                _ => {}
            }
            i += 1;
        }
    }

    items
}

fn extract_critical_rules_rec(
    doc: &DomDocument,
    css: &str,
    out_rules: &mut Vec<String>,
    font_faces: &mut Vec<(String, String)>,
    keyframes: &mut IndexMap<String, String>,
    referenced_view_text: &mut String,
) {
    let clean = strip_all_css_comments(css, true);
    for item in parse_css_items(&clean) {
        match item {
            TopCssItem::AtStatement => {}
            TopCssItem::AtBlock { header, body } => {
                let lower = header.to_ascii_lowercase();
                if lower.starts_with("@font-face") {
                    let family = extract_font_family_name(body).unwrap_or_default();
                    font_faces.push((family, format!("{header}{{{body}}}")));
                } else if lower.starts_with("@keyframes") || lower.starts_with("@-webkit-keyframes")
                {
                    let name = header
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("")
                        .trim_matches(['"', '\''])
                        .to_owned();
                    if !name.is_empty() {
                        keyframes.insert(name, format!("{header}{{{body}}}"));
                    }
                } else if lower.starts_with("@media")
                    || lower.starts_with("@supports")
                    || lower.starts_with("@layer")
                    || lower.starts_with("@container")
                {
                    let mut inner_rules = Vec::new();
                    extract_critical_rules_rec(
                        doc,
                        body,
                        &mut inner_rules,
                        font_faces,
                        keyframes,
                        referenced_view_text,
                    );
                    if !inner_rules.is_empty() {
                        out_rules.push(format!("{header}{{{}}}", inner_rules.join("")));
                    }
                }
            }
            TopCssItem::StyleRule { prelude, body } => {
                let matched_selectors: Vec<&str> = split_top_level_commas(prelude)
                    .into_iter()
                    .filter(|sel| selector_matches_document(doc, sel))
                    .collect();
                if !matched_selectors.is_empty() {
                    referenced_view_text.push_str(body);
                    referenced_view_text.push(';');
                    out_rules.push(format!("{}{{{body}}}", matched_selectors.join(",")));
                }
            }
        }
    }
}

fn extract_font_family_name(font_face_body: &str) -> Option<String> {
    for decl in font_face_body.split(';') {
        if let Some((prop, val)) = decl.split_once(':')
            && prop.trim().eq_ignore_ascii_case("font-family")
        {
            let cleaned = val.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }
    None
}

fn extract_critical_css_with_doc(doc: &DomDocument, css: &str, minify: bool) -> String {
    let mut rules: Vec<String> = Vec::new();
    let mut font_faces: Vec<(String, String)> = Vec::new();
    let mut keyframes: IndexMap<String, String> = IndexMap::new();
    let mut referenced_decls = String::new();

    extract_critical_rules_rec(
        doc,
        css,
        &mut rules,
        &mut font_faces,
        &mut keyframes,
        &mut referenced_decls,
    );

    if rules.is_empty() {
        return String::new();
    }

    let ref_lower = referenced_decls.to_ascii_lowercase();
    let mut final_parts: Vec<String> = Vec::new();

    for (family, raw_rule) in font_faces {
        if family.is_empty() || ref_lower.contains(&family) {
            final_parts.push(raw_rule);
        }
    }
    final_parts.extend(rules);
    for (kf_name, kf_rule) in keyframes {
        if ref_lower.contains(&kf_name.to_ascii_lowercase()) {
            final_parts.push(kf_rule);
        }
    }

    let joined = final_parts.join("\n");
    if minify {
        minify_css_native(&joined, true)
    } else {
        joined
    }
}

#[derive(Debug, Clone)]
pub struct CriticalCssInlineInput {
    pub html: String,
    pub output_path: String,
    pub deploy_url: Option<String>,
    pub minify: bool,
    pub auto_csp: bool,
    pub stylesheets: HashMap<String, String>,
}

struct MatchedStylesheetLink {
    start: usize,
    end: usize,
    raw_tag: String,
    href: String,
    media: Option<String>,
}

fn parse_tag_attr(tag: &str, target_attr_lower: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    // Skip `<link`
    while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
        i += 1;
    }
    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || bytes[i] == b'>' || bytes[i] == b'/' {
            break;
        }
        let name_start = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = tag[name_start..i].to_ascii_lowercase();
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut val = String::new();
        if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < len && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < len && bytes[i] != q {
                    i += 1;
                }
                val = tag[v_start..i.min(len)].to_owned();
                if i < len && bytes[i] == q {
                    i += 1;
                }
            } else {
                let v_start = i;
                while i < len
                    && !bytes[i].is_ascii_whitespace()
                    && bytes[i] != b'>'
                    && bytes[i] != b'/'
                {
                    i += 1;
                }
                val = tag[v_start..i].to_owned();
            }
        }
        if name == target_attr_lower {
            return Some(val);
        }
    }
    None
}

fn find_stylesheet_links(html: &str) -> Vec<MatchedStylesheetLink> {
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut noscript_depth = 0usize;

    while i < len {
        if html[i..].starts_with("<!--") {
            if let Some(end_rel) = html[i + 4..].find("-->") {
                i += 4 + end_rel + 3;
                continue;
            }
            break;
        }
        if bytes[i] == b'<' {
            if i + 9 <= len && html[i..i + 9].eq_ignore_ascii_case("<noscript") {
                noscript_depth += 1;
            } else if i + 10 <= len && html[i..i + 10].eq_ignore_ascii_case("</noscript") {
                noscript_depth = noscript_depth.saturating_sub(1);
            } else if noscript_depth == 0
                && i + 5 < len
                && html[i..i + 5].eq_ignore_ascii_case("<link")
                && (bytes[i + 5].is_ascii_whitespace() || bytes[i + 5] == b'>')
            {
                let tag_start = i;
                let mut p = i + 5;
                while p < len && bytes[p] != b'>' {
                    if bytes[p] == b'"' || bytes[p] == b'\'' {
                        let q = bytes[p];
                        p += 1;
                        while p < len && bytes[p] != q {
                            p += 1;
                        }
                    }
                    if p < len {
                        p += 1;
                    }
                }
                if p < len && bytes[p] == b'>' {
                    p += 1;
                    let raw_tag = &html[tag_start..p];
                    let rel = parse_tag_attr(raw_tag, "rel").unwrap_or_default();
                    let is_stylesheet = rel
                        .split_whitespace()
                        .any(|tok| tok.eq_ignore_ascii_case("stylesheet"));
                    if is_stylesheet
                        && let Some(href) = parse_tag_attr(raw_tag, "href")
                    {
                        let lower_href = href.trim().to_ascii_lowercase();
                        let is_external = lower_href.starts_with("http://")
                            || lower_href.starts_with("https://")
                            || lower_href.starts_with("//")
                            || lower_href.starts_with("data:");
                        let existing_media = parse_tag_attr(raw_tag, "media");
                        let already_print_preload = existing_media
                            .as_deref()
                            .is_some_and(|m| m.eq_ignore_ascii_case("print"))
                            && html[p..].trim_start().to_ascii_lowercase().starts_with("<noscript>");
                        if !is_external && !already_print_preload {
                            out.push(MatchedStylesheetLink {
                                start: tag_start,
                                end: p,
                                raw_tag: raw_tag.to_owned(),
                                href,
                                media: existing_media,
                            });
                        }
                    }
                    i = p;
                    continue;
                }
            }
        }
        let ch = html[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }

    out
}

fn strip_attr_from_tag(tag: &str, target_attr_lower: &str) -> String {
    let bytes = tag.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
        out.push(bytes[i] as char);
        i += 1;
    }
    while i < len {
        let ws_start = i;
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        if bytes[i] == b'>' || (bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'>') {
            out.push_str(&tag[i..]);
            break;
        }
        let name_start = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = tag[name_start..i].to_ascii_lowercase();
        let mut p = i;
        while p < len && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        if p < len && bytes[p] == b'=' {
            p += 1;
            while p < len && bytes[p].is_ascii_whitespace() {
                p += 1;
            }
            if p < len && (bytes[p] == b'"' || bytes[p] == b'\'') {
                let q = bytes[p];
                p += 1;
                while p < len && bytes[p] != q {
                    p += 1;
                }
                if p < len && bytes[p] == q {
                    p += 1;
                }
            } else {
                while p < len
                    && !bytes[p].is_ascii_whitespace()
                    && bytes[p] != b'>'
                    && bytes[p] != b'/'
                {
                    p += 1;
                }
            }
            i = p;
        }
        if name != target_attr_lower {
            out.push_str(&tag[ws_start..i]);
        }
    }
    out
}

fn append_attrs_to_link_tag(tag: &str, extra_attrs: &str) -> String {
    let trimmed = tag.trim_end();
    if let Some(stem) = trimmed.strip_suffix("/>") {
        format!("{} {extra_attrs}>", stem.trim_end())
    } else if let Some(stem) = trimmed.strip_suffix('>') {
        format!("{} {extra_attrs}>", stem.trim_end())
    } else {
        format!("{trimmed} {extra_attrs}")
    }
}

fn resolve_stylesheet_content(
    href: &str,
    deploy_url: Option<&str>,
    output_path: &Path,
    stylesheets: &HashMap<String, String>,
) -> Option<String> {
    let mut clean = href.split(['?', '#']).next().unwrap_or(href).trim();
    if let Some(dep) = deploy_url.filter(|d| !d.is_empty())
        && let Some(stripped) = clean.strip_prefix(dep)
    {
        clean = stripped;
    }
    clean = clean.trim_start_matches('/');
    if let Some(mem) = stylesheets.get(clean).or_else(|| stylesheets.get(href)) {
        return Some(mem.clone());
    }
    let disk_path = output_path.join(clean);
    std::fs::read_to_string(disk_path).ok()
}

pub fn inline_critical_css_native(input: &CriticalCssInlineInput) -> String {
    let links = find_stylesheet_links(&input.html);
    if links.is_empty() {
        return input.html.clone();
    }

    let doc = DomDocument::from_html(&input.html);
    let use_csp = doc.csp_nonce.is_some() || input.auto_csp;
    let out_dir = Path::new(&input.output_path);

    let mut result = String::with_capacity(input.html.len() + 4096);
    let mut last_idx = 0usize;
    let mut inserted_csp_script = false;
    let mut inlined_any = false;

    for link in links {
        result.push_str(&input.html[last_idx..link.start]);
        last_idx = link.end;

        let Some(css_text) = resolve_stylesheet_content(
            &link.href,
            input.deploy_url.as_deref(),
            out_dir,
            &input.stylesheets,
        ) else {
            result.push_str(&link.raw_tag);
            continue;
        };

        let critical_css = extract_critical_css_with_doc(&doc, &css_text, input.minify);
        inlined_any = true;

        if use_csp && !inserted_csp_script {
            inserted_csp_script = true;
            if let Some(ref nonce) = doc.csp_nonce {
                result.push_str(&format!(
                    "<script nonce=\"{nonce}\">{LINK_LOAD_SCRIPT_CONTENT}</script>"
                ));
            } else {
                result.push_str(&format!("<script>{LINK_LOAD_SCRIPT_CONTENT}</script>"));
            }
        }

        if !critical_css.is_empty() {
            if let Some(ref nonce) = doc.csp_nonce {
                result.push_str(&format!("<style nonce=\"{nonce}\">{critical_css}</style>"));
            } else {
                result.push_str(&format!("<style>{critical_css}</style>"));
            }
        }

        let target_media = link
            .media
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or("all");
        let stripped_link = strip_attr_from_tag(&strip_attr_from_tag(&link.raw_tag, "media"), "onload");
        let async_link = if use_csp {
            append_attrs_to_link_tag(
                &stripped_link,
                &format!("media=\"print\" {CSP_MEDIA_ATTR}=\"{target_media}\""),
            )
        } else {
            append_attrs_to_link_tag(
                &stripped_link,
                &format!("media=\"print\" onload=\"this.media='{target_media}'\""),
            )
        };
        let noscript_link = strip_attr_from_tag(&link.raw_tag, "onload");

        result.push_str(&async_link);
        result.push_str(&format!("<noscript>{noscript_link}</noscript>"));
    }

    result.push_str(&input.html[last_idx..]);
    let _ = inlined_any;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_css_inliner_matches_root_tags_classes_keyframes_fonts_and_csp_nonce() {
        let html = "<!doctype html>\n<html lang=\"en\">\n<head>\n  <base href=\"/\">\n  <link rel=\"stylesheet\" href=\"styles-1234.css\" crossorigin=\"anonymous\">\n</head>\n<body>\n  <app-root ngCspNonce=\"sec-123\" class=\"shell-ready\"></app-root>\n</body>\n</html>\n";
        let css = r#"
            @font-face { font-family: 'Inter'; src: url('./media/inter.woff2') format('woff2'); }
            @font-face { font-family: 'UnusedFont'; src: url('./media/unused.woff2') format('woff2'); }
            @keyframes fadeIn { from { opacity: 0; } to { opacity: 1; } }
            @keyframes unusedSpin { to { transform: rotate(360deg); } }
            :root { --surface-bg: #f0f9fc; --brand-primary: #0055aa; }
            html, body { margin: 0; font-family: 'Inter', sans-serif; background: var(--surface-bg); }
            body > app-root.shell-ready { display: block; animation: fadeIn 0.2s ease; }
            .non-critical-dialog { position: fixed; z-index: 9999; }
            @media (min-width: 768px) {
              app-root { min-height: 100vh; }
              .unused-desktop { display: grid; }
            }
        "#;

        let mut stylesheets = HashMap::new();
        stylesheets.insert("styles-1234.css".to_owned(), css.to_owned());

        let out = inline_critical_css_native(&CriticalCssInlineInput {
            html: html.to_owned(),
            output_path: "/tmp".to_owned(),
            deploy_url: None,
            minify: true,
            auto_csp: false,
            stylesheets,
        });

        assert!(out.contains("<style nonce=\"sec-123\">"), "expected CSP nonce on <style>: {out}");
        assert!(out.contains("--surface-bg:#f0f9fc") || out.contains("--surface-bg: #f0f9fc"), "expected :root variables: {out}");
        assert!(out.contains("Inter"), "expected used @font-face Inter: {out}");
        assert!(!out.contains("UnusedFont"), "unused @font-face must not be inlined: {out}");
        assert!(out.contains("fadeIn"), "expected used @keyframes fadeIn: {out}");
        assert!(!out.contains("unusedSpin"), "unused @keyframes must not be inlined: {out}");
        assert!(!out.contains("non-critical-dialog"), "non-critical rule must stay external: {out}");
        assert!(!out.contains("unused-desktop"), "non-critical @media rule must stay external: {out}");
        assert!(out.contains("min-height:100vh") || out.contains("min-height: 100vh"), "critical @media rule must be inlined: {out}");
        assert!(out.contains("ngCspMedia=\"all\"") && !out.contains("onload="), "CSP document must use ngCspMedia instead of inline onload: {out}");
        assert!(out.contains("<noscript><link rel=\"stylesheet\" href=\"styles-1234.css\" crossorigin=\"anonymous\"></noscript>"));
    }

    #[test]
    fn bundle_global_style_native_inlines_scss_use_and_nested_css_imports_with_url_rebasing() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("ngrs_style_bundle_{unique}"));
        let sub_dir = tmp.join("src").join("styles").join("sub");
        std::fs::create_dir_all(sub_dir.join("fonts")).unwrap();
        std::fs::write(sub_dir.join("fonts").join("brand.woff2"), b"FAKEFONT").unwrap();
        std::fs::write(
            sub_dir.join("tokens.css"),
            "@font-face { font-family: 'Brand'; src: url('./fonts/brand.woff2') format('woff2'); }\n:root { --tok-gap: 16px; }\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("src").join("styles").join("_global.scss"),
            "@import './sub/tokens.css';\nbody { margin: 0; gap: var(--tok-gap); }\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("src").join("styles").join("style.scss"),
            "@use 'global';\napp-root { display: block; }\n",
        )
        .unwrap();

        let bundled = bundle_global_style_native(&GlobalStyleBundleInput {
            files: vec!["src/styles/style.scss".to_owned()],
            workspace_root: tmp.to_string_lossy().into_owned(),
            project_root: Some(tmp.to_string_lossy().into_owned()),
            project_source_root: Some(tmp.join("src").to_string_lossy().into_owned()),
            include_paths: Vec::new(),
            minify: true,
            remove_special_comments: true,
            asset_map: HashMap::new(),
        })
        .expect("bundle_global_style_native succeeded");

        let _ = std::fs::remove_dir_all(&tmp);

        assert!(!bundled.css.contains("@import"), "nested CSS @import must be inlined: {}", bundled.css);
        assert!(bundled.css.contains("--tok-gap:16px") || bundled.css.contains("--tok-gap: 16px"), "expected tokens.css content: {}", bundled.css);
        assert!(bundled.css.contains("./sub/fonts/brand.woff2"), "expected relative url() rebased to src/styles/: {}", bundled.css);
        assert!(bundled.css.contains("app-root{display:block}") || bundled.css.contains("app-root { display: block"), "expected style.scss rules: {}", bundled.css);
    }

    #[test]
    fn bundle_global_style_native_resolves_angular_json_asset_map_imports_and_rebases_web_urls() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("ngrs_asset_map_bundle_{unique}"));
        let pub_assets = tmp.join("public").join("assets");
        std::fs::create_dir_all(pub_assets.join("images")).unwrap();
        std::fs::create_dir_all(tmp.join("src")).unwrap();
        std::fs::write(pub_assets.join("images").join("bg.png"), b"PNG").unwrap();
        std::fs::write(
            pub_assets.join("style.css"),
            ".asset-banner { background-image: url('./images/bg.png'); color: #123456; }\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("src").join("_global.scss"),
            "@import 'assets/style.css';\nbody { margin: 0; }\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("src").join("styles.scss"),
            "@use 'global.scss';\n",
        )
        .unwrap();

        let mut asset_map = HashMap::new();
        asset_map.insert(
            "assets/style.css".to_owned(),
            pub_assets.join("style.css").to_string_lossy().into_owned(),
        );

        let bundled = bundle_global_style_native(&GlobalStyleBundleInput {
            files: vec!["src/styles.scss".to_owned()],
            workspace_root: tmp.to_string_lossy().into_owned(),
            project_root: Some(tmp.to_string_lossy().into_owned()),
            project_source_root: Some(tmp.join("src").to_string_lossy().into_owned()),
            include_paths: Vec::new(),
            minify: false,
            remove_special_comments: true,
            asset_map,
        })
        .expect("bundle_global_style_native with asset_map succeeded");

        let _ = std::fs::remove_dir_all(&tmp);

        assert!(!bundled.css.contains("@import"), "asset_map @import must be inlined: {}", bundled.css);
        assert!(bundled.css.contains(".asset-banner"), "expected asset style.css rules: {}", bundled.css);
        assert!(bundled.css.contains("./assets/images/bg.png"), "expected virtual web-dir url() rebasing: {}", bundled.css);
    }
}
