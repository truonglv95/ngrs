use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateTarget {
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub line_text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TsMemberInfo {
    pub name: String,
    pub line: usize,
    pub col: usize,
    pub is_method: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectorInfo {
    pub selector: String,
    pub path: String,
    pub class_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateCompletions {
    pub members: Vec<TsMemberInfo>,
    pub selectors: Vec<SelectorInfo>,
}

fn has_ext_ci(path: &str, expected: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

fn is_tag_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn extract_quoted_value(haystack: &str, key: &str) -> Option<String> {
    let idx = haystack.find(key)?;
    let rest = haystack[idx + key.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let quote = rest.bytes().next()?;
    if quote != b'\'' && quote != b'"' {
        return None;
    }
    let inner = &rest[1..];
    let end = inner.find(quote as char)?;
    Some(inner[..end].to_string())
}

fn resolve_rel_path(base_file: &str, rel: &str) -> String {
    if rel.starts_with('/') {
        return rel.to_string();
    }
    let dir = match base_file.rfind('/') {
        Some(pos) => &base_file[..pos],
        None => "",
    };
    let mut stack: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    format!("/{}", stack.join("/"))
}

pub fn find_component_ts_for_html(
    files: &BTreeMap<String, String>,
    html_path: &str,
) -> Option<String> {
    for (p, content) in files {
        if !has_ext_ci(p, "ts") {
            continue;
        }
        if let Some(tpl) = extract_quoted_value(content, "templateUrl")
            && resolve_rel_path(p, &tpl) == html_path
        {
            return Some(p.clone());
        }
    }
    let guess = html_path.strip_suffix(".html").map(|s| format!("{s}.ts"))?;
    files.contains_key(&guess).then_some(guess)
}

fn extract_export_class_name(ts_code: &str) -> Option<String> {
    let idx = ts_code.find("export class ")?;
    let rest = ts_code[idx + "export class ".len()..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(rest.len());
    (end > 0).then(|| rest[..end].to_string())
}

pub fn extract_workspace_selectors(files: &BTreeMap<String, String>) -> Vec<SelectorInfo> {
    let mut out = Vec::new();
    for (p, content) in files {
        if !has_ext_ci(p, "ts") {
            continue;
        }
        let Some(sel_raw) = extract_quoted_value(content, "selector") else {
            continue;
        };
        let Some(class_name) = extract_export_class_name(content) else {
            continue;
        };
        for part in sel_raw.split(',') {
            let clean = part.trim().trim_start_matches('[').trim_end_matches(']');
            if !clean.is_empty() {
                out.push(SelectorInfo {
                    selector: clean.to_string(),
                    path: p.clone(),
                    class_name: class_name.clone(),
                });
            }
        }
    }
    out
}

pub fn extract_ts_class_members(ts_code: &str) -> Vec<TsMemberInfo> {
    let ignored_props = [
        "const", "let", "var", "return", "import", "export", "selector", "templateUrl",
        "styleUrl", "template", "styles", "imports", "standalone",
    ];
    let ignored_methods = ["constructor", "if", "for", "while", "switch", "catch"];
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for (idx, raw_line) in ts_code.lines().enumerate() {
        let trimmed = raw_line.trim();
        let mut s = trimmed;
        for kw in ["public ", "private ", "protected ", "readonly ", "async "] {
            if let Some(rest) = s.strip_prefix(kw) {
                s = rest.trim_start();
            }
        }
        let ident_end = s
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$')
            .unwrap_or(0);
        if ident_end == 0 {
            continue;
        }
        let name = &s[..ident_end];
        let after = s[ident_end..].trim_start();

        if (after.starts_with('=') || after.starts_with(':'))
            && !ignored_props.contains(&name)
            && seen.insert(name.to_string())
        {
            let col = raw_line.find(name).map(|c| c + 1).unwrap_or(1);
            out.push(TsMemberInfo {
                name: name.to_string(),
                line: idx + 1,
                col,
                is_method: false,
                detail: trimmed.to_string(),
            });
            continue;
        }

        if after.starts_with('(')
            && let Some(close_paren) = after.find(')')
        {
            let tail = after[close_paren + 1..].trim_start();
            if (tail.starts_with(':') || tail.starts_with('{'))
                && !ignored_methods.contains(&name)
                && seen.insert(name.to_string())
            {
                let col = raw_line.find(name).map(|c| c + 1).unwrap_or(1);
                out.push(TsMemberInfo {
                    name: name.to_string(),
                    line: idx + 1,
                    col,
                    is_method: true,
                    detail: trimmed.to_string(),
                });
            }
        }
    }
    out
}

fn find_member_in_ts(
    files: &BTreeMap<String, String>,
    ts_path: &str,
    member_name: &str,
) -> Option<TemplateTarget> {
    let code = files.get(ts_path)?;
    for m in extract_ts_class_members(code) {
        if m.name == member_name {
            return Some(TemplateTarget {
                path: ts_path.to_string(),
                line: m.line,
                col: m.col,
                line_text: m.detail,
            });
        }
    }
    for (idx, line) in code.lines().enumerate() {
        if let Some(col_idx) = line.find(member_name) {
            return Some(TemplateTarget {
                path: ts_path.to_string(),
                line: idx + 1,
                col: col_idx + 1,
                line_text: line.trim().to_string(),
            });
        }
    }
    None
}

fn find_injected_type_name(ts_code: &str, holder: &str) -> Option<String> {
    for line in ts_code.lines() {
        if !line.contains(holder) {
            continue;
        }
        if let Some(idx) = line.find("inject(") {
            let rest = line[idx + "inject(".len()..].trim_start();
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            if end > 0 {
                return Some(rest[..end].to_string());
            }
        }
        if let Some(pos) = line.find(&format!("{holder}:")) {
            let rest = line[pos + holder.len() + 1..].trim_start();
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            if end > 0 {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}

pub fn resolve_angular_template_target(
    files: &BTreeMap<String, String>,
    html_path: &str,
    line_num: usize,
    col_num: usize,
) -> Option<TemplateTarget> {
    let html = files.get(html_path)?;
    let line_str = html.lines().nth(line_num.saturating_sub(1))?;
    let bytes = line_str.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let idx = col_num.saturating_sub(1).min(bytes.len().saturating_sub(1));

    // Check tag name (<ui-stat-card or </ui-stat-card)
    let mut t_start = idx;
    while t_start > 0 && is_tag_char(bytes[t_start - 1]) {
        t_start -= 1;
    }
    let mut t_end = idx;
    while t_end < bytes.len() && is_tag_char(bytes[t_end]) {
        t_end += 1;
    }
    if t_end > t_start {
        let prefix = &line_str[..t_start];
        if prefix.ends_with('<') || prefix.ends_with("</") {
            let tag = &line_str[t_start..t_end];
            if let Some(sel) = extract_workspace_selectors(files)
                .into_iter()
                .find(|s| s.selector == tag)
            {
                let code = files.get(&sel.path)?;
                let (cls_line, line_text) = code
                    .lines()
                    .enumerate()
                    .find(|(_, l)| l.contains(&format!("class {}", sel.class_name)))
                    .map(|(i, l)| (i + 1, l.trim().to_string()))
                    .unwrap_or((1, String::new()));
                return Some(TemplateTarget {
                    path: sel.path,
                    line: cls_line,
                    col: 1,
                    line_text,
                });
            }
        }
    }

    // Word identifier at cursor
    let mut w_start = idx;
    while w_start > 0 && is_ident_char(bytes[w_start - 1]) {
        w_start -= 1;
    }
    let mut w_end = idx;
    while w_end < bytes.len() && is_ident_char(bytes[w_end]) {
        w_end += 1;
    }
    if w_end <= w_start {
        return None;
    }
    let word = &line_str[w_start..w_end];
    let before = line_str[..w_start].trim_end();

    // Attribute selector match (e.g. appHighlight)
    if !before.ends_with('.')
        && let Some(sel) = extract_workspace_selectors(files)
            .into_iter()
            .find(|s| s.selector == word)
    {
        let code = files.get(&sel.path)?;
        let (cls_line, line_text) = code
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains(&format!("class {}", sel.class_name)))
            .map(|(i, l)| (i + 1, l.trim().to_string()))
            .unwrap_or((1, String::new()));
        return Some(TemplateTarget {
            path: sel.path,
            line: cls_line,
            col: 1,
            line_text,
        });
    }

    let comp_ts = find_component_ts_for_html(files, html_path)?;
    let comp_code = files.get(&comp_ts)?;

    // Check chain holder.member (e.g. store.orders)
    if let Some(before_dot) = before.strip_suffix('.') {
        let trimmed = before_dot.trim_end();
        let h_bytes = trimmed.as_bytes();
        let mut h_start = h_bytes.len();
        while h_start > 0 && is_ident_char(h_bytes[h_start - 1]) {
            h_start -= 1;
        }
        let holder = &trimmed[h_start..];
        if !holder.is_empty()
            && let Some(type_name) = find_injected_type_name(comp_code, holder)
        {
            for (p, code) in files {
                if has_ext_ci(p, "ts")
                    && code.contains(&format!("class {type_name}"))
                    && let Some(hit) = find_member_in_ts(files, p, word)
                {
                    return Some(hit);
                }
            }
        }
    }

    if let Some(hit) = find_member_in_ts(files, &comp_ts, word) {
        return Some(hit);
    }

    let (cls_line, line_text) = comp_code
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("export class "))
        .map(|(i, l)| (i + 1, l.trim().to_string()))
        .unwrap_or((1, String::new()));
    Some(TemplateTarget {
        path: comp_ts,
        line: cls_line,
        col: 1,
        line_text,
    })
}

pub fn get_angular_template_completions(
    files: &BTreeMap<String, String>,
    html_path: &str,
) -> TemplateCompletions {
    let members = find_component_ts_for_html(files, html_path)
        .and_then(|ts_path| files.get(&ts_path))
        .map(|code| extract_ts_class_members(code))
        .unwrap_or_default();
    let selectors = extract_workspace_selectors(files);
    TemplateCompletions { members, selectors }
}

pub fn resolve_global_styles(
    files: &BTreeMap<String, String>,
    node_modules: &BTreeMap<String, String>,
    compiled_styles: &BTreeMap<String, String>,
) -> String {
    let mut chunks: Vec<String> = Vec::new();
    if let Some(ng_raw) = files.get("/angular.json")
        && let Ok(ng_json) = serde_json::from_str::<serde_json::Value>(ng_raw)
        && let Some(projects) = ng_json.get("projects").and_then(|p| p.as_object())
        && let Some((_, first_proj)) = projects.iter().next()
        && let Some(style_arr) = first_proj
            .pointer("/architect/build/options/styles")
            .and_then(|v| v.as_array())
    {
        for entry in style_arr {
            let raw_path = entry
                .as_str()
                .or_else(|| entry.get("input").and_then(|i| i.as_str()));
            let Some(raw) = raw_path else {
                continue;
            };
            let clean = raw
                .trim_start_matches("~/")
                .trim_start_matches('~')
                .trim_start_matches("./");
            let nm_path = format!("/node_modules/{clean}");
            if let Some(css) = node_modules.get(&nm_path) {
                chunks.push(css.clone());
                continue;
            }
            let ws_path = format!("/{clean}");
            if has_ext_ci(&ws_path, "css")
                && !compiled_styles.contains_key(&ws_path)
                && let Some(css) = files.get(&ws_path)
            {
                chunks.push(css.clone());
            }
        }
    }
    for css in compiled_styles.values() {
        if !css.is_empty() {
            chunks.push(css.clone());
        }
    }
    chunks.join("\n")
}
