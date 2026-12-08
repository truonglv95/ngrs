//! Native Rust Angular Component & Template Linter (`ngrs lint`).
//!
//! Runs directly on `NgCompiler` + `r3_ast` + TypeScript AST in a single pass with zero JS parser
//! overhead, checking both `@angular-eslint` TypeScript component rules, `@angular-eslint/template`
//! Best Practices & Accessibility (A11y) rules, and Angular Extended Template Diagnostics (`NG81xx`),
//! with safe non-overlapping `--fix` auto-repairs.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::{Element, Node, Template};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tsrs_ast::{
    Kind, SourceFile, is_array_literal_expression, is_call_expression, is_identifier,
    is_method_declaration, is_property_declaration,
};
use tsrs_core::P;

use crate::core::{CompiledClassMetadata, NgCompiler, NgCompilerHost};
use crate::diagnostics::{NgDiagnostic, NgDiagnosticCategory};
use crate::file_system::{FileSystem, OsFileSystem};
use crate::lsp::overlay_fs::offset_to_lsp_position;
use crate::lsp::refactorings::ensure_core_named_import;
use crate::lsp::utils::{collect_classes_in_sf, find_tightest_node, is_typescript_file};
use crate::metadata::is_external_resource;
use crate::perform_compile::read_configuration_with_fs;
use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use crate::typecheck::api::OptimizeFor;
use crate::util::node_start;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSeverity {
    Off,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintDiagnostic {
    pub file: String,
    /// 1-based line number.
    pub line: u32,
    /// 1-based column number.
    pub column: u32,
    pub severity: RuleSeverity,
    pub rule: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixable: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct LintOptions {
    pub workspace_root: PathBuf,
    pub project_tsconfig: Option<PathBuf>,
    pub fix: bool,
    pub max_warnings: Option<usize>,
    pub format: String,
    pub rule_overrides: HashMap<String, RuleSeverity>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintReport {
    pub diagnostics: Vec<LintDiagnostic>,
    pub error_count: usize,
    pub warning_count: usize,
    pub fixed_files: Vec<String>,
    pub checked_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintTextEdit {
    pub file: String,
    pub start: usize,
    pub end: usize,
    pub replacement: String,
    pub rule: String,
    pub diag_line: u32,
}

type RawByteFix = LintTextEdit;

#[derive(Debug, Clone, Default)]
pub struct LspLintOutcome {
    pub diagnostics: Vec<LintDiagnostic>,
    pub fixes: Vec<LintTextEdit>,
}

const NATIVE_DOM_EVENTS: &[&str] = &[
    "abort", "blur", "cancel", "change", "click", "close", "contextmenu", "copy", "cut",
    "dblclick", "drag", "dragend", "dragenter", "dragleave", "dragover", "dragstart", "drop",
    "error", "focus", "focusin", "focusout", "input", "invalid", "keydown", "keypress", "keyup",
    "load", "mousedown", "mouseenter", "mouseleave", "mousemove", "mouseout", "mouseover",
    "mouseup", "paste", "pointerdown", "pointermove", "pointerup", "reset", "resize", "scroll",
    "search", "select", "submit", "toggle", "touchcancel", "touchend", "touchmove", "touchstart",
    "wheel",
];

const DIRECTIVE_LIFECYCLE_HOOKS: &[&str] = &[
    "ngOnChanges",
    "ngOnInit",
    "ngDoCheck",
    "ngAfterContentInit",
    "ngAfterContentChecked",
    "ngAfterViewInit",
    "ngAfterViewChecked",
    "ngOnDestroy",
];

const NON_INTERACTIVE_HTML_TAGS: &[&str] = &[
    "div", "span", "p", "section", "article", "header", "footer", "main", "aside", "nav", "li",
    "ul", "ol", "td", "tr", "img",
];

pub fn normalize_lint_rule_name(rule: &str) -> &str {
    let trimmed = rule.trim();
    let short = trimmed.strip_prefix("@angular-eslint/").unwrap_or(trimmed);
    match short {
        "no-unused-standalone-imports" => "unused-standalone-imports",
        other => other,
    }
}

fn default_rule_severity(rule: &str) -> RuleSeverity {
    match normalize_lint_rule_name(rule) {
        "prefer-on-push-component-change-detection" => RuleSeverity::Warn,
        "prefer-standalone" => RuleSeverity::Warn,
        "contextual-lifecycle" => RuleSeverity::Error,
        "no-output-native" => RuleSeverity::Error,
        "no-empty-lifecycle-method" => RuleSeverity::Warn,
        "template/prefer-control-flow" => RuleSeverity::Warn,
        "template/prefer-self-closing-tags" => RuleSeverity::Warn,
        "template/no-negated-async" => RuleSeverity::Warn,
        "template/alt-text" => RuleSeverity::Error,
        "template/elements-content" => RuleSeverity::Error,
        "template/click-events-have-key-events" => RuleSeverity::Warn,
        "template/label-has-associated-control" => RuleSeverity::Warn,
        "unused-standalone-imports" => RuleSeverity::Warn,
        _ => RuleSeverity::Warn,
    }
}

fn effective_severity(rule: &str, overrides: &HashMap<String, RuleSeverity>) -> RuleSeverity {
    let short = normalize_lint_rule_name(rule);
    let prefixed = format!("@angular-eslint/{short}");
    overrides
        .get(rule)
        .or_else(|| overrides.get(short))
        .or_else(|| overrides.get(&prefixed))
        .or_else(|| {
            (short == "unused-standalone-imports").then(|| {
                overrides
                    .get("no-unused-standalone-imports")
                    .or_else(|| overrides.get("@angular-eslint/no-unused-standalone-imports"))
            })?
        })
        .copied()
        .unwrap_or_else(|| default_rule_severity(short))
}

#[derive(Debug, Default)]
struct SuppressionMap {
    /// Rules disabled per 1-based line (`"*"` means all rules disabled on that line).
    line_rules: HashMap<u32, HashSet<String>>,
    /// Range suppressions `(start_line, end_line_inclusive, rule_or_star)` from block `eslint-disable`.
    ranges: Vec<(u32, u32, String)>,
}

impl SuppressionMap {
    fn from_source(text: &str) -> Self {
        let mut line_rules: HashMap<u32, HashSet<String>> = HashMap::new();
        let mut open_all_start: Option<u32> = None;
        let mut open_rule_starts: HashMap<String, u32> = HashMap::new();
        let mut ranges: Vec<(u32, u32, String)> = Vec::new();

        let bytes = text.as_bytes();
        let mut idx = 0usize;
        let mut cur_line = 1u32;

        while idx < bytes.len() {
            let b = bytes[idx];
            if b == b'\n' {
                cur_line += 1;
                idx += 1;
                continue;
            }
            // HTML comment `<!-- ... -->`
            if idx + 4 <= bytes.len() && &bytes[idx..idx + 4] == b"<!--" {
                let start_line = cur_line;
                idx += 4;
                let body_start = idx;
                let mut body_end = bytes.len();
                while idx < bytes.len() {
                    if bytes[idx] == b'\n' {
                        cur_line += 1;
                    }
                    if idx + 3 <= bytes.len() && &bytes[idx..idx + 3] == b"-->" {
                        body_end = idx;
                        idx += 3;
                        break;
                    }
                    idx += 1;
                }
                let end_line = cur_line;
                if let Some(body) = text.get(body_start..body_end) {
                    Self::apply_comment_directive(
                        body,
                        start_line,
                        end_line,
                        &mut line_rules,
                        &mut open_all_start,
                        &mut open_rule_starts,
                        &mut ranges,
                    );
                }
                continue;
            }
            // Single-line JS/TS comment `// ...`
            if idx + 2 <= bytes.len() && &bytes[idx..idx + 2] == b"//" {
                let start_line = cur_line;
                idx += 2;
                let body_start = idx;
                while idx < bytes.len() && bytes[idx] != b'\n' {
                    idx += 1;
                }
                if let Some(body) = text.get(body_start..idx) {
                    Self::apply_comment_directive(
                        body,
                        start_line,
                        start_line,
                        &mut line_rules,
                        &mut open_all_start,
                        &mut open_rule_starts,
                        &mut ranges,
                    );
                }
                continue;
            }
            // Block JS/TS comment `/* ... */`
            if idx + 2 <= bytes.len() && &bytes[idx..idx + 2] == b"/*" {
                let start_line = cur_line;
                idx += 2;
                let body_start = idx;
                let mut body_end = bytes.len();
                while idx < bytes.len() {
                    if bytes[idx] == b'\n' {
                        cur_line += 1;
                    }
                    if idx + 2 <= bytes.len() && &bytes[idx..idx + 2] == b"*/" {
                        body_end = idx;
                        idx += 2;
                        break;
                    }
                    idx += 1;
                }
                let end_line = cur_line;
                if let Some(body) = text.get(body_start..body_end) {
                    Self::apply_comment_directive(
                        body,
                        start_line,
                        end_line,
                        &mut line_rules,
                        &mut open_all_start,
                        &mut open_rule_starts,
                        &mut ranges,
                    );
                }
                continue;
            }
            idx += 1;
        }

        let total_lines = cur_line;
        if let Some(s) = open_all_start {
            ranges.push((s, total_lines, "*".to_owned()));
        }
        for (r, s) in open_rule_starts {
            ranges.push((s, total_lines, r));
        }

        Self { line_rules, ranges }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_comment_directive(
        raw_body: &str,
        start_line: u32,
        end_line: u32,
        line_rules: &mut HashMap<u32, HashSet<String>>,
        open_all_start: &mut Option<u32>,
        open_rule_starts: &mut HashMap<String, u32>,
        ranges: &mut Vec<(u32, u32, String)>,
    ) {
        let trimmed = raw_body.trim().trim_start_matches('*').trim();
        let (kind, rest) = if let Some(r) = trimmed
            .strip_prefix("eslint-disable-next-line")
            .or_else(|| trimmed.strip_prefix("ngrs-disable-next-line"))
        {
            ("next-line", r)
        } else if let Some(r) = trimmed
            .strip_prefix("eslint-disable-line")
            .or_else(|| trimmed.strip_prefix("ngrs-disable-line"))
        {
            ("line", r)
        } else if let Some(r) = trimmed
            .strip_prefix("eslint-enable")
            .or_else(|| trimmed.strip_prefix("ngrs-enable"))
        {
            ("enable", r)
        } else if let Some(r) = trimmed
            .strip_prefix("eslint-disable")
            .or_else(|| trimmed.strip_prefix("ngrs-disable"))
        {
            ("disable", r)
        } else {
            return;
        };

        // Must be end-of-comment or followed by whitespace/comma/`--`
        if !rest.is_empty()
            && !rest.starts_with(char::is_whitespace)
            && !rest.starts_with(',')
            && !rest.starts_with("--")
        {
            return;
        }

        let before_reason = rest.split("--").next().unwrap_or("");
        let parsed_rules: Vec<String> = before_reason
            .split([',', ' ', '\t', '\r', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| normalize_lint_rule_name(s).to_owned())
            .collect();

        match kind {
            "next-line" => {
                let entry = line_rules.entry(end_line + 1).or_default();
                if parsed_rules.is_empty() {
                    entry.insert("*".to_owned());
                } else {
                    entry.extend(parsed_rules);
                }
            }
            "line" => {
                let entry = line_rules.entry(start_line).or_default();
                if parsed_rules.is_empty() {
                    entry.insert("*".to_owned());
                } else {
                    entry.extend(parsed_rules);
                }
            }
            "disable" => {
                if parsed_rules.is_empty() {
                    if open_all_start.is_none() {
                        *open_all_start = Some(start_line);
                    }
                } else {
                    for r in parsed_rules {
                        open_rule_starts.entry(r).or_insert(start_line);
                    }
                }
            }
            "enable" => {
                if parsed_rules.is_empty() {
                    if let Some(s) = open_all_start.take() {
                        ranges.push((s, end_line, "*".to_owned()));
                    }
                    for (r, s) in open_rule_starts.drain() {
                        ranges.push((s, end_line, r));
                    }
                } else {
                    for r in parsed_rules {
                        if let Some(s) = open_rule_starts.remove(&r) {
                            ranges.push((s, end_line, r));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn is_suppressed(&self, line: u32, rule: &str) -> bool {
        let norm = normalize_lint_rule_name(rule);
        if let Some(set) = self.line_rules.get(&line)
            && (set.contains("*") || set.contains(norm))
        {
            return true;
        }
        for (start, end, r) in &self.ranges {
            if line >= *start && line <= *end && (r == "*" || r == norm) {
                return true;
            }
        }
        false
    }
}

fn strip_jsonc_comments_and_trailing_commas(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let mut in_str = false;
    let mut esc = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            out.push(b as char);
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if i + 2 <= bytes.len() && &bytes[i..i + 2] == b"//" {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 2 <= bytes.len() && &bytes[i..i + 2] == b"/*" {
            i += 2;
            while i + 2 <= bytes.len() && &bytes[i..i + 2] != b"*/" {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        out.push(b as char);
        i += 1;
    }

    // Remove trailing commas before `}` or `]` outside strings.
    let clean_bytes = out.as_bytes();
    let mut final_out = String::with_capacity(out.len());
    let mut j = 0usize;
    in_str = false;
    esc = false;
    while j < clean_bytes.len() {
        let b = clean_bytes[j];
        if in_str {
            final_out.push(b as char);
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            j += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            final_out.push('"');
            j += 1;
            continue;
        }
        if b == b',' {
            let mut k = j + 1;
            while k < clean_bytes.len() && clean_bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < clean_bytes.len() && matches!(clean_bytes[k], b'}' | b']') {
                j += 1;
                continue;
            }
        }
        final_out.push(b as char);
        j += 1;
    }
    final_out
}

fn parse_json_severity(val: &serde_json::Value) -> Option<RuleSeverity> {
    match val {
        serde_json::Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "off" | "0" => Some(RuleSeverity::Off),
            "warn" | "warning" | "1" => Some(RuleSeverity::Warn),
            "error" | "2" => Some(RuleSeverity::Error),
            _ => None,
        },
        serde_json::Value::Number(n) => match n.as_i64() {
            Some(0) => Some(RuleSeverity::Off),
            Some(1) => Some(RuleSeverity::Warn),
            Some(2) => Some(RuleSeverity::Error),
            _ => None,
        },
        serde_json::Value::Array(arr) => arr.first().and_then(parse_json_severity),
        _ => None,
    }
}

fn extract_rules_from_eslint_json_value(
    val: &serde_json::Value,
    target: &mut HashMap<String, RuleSeverity>,
) {
    if let Some(rules_obj) = val.get("rules").and_then(serde_json::Value::as_object) {
        for (k, v) in rules_obj {
            if let Some(sev) = parse_json_severity(v) {
                let norm = normalize_lint_rule_name(k).to_owned();
                target.insert(norm.clone(), sev);
                target.insert(format!("@angular-eslint/{norm}"), sev);
            }
        }
    }
    if let Some(overrides) = val.get("overrides").and_then(serde_json::Value::as_array) {
        for item in overrides {
            extract_rules_from_eslint_json_value(item, target);
        }
    }
}

fn extract_rules_from_eslint_js_text(text: &str, target: &mut HashMap<String, RuleSeverity>) {
    let stripped = strip_jsonc_comments_and_trailing_commas(text);
    let marker = "@angular-eslint/";
    let mut search_from = 0usize;
    while let Some(rel_idx) = stripped[search_from..].find(marker) {
        let abs_idx = search_from + rel_idx;
        let after_prefix = &stripped[abs_idx + marker.len()..];
        let rule_len = after_prefix
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'/'))
            .count();
        if rule_len == 0 {
            search_from = abs_idx + marker.len();
            continue;
        }
        let raw_rule = &after_prefix[..rule_len];
        let mut tail = &after_prefix[rule_len..];
        // Skip closing quote around key + whitespace + `:`
        tail = tail.trim_start_matches(['\'', '"', '`']);
        tail = tail.trim_start();
        if let Some(after_colon) = tail.strip_prefix(':') {
            let mut v_str = after_colon.trim_start();
            if let Some(after_bracket) = v_str.strip_prefix('[') {
                v_str = after_bracket.trim_start();
            }
            let sev = if v_str.starts_with("'off'")
                || v_str.starts_with("\"off\"")
                || v_str.starts_with('0')
            {
                Some(RuleSeverity::Off)
            } else if v_str.starts_with("'warn'")
                || v_str.starts_with("\"warn\"")
                || v_str.starts_with('1')
            {
                Some(RuleSeverity::Warn)
            } else if v_str.starts_with("'error'")
                || v_str.starts_with("\"error\"")
                || v_str.starts_with('2')
            {
                Some(RuleSeverity::Error)
            } else {
                None
            };
            if let Some(s) = sev {
                let norm = normalize_lint_rule_name(raw_rule).to_owned();
                target.insert(norm.clone(), s);
                target.insert(format!("@angular-eslint/{norm}"), s);
            }
        }
        search_from = abs_idx + marker.len() + rule_len;
    }
}

/// Discovers `@angular-eslint/*` rule severities from workspace/project ESLint configs
/// (`package.json#eslintConfig`, `.eslintrc.json`, `.eslintrc`, `eslint.config.{mjs,js,cjs,ts}`).
pub fn discover_eslint_rule_overrides(
    workspace_root: &Path,
    project_dir: Option<&Path>,
) -> HashMap<String, RuleSeverity> {
    let mut dirs = vec![workspace_root.to_path_buf()];
    if let Some(pdir) = project_dir {
        if let Ok(rel) = pdir.strip_prefix(workspace_root) {
            let mut cur = workspace_root.to_path_buf();
            for comp in rel.components() {
                cur.push(comp);
                if cur != workspace_root {
                    dirs.push(cur.clone());
                }
            }
        } else if pdir != workspace_root {
            dirs.push(pdir.to_path_buf());
        }
    }

    let mut discovered = HashMap::new();
    for dir in dirs {
        let pkg_json = dir.join("package.json");
        if pkg_json.is_file()
            && let Ok(txt) = std::fs::read_to_string(&pkg_json)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt)
            && let Some(eslint_cfg) = val.get("eslintConfig")
        {
            extract_rules_from_eslint_json_value(eslint_cfg, &mut discovered);
        }

        for json_name in [".eslintrc", ".eslintrc.json"] {
            let p = dir.join(json_name);
            if p.is_file()
                && let Ok(txt) = std::fs::read_to_string(&p)
            {
                let clean = strip_jsonc_comments_and_trailing_commas(&txt);
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&clean) {
                    extract_rules_from_eslint_json_value(&val, &mut discovered);
                }
            }
        }

        for js_name in [
            ".eslintrc.js",
            ".eslintrc.cjs",
            "eslint.config.js",
            "eslint.config.mjs",
            "eslint.config.cjs",
            "eslint.config.ts",
            "eslint.config.mts",
        ] {
            let p = dir.join(js_name);
            if p.is_file()
                && let Ok(txt) = std::fs::read_to_string(&p)
            {
                extract_rules_from_eslint_js_text(&txt, &mut discovered);
            }
        }
    }
    discovered
}

pub fn discover_tsconfigs(workspace_root: &Path, explicit: Option<&Path>) -> Vec<PathBuf> {
    if let Some(exp) = explicit {
        let resolved = if exp.is_absolute() {
            exp.to_path_buf()
        } else {
            workspace_root.join(exp)
        };
        if resolved.exists() {
            return vec![resolved];
        }
    }

    let mut found = Vec::new();
    for candidate in ["tsconfig.app.json", "tsconfig.lib.json", "tsconfig.json"] {
        let p = workspace_root.join(candidate);
        if p.is_file() {
            found.push(p);
            break;
        }
    }

    // Also scan immediate workspace subprojects (`projects/*`, `apps/*`, `libs/*`, `packages/*`)
    if found.is_empty() || workspace_root.join("nx.json").is_file() || workspace_root.join("angular.json").is_file() {
        for container in ["projects", "apps", "libs"] {
            let dir = workspace_root.join(container);
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for ent in entries.flatten() {
                    let sub = ent.path();
                    if sub.is_dir() {
                        for name in ["tsconfig.app.json", "tsconfig.lib.json", "tsconfig.json"] {
                            let c = sub.join(name);
                            if c.is_file() {
                                if !found.contains(&c) {
                                    found.push(c);
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    found
}

fn count_identifier_occurrences(text: &str, ident: &str) -> usize {
    if ident.is_empty() {
        return 0;
    }
    let bytes = text.as_bytes();
    let mut count = 0usize;
    let mut from = 0usize;
    while let Some(rel) = text[from..].find(ident) {
        let start = from + rel;
        let end = start + ident.len();
        let prev_ok = start == 0
            || !bytes[start - 1].is_ascii_alphanumeric()
                && bytes[start - 1] != b'_'
                && bytes[start - 1] != b'$';
        let next_ok = end >= bytes.len()
            || !bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_' && bytes[end] != b'$';
        if prev_ok && next_ok {
            count += 1;
        }
        from = end;
    }
    count
}

fn collect_unused_es_import_fixes(
    sf: P<SourceFile>,
    file_path: &str,
    doc_text: &str,
    removed_idents: &HashMap<String, u32>,
    fixes: &mut Vec<RawByteFix>,
) {
    let eligible: HashMap<&str, u32> = removed_idents
        .iter()
        .filter(|(name, _)| count_identifier_occurrences(doc_text, name) <= 2)
        .map(|(k, &line)| (k.as_str(), line))
        .collect();
    if eligible.is_empty() {
        return;
    }

    for &stmt in sf.statements().nodes() {
        if stmt.kind() != Kind::ImportDeclaration {
            continue;
        }
        let imp = stmt.as_import_declaration();
        let Some(clause_node) = imp.import_clause else {
            continue;
        };
        let clause = clause_node.as_import_clause();
        if clause.phase_modifier.get() != Kind::Unknown || clause.name.is_some() {
            continue;
        }
        let Some(named) = clause.named_bindings else {
            continue;
        };
        if named.kind() != Kind::NamedImports {
            continue;
        }

        let elems = named.as_named_imports().elements.nodes();
        let mut kept_texts = Vec::new();
        let mut matched_line: Option<u32> = None;
        for &spec in elems {
            let local_name = spec.name().map_or("", |n| n.text());
            if let Some(&diag_line) = eligible.get(local_name) {
                matched_line.get_or_insert(diag_line);
            } else if let (Some(s), Some(e)) =
                (node_start(spec, Some(sf)), spec.end().source_offset())
                && let Some(slice) = doc_text.get(s as usize..e as usize)
            {
                kept_texts.push(slice.trim());
            }
        }

        let Some(diag_line) = matched_line else {
            continue;
        };

        if kept_texts.is_empty() {
            if let (Some(s), Some(e)) = (node_start(stmt, Some(sf)), stmt.end().source_offset()) {
                let start = s as usize;
                let mut end = e as usize;
                let bytes = doc_text.as_bytes();
                if bytes.get(end) == Some(&b'\r') {
                    end += 1;
                }
                if bytes.get(end) == Some(&b'\n') {
                    end += 1;
                }
                fixes.push(RawByteFix {
                    file: file_path.to_owned(),
                    start,
                    end,
                    replacement: String::new(),
                    rule: "@angular-eslint/unused-standalone-imports".to_owned(),
                    diag_line,
                });
            }
        } else if let (Some(s), Some(e)) =
            (node_start(named, Some(sf)), named.end().source_offset())
        {
            fixes.push(RawByteFix {
                file: file_path.to_owned(),
                start: s as usize,
                end: e as usize,
                replacement: format!("{{ {} }}", kept_texts.join(", ")),
                rule: "@angular-eslint/unused-standalone-imports".to_owned(),
                diag_line,
            });
        }
    }
}

/// Runs the native Rust Angular linter across the workspace/project.
pub fn lint_project(opts: &LintOptions) -> LintReport {
    let tsconfigs = discover_tsconfigs(&opts.workspace_root, opts.project_tsconfig.as_deref());
    let fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());

    let mut diagnostics = Vec::new();
    let mut pending_fixes: Vec<RawByteFix> = Vec::new();
    let mut checked_files_set = std::collections::HashSet::new();
    let mut suppression_cache: HashMap<String, SuppressionMap> = HashMap::new();

    for tsconfig in tsconfigs {
        let tsconfig_str = tsconfig.to_string_lossy().replace('\\', "/");
        let parsed = read_configuration_with_fs(&tsconfig_str, None, None, &fs);
        if !parsed.errors.is_empty() {
            continue;
        }

        // Merge workspace/project ESLint config rules beneath explicit `opts.rule_overrides`.
        let mut merged_overrides =
            discover_eslint_rule_overrides(&opts.workspace_root, tsconfig.parent());
        for (k, v) in &opts.rule_overrides {
            merged_overrides.insert(k.clone(), *v);
        }
        let mut effective_opts = opts.clone();
        effective_opts.rule_overrides = merged_overrides;

        let mut ng_opts = parsed.ng_options.clone();
        ng_opts.enable_template_type_checker = true;
        ng_opts.use_poisoned_data = true;

        let host = NgCompilerHost::wrap(fs.clone(), parsed.root_names.clone(), &ng_opts);
        let mut compiler = NgCompiler::from_host(&host, ng_opts);
        compiler.set_one_shot_mode(false);

        let prog = compiler.get_current_program();
        let source_files: Vec<P<SourceFile>> = prog
            .get_source_files()
            .iter()
            .copied()
            .filter(|sf| {
                let name = sf.file_name();
                is_typescript_file(name)
                    && !name.contains("/node_modules/")
                    && !name.ends_with(".spec.ts")
                    && !name.ends_with(".test.ts")
            })
            .collect();

        let unvisited_sfs: Vec<P<SourceFile>> = source_files
            .into_iter()
            .filter(|sf| checked_files_set.insert(sf.file_name().to_owned()))
            .collect();

        // Phase A: Extract whole-program template diagnostics (batching TCB + CheckerPool across
        // Rayon cores once!) and directive template ASTs before parallel rule evaluation.
        let mut file_bundles: Vec<FileLintBundle> = Vec::with_capacity(unvisited_sfs.len());
        for sf in unvisited_sfs {
            let file_path = sf.file_name().to_owned();
            let ng_diags =
                compiler.get_diagnostics_for_file_with_mode(&file_path, OptimizeFor::WholeProgram);
            let raw_classes = collect_classes_in_sf(sf);
            let mut classes = Vec::with_capacity(raw_classes.len());
            for cls in raw_classes {
                let preloaded_tpl = if matches!(
                    compiler.get_meta(&cls),
                    Some(CompiledClassMetadata::Directive(_))
                ) {
                    compiler
                        .get_directive_resources(&cls)
                        .and_then(|res| res.template)
                        .and_then(|tpl_decl| {
                            let ext_path = if is_external_resource(&tpl_decl) {
                                Some(tpl_decl.path.as_ref()?.as_str().to_owned())
                            } else {
                                None
                            };
                            let nodes = compiler
                                .get_template_type_checker()
                                .get_template(&cls, OptimizeFor::WholeProgram)?;
                            Some((ext_path, nodes))
                        })
                } else {
                    None
                };
                classes.push((cls, preloaded_tpl));
            }
            file_bundles.push(FileLintBundle {
                sf,
                file_path,
                ng_diags,
                classes,
            });
        }

        // Phase B: Run TS AST rules, SuppressionMap parsing, NG81xx mapping/fixes, and HTML r3_ast
        // template rules in parallel across all CPU cores on `crate::worker_pool()`.
        let per_file_outcomes: Vec<FileLintOutcome> = crate::worker_pool().install(|| {
            file_bundles
                .par_iter()
                .map(|bundle| {
                    tsrs_ast::use_id_blocks();
                    lint_single_file_bundle(bundle, &effective_opts)
                })
                .collect()
        });

        for outcome in per_file_outcomes {
            diagnostics.extend(outcome.diagnostics);
            pending_fixes.extend(outcome.fixes);
            checked_files_set.extend(outcome.extra_checked_files);
            for (k, v) in outcome.suppressions {
                suppression_cache.entry(k).or_insert(v);
            }
        }
    }

    // Filter diagnostics & fixes through inline `eslint-disable` / `ngrs-disable` comments.
    diagnostics.retain(|d| {
        let sup = suppression_cache.entry(d.file.clone()).or_insert_with(|| {
            let txt = std::fs::read_to_string(&d.file).unwrap_or_default();
            SuppressionMap::from_source(&txt)
        });
        !sup.is_suppressed(d.line, &d.rule)
    });
    pending_fixes.retain(|f| {
        let sup = suppression_cache.entry(f.file.clone()).or_insert_with(|| {
            let txt = std::fs::read_to_string(&f.file).unwrap_or_default();
            SuppressionMap::from_source(&txt)
        });
        !sup.is_suppressed(f.diag_line, &f.rule)
    });

    let mut fixed_files = Vec::new();
    if opts.fix && !pending_fixes.is_empty() {
        fixed_files = apply_non_overlapping_fixes(&pending_fixes);
        // Re-run lint without fixes so reported diagnostics reflect post-fix state!
        let mut verify_opts = opts.clone();
        verify_opts.fix = false;
        let mut post = lint_project(&verify_opts);
        post.fixed_files = fixed_files;
        return post;
    }

    diagnostics.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then(a.line.cmp(&b.line))
            .then(a.column.cmp(&b.column))
    });

    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == RuleSeverity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == RuleSeverity::Warn)
        .count();

    LintReport {
        diagnostics,
        error_count,
        warning_count,
        fixed_files,
        checked_files: checked_files_set.len(),
    }
}

struct FileLintBundle {
    sf: P<SourceFile>,
    file_path: String,
    ng_diags: Vec<NgDiagnostic>,
    classes: Vec<(ClassDeclaration, Option<(Option<String>, Arc<[Node]>)>)>,
}

struct FileLintOutcome {
    diagnostics: Vec<LintDiagnostic>,
    fixes: Vec<RawByteFix>,
    extra_checked_files: HashSet<String>,
    suppressions: HashMap<String, SuppressionMap>,
}

fn lint_single_file_bundle(bundle: &FileLintBundle, effective_opts: &LintOptions) -> FileLintOutcome {
    let sf = bundle.sf;
    let file_path = &bundle.file_path;
    let sf_text = sf.text();
    let mut diagnostics = Vec::new();
    let mut pending_fixes = Vec::new();
    let mut extra_checked_files = HashSet::new();
    let mut suppression_cache: HashMap<String, SuppressionMap> = HashMap::new();
    suppression_cache.insert(file_path.clone(), SuppressionMap::from_source(sf_text));

    // 1. Check compiler extended template diagnostics (NG8113 unused standalone imports + extended warnings)
    let unused_sev =
        effective_severity("unused-standalone-imports", &effective_opts.rule_overrides);
    let mut unused_by_array: BTreeMap<
        (usize, usize),
        (tsrs_core::P<tsrs_ast::Node>, HashSet<String>, u32),
    > = BTreeMap::new();
    let mut removed_import_idents: HashMap<String, u32> = HashMap::new();

    for ng_diag in &bundle.ng_diags {
        let is_ng8113 = ng_diag.code == -998113 || ng_diag.code == 8113;
        if !is_ng8113 && ng_diag.category != NgDiagnosticCategory::Warning {
            continue;
        }
        if is_ng8113 && unused_sev == RuleSeverity::Off {
            continue;
        }

        let diag_file = ng_diag
            .file
            .map(|sf_d| sf_d.file_name().to_owned())
            .or_else(|| ng_diag.file_name.clone())
            .unwrap_or_else(|| file_path.clone());
        let text = if &diag_file == file_path {
            sf_text.to_owned()
        } else {
            std::fs::read_to_string(&diag_file).unwrap_or_else(|_| sf_text.to_owned())
        };
        let sup = suppression_cache
            .entry(diag_file.clone())
            .or_insert_with(|| SuppressionMap::from_source(&text));

        let start_off = ng_diag.start.unwrap_or(0) as usize;
        let pos = offset_to_lsp_position(&text, start_off);
        let line_1 = pos.0 + 1;

        let (rule_id, sev) = if is_ng8113 {
            (
                "@angular-eslint/unused-standalone-imports".to_owned(),
                unused_sev,
            )
        } else {
            let abs_code = ng_diag.code.unsigned_abs() % 10000;
            let mapped = match abs_code {
                8101 => "template/banana-in-box".to_owned(),
                8102 => "template/no-nullish-coalescing-not-nullable".to_owned(),
                8107 => "template/no-optional-chain-not-nullable".to_owned(),
                other => format!("angular-compiler/NG{other}"),
            };
            let s = effective_severity(&mapped, &effective_opts.rule_overrides);
            if s == RuleSeverity::Off {
                continue;
            }
            (
                if mapped.starts_with("template/") {
                    format!("@angular-eslint/{mapped}")
                } else {
                    mapped
                },
                s,
            )
        };

        if sup.is_suppressed(line_1, &rule_id) {
            continue;
        }

        let mut fixable = None;
        if is_ng8113
            && &diag_file == file_path
            && let Some(target_node) = find_tightest_node(sf, start_off as u32)
        {
            if is_array_literal_expression(target_node) {
                if let (Some(arr_s), Some(arr_e)) = (
                    node_start(target_node, Some(sf)),
                    target_node.end().source_offset(),
                ) {
                    fixable = Some(true);
                    if effective_opts.fix {
                        let entry = unused_by_array
                            .entry((arr_s as usize, arr_e as usize))
                            .or_insert_with(|| (target_node, HashSet::new(), line_1));
                        for &el in target_node.as_array_literal_expression().elements.nodes() {
                            if is_identifier(el)
                                && let Some(el_s) = node_start(el, Some(sf))
                            {
                                let el_line =
                                    offset_to_lsp_position(sf_text, el_s as usize).0 + 1;
                                if !sup.is_suppressed(el_line, &rule_id) {
                                    let ident = el.text().to_owned();
                                    removed_import_idents
                                        .entry(ident.clone())
                                        .or_insert(el_line);
                                    entry.1.insert(ident);
                                }
                            }
                        }
                    }
                }
            } else if is_identifier(target_node)
                && let Some(parent) = target_node.parent()
                && is_array_literal_expression(parent)
                && let (Some(arr_s), Some(arr_e)) =
                    (node_start(parent, Some(sf)), parent.end().source_offset())
            {
                fixable = Some(true);
                if effective_opts.fix {
                    let ident = target_node.text().to_owned();
                    removed_import_idents.entry(ident.clone()).or_insert(line_1);
                    unused_by_array
                        .entry((arr_s as usize, arr_e as usize))
                        .or_insert_with(|| (parent, HashSet::new(), line_1))
                        .1
                        .insert(ident);
                }
            }
        }

        diagnostics.push(LintDiagnostic {
            file: diag_file,
            line: line_1,
            column: pos.1 + 1,
            severity: sev,
            rule: rule_id,
            message: ng_diag.message_text.to_string(),
            fixable,
        });
    }

    if effective_opts.fix && !unused_by_array.is_empty() {
        for ((arr_s, arr_e), (arr_node, drop_names, first_line)) in unused_by_array {
            if drop_names.is_empty() {
                continue;
            }
            let elems = arr_node.as_array_literal_expression().elements.nodes();
            let kept: Vec<&str> = elems
                .iter()
                .copied()
                .filter(|&el| !(is_identifier(el) && drop_names.contains(el.text())))
                .filter_map(|el| {
                    let s = node_start(el, Some(sf))? as usize;
                    let e = el.end().source_offset()? as usize;
                    sf_text.get(s..e).map(str::trim)
                })
                .collect();
            pending_fixes.push(RawByteFix {
                file: file_path.clone(),
                start: arr_s,
                end: arr_e,
                replacement: format!("[{}]", kept.join(", ")),
                rule: "@angular-eslint/unused-standalone-imports".to_owned(),
                diag_line: first_line,
            });
        }
        collect_unused_es_import_fixes(
            sf,
            file_path,
            sf_text,
            &removed_import_idents,
            &mut pending_fixes,
        );
    }

    // 2. Check TypeScript classes & preloaded templates
    for (cls, preloaded_tpl) in &bundle.classes {
        lint_class_and_template(
            preloaded_tpl.as_ref(),
            sf,
            cls,
            effective_opts,
            None,
            &mut diagnostics,
            &mut pending_fixes,
            &mut extra_checked_files,
            &mut suppression_cache,
        );
    }

    FileLintOutcome {
        diagnostics,
        fixes: pending_fixes,
        extra_checked_files,
        suppressions: suppression_cache,
    }
}

/// Runs `@ngrs/lint` TypeScript & HTML Accessibility/Best-Practice rules in-memory against an
/// active [`NgCompiler`] + `OverlayFileSystem` buffer for real-time LSP diagnostics and Quick Fixes.
pub fn lint_compiler_for_lsp(
    compiler: &mut NgCompiler,
    read_text: &dyn Fn(&str) -> Option<String>,
    workspace_root: Option<&Path>,
    tsconfig_path: &Path,
    owner_ts_file: &str,
    rule_overrides: &HashMap<String, RuleSeverity>,
) -> LspLintOutcome {
    let norm_owner = owner_ts_file.replace('\\', "/");
    if norm_owner.contains("/node_modules/")
        || norm_owner.ends_with(".spec.ts")
        || norm_owner.ends_with(".test.ts")
    {
        return LspLintOutcome::default();
    }

    let prog = compiler.get_current_program();
    let Some(sf) = prog
        .get_source_file(&norm_owner)
        .or_else(|| prog.get_source_file(owner_ts_file))
    else {
        return LspLintOutcome::default();
    };

    let ws_root = workspace_root
        .map(Path::to_path_buf)
        .or_else(|| tsconfig_path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));

    let mut merged_overrides = discover_eslint_rule_overrides(&ws_root, tsconfig_path.parent());
    for (k, v) in rule_overrides {
        merged_overrides.insert(k.clone(), *v);
    }

    let opts = LintOptions {
        workspace_root: ws_root,
        project_tsconfig: Some(tsconfig_path.to_path_buf()),
        fix: true,
        max_warnings: None,
        format: "json".to_owned(),
        rule_overrides: merged_overrides,
    };

    let raw_classes = collect_classes_in_sf(sf);
    let mut classes = Vec::with_capacity(raw_classes.len());
    for cls in raw_classes {
        let preloaded_tpl = if matches!(
            compiler.get_meta(&cls),
            Some(CompiledClassMetadata::Directive(_))
        ) {
            compiler
                .get_directive_resources(&cls)
                .and_then(|res| res.template)
                .and_then(|tpl_decl| {
                    let ext_path = if is_external_resource(&tpl_decl) {
                        Some(tpl_decl.path.as_ref()?.as_str().to_owned())
                    } else {
                        None
                    };
                    let nodes = compiler
                        .get_template_type_checker()
                        .get_template(&cls, OptimizeFor::SingleFile)?;
                    Some((ext_path, nodes))
                })
        } else {
            None
        };
        classes.push((cls, preloaded_tpl));
    }

    let mut diagnostics = Vec::new();
    let mut fixes = Vec::new();
    let mut checked_files = HashSet::new();
    let mut suppression_cache: HashMap<String, SuppressionMap> = HashMap::new();
    suppression_cache.insert(
        sf.file_name().to_owned(),
        SuppressionMap::from_source(sf.text()),
    );

    for (cls, preloaded_tpl) in &classes {
        lint_class_and_template(
            preloaded_tpl.as_ref(),
            sf,
            cls,
            &opts,
            Some(read_text),
            &mut diagnostics,
            &mut fixes,
            &mut checked_files,
            &mut suppression_cache,
        );
    }

    diagnostics.retain(|d| {
        let sup = suppression_cache.entry(d.file.clone()).or_insert_with(|| {
            let txt = read_text(&d.file)
                .or_else(|| std::fs::read_to_string(&d.file).ok())
                .unwrap_or_default();
            SuppressionMap::from_source(&txt)
        });
        !sup.is_suppressed(d.line, &d.rule)
    });
    fixes.retain(|f| {
        let sup = suppression_cache.entry(f.file.clone()).or_insert_with(|| {
            let txt = read_text(&f.file)
                .or_else(|| std::fs::read_to_string(&f.file).ok())
                .unwrap_or_default();
            SuppressionMap::from_source(&txt)
        });
        !sup.is_suppressed(f.diag_line, &f.rule)
    });

    LspLintOutcome { diagnostics, fixes }
}

#[allow(clippy::too_many_arguments)]
fn lint_class_and_template(
    preloaded_tpl: Option<&(Option<String>, Arc<[Node]>)>,
    sf: P<SourceFile>,
    cls: &ClassDeclaration,
    opts: &LintOptions,
    overlay_reader: Option<&dyn Fn(&str) -> Option<String>>,
    diagnostics: &mut Vec<LintDiagnostic>,
    fixes: &mut Vec<RawByteFix>,
    checked_files: &mut std::collections::HashSet<String>,
    suppression_cache: &mut HashMap<String, SuppressionMap>,
) {
    let reflector = TypeScriptReflectionHost::syntactic();
    let file_path = sf.file_name().to_owned();
    let src = sf.text();
    let decs = reflector
        .get_decorators_of_declaration(cls.node)
        .unwrap_or_default();

    let comp_dec = decs.iter().find(|d| d.name == "Component");
    let dir_dec = decs.iter().find(|d| d.name == "Directive");
    let pipe_dec = decs.iter().find(|d| d.name == "Pipe");
    let inj_dec = decs.iter().find(|d| d.name == "Injectable");
    let is_directive_or_component = comp_dec.is_some() || dir_dec.is_some();

    // Rule 1: `prefer-on-push-component-change-detection`
    let on_push_sev = effective_severity(
        "prefer-on-push-component-change-detection",
        &opts.rule_overrides,
    );
    if on_push_sev != RuleSeverity::Off
        && let Some(cdec) = comp_dec
        && let Some(args) = &cdec.args
        && let Some(&meta_obj) = args.first()
        && meta_obj.kind() == Kind::ObjectLiteralExpression
    {
        let mut has_on_push = false;
        let mut has_cd_prop = false;
        for &prop in meta_obj.properties() {
            if prop.kind() == Kind::PropertyAssignment
                && prop.name().map(|n| n.text()) == Some("changeDetection")
            {
                has_cd_prop = true;
                if let Some(init) = prop.initializer()
                    && let (Some(s), Some(e)) = (node_start(init, Some(sf)), init.end().source_offset())
                {
                    let val_txt = src.get(s as usize..e as usize).unwrap_or("");
                    if val_txt.contains("OnPush") {
                        has_on_push = true;
                    }
                }
            }
        }
        if !has_on_push {
            let off = node_start(cls.node, Some(sf)).unwrap_or(0) as usize;
            let pos = offset_to_lsp_position(src, off);
            let diag_line = pos.0 + 1;
            let can_autofix = !has_cd_prop;
            if opts.fix
                && can_autofix
                && let Some(obj_end) = meta_obj.end().source_offset()
                && let Some(close_brace) = src[..obj_end as usize].rfind('}')
            {
                let props = meta_obj.properties();
                let needs_comma = !props.is_empty() && {
                    let before = src[..close_brace].trim_end();
                    !before.ends_with(',') && !before.ends_with('{')
                };
                let insert_txt = if needs_comma {
                    ", changeDetection: ChangeDetectionStrategy.OnPush "
                } else {
                    " changeDetection: ChangeDetectionStrategy.OnPush "
                };
                fixes.push(RawByteFix {
                    file: file_path.clone(),
                    start: close_brace,
                    end: close_brace,
                    replacement: insert_txt.to_owned(),
                    rule: "@angular-eslint/prefer-on-push-component-change-detection".to_owned(),
                    diag_line,
                });
                if let Some((is, ie, itxt)) =
                    ensure_core_named_import(sf, &["ChangeDetectionStrategy"])
                {
                    fixes.push(RawByteFix {
                        file: file_path.clone(),
                        start: is,
                        end: ie,
                        replacement: itxt,
                        rule: "@angular-eslint/prefer-on-push-component-change-detection".to_owned(),
                        diag_line,
                    });
                }
            }
            diagnostics.push(LintDiagnostic {
                file: file_path.clone(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: on_push_sev,
                rule: "@angular-eslint/prefer-on-push-component-change-detection".to_owned(),
                message: format!(
                    "Component '{}' should use ChangeDetectionStrategy.OnPush.",
                    cls.name
                ),
                fixable: Some(can_autofix),
            });
        }
    }

    // Rule 2: `prefer-standalone`
    let standalone_sev = effective_severity("prefer-standalone", &opts.rule_overrides);
    if standalone_sev != RuleSeverity::Off {
        for ng_dec in [comp_dec, dir_dec, pipe_dec].into_iter().flatten() {
            if let Some(args) = &ng_dec.args
                && let Some(&meta_obj) = args.first()
                && meta_obj.kind() == Kind::ObjectLiteralExpression
            {
                for &prop in meta_obj.properties() {
                    if prop.kind() == Kind::PropertyAssignment
                        && prop.name().map(|n| n.text()) == Some("standalone")
                        && prop
                            .initializer()
                            .is_some_and(|i| i.kind() == Kind::FalseKeyword)
                    {
                        let off = node_start(prop, Some(sf)).unwrap_or(0) as usize;
                        let pos = offset_to_lsp_position(src, off);
                        diagnostics.push(LintDiagnostic {
                            file: file_path.clone(),
                            line: pos.0 + 1,
                            column: pos.1 + 1,
                            severity: standalone_sev,
                            rule: "@angular-eslint/prefer-standalone".to_owned(),
                            message: format!(
                                "'{}' sets `standalone: false`; prefer standalone Angular declarations.",
                                cls.name
                            ),
                            fixable: None,
                        });
                    }
                }
            }
        }
    }

    // Class member rules: `contextual-lifecycle`, `no-empty-lifecycle-method`, `no-output-native`
    let ctx_lifecycle_sev = effective_severity("contextual-lifecycle", &opts.rule_overrides);
    let empty_lifecycle_sev = effective_severity("no-empty-lifecycle-method", &opts.rule_overrides);
    let no_output_native_sev = effective_severity("no-output-native", &opts.rule_overrides);

    for &member in cls.node.members() {
        if is_method_declaration(member) {
            let Some(name_node) = member.name() else {
                continue;
            };
            let m_name = name_node.text();
            if DIRECTIVE_LIFECYCLE_HOOKS.contains(&m_name) {
                let allowed = if m_name == "ngOnDestroy" {
                    is_directive_or_component || pipe_dec.is_some() || inj_dec.is_some()
                } else {
                    is_directive_or_component
                };
                if !allowed && ctx_lifecycle_sev != RuleSeverity::Off {
                    let off = node_start(name_node, Some(sf)).unwrap_or(0) as usize;
                    let pos = offset_to_lsp_position(src, off);
                    diagnostics.push(LintDiagnostic {
                        file: file_path.clone(),
                        line: pos.0 + 1,
                        column: pos.1 + 1,
                        severity: ctx_lifecycle_sev,
                        rule: "@angular-eslint/contextual-lifecycle".to_owned(),
                        message: format!(
                            "Lifecycle hook '{m_name}' is never invoked by Angular on class '{}'.",
                            cls.name
                        ),
                        fixable: None,
                    });
                } else if empty_lifecycle_sev != RuleSeverity::Off
                    && let Some(body) = member.body()
                    && body.kind() == Kind::Block
                    && body.as_block().statements.nodes().is_empty()
                {
                    let m_start = node_start(member, Some(sf)).unwrap_or(0) as usize;
                    let m_end = member.end().source_offset().unwrap_or(0) as usize;
                    // Check there are no comments inside `{ ... }`
                    let b_start = node_start(body, Some(sf)).unwrap_or(0) as usize;
                    let b_end = body.end().source_offset().unwrap_or(0) as usize;
                    let body_inner = src
                        .get(b_start.saturating_add(1)..b_end.saturating_sub(1))
                        .unwrap_or("")
                        .trim();
                    if body_inner.is_empty() {
                        let pos = offset_to_lsp_position(src, m_start);
                        let diag_line = pos.0 + 1;
                        if opts.fix && m_end > m_start {
                            fixes.push(RawByteFix {
                                file: file_path.clone(),
                                start: m_start,
                                end: m_end,
                                replacement: String::new(),
                                rule: "@angular-eslint/no-empty-lifecycle-method".to_owned(),
                                diag_line,
                            });
                        }
                        diagnostics.push(LintDiagnostic {
                            file: file_path.clone(),
                            line: pos.0 + 1,
                            column: pos.1 + 1,
                            severity: empty_lifecycle_sev,
                            rule: "@angular-eslint/no-empty-lifecycle-method".to_owned(),
                            message: format!("Lifecycle method '{m_name}' should not be empty."),
                            fixable: Some(true),
                        });
                    }
                }
            }
        } else if is_property_declaration(member) && no_output_native_sev != RuleSeverity::Off {
            let Some(name_node) = member.name() else {
                continue;
            };
            let prop_name = name_node.text();
            let member_decs = reflector
                .get_decorators_of_declaration(member)
                .unwrap_or_default();
            let mut output_public_name: Option<String> = None;

            if let Some(out_dec) = member_decs.iter().find(|d| d.name == "Output") {
                let alias = out_dec
                    .args
                    .as_ref()
                    .and_then(|a| a.first())
                    .filter(|n| n.kind() == Kind::StringLiteral)
                    .map(|n| n.text().to_owned());
                output_public_name = Some(alias.unwrap_or_else(|| prop_name.to_owned()));
            } else if let Some(init) = member.initializer()
                && is_call_expression(init)
            {
                let callee = init.as_call_expression().expression;
                let s = node_start(callee, Some(sf)).unwrap_or(0) as usize;
                let e = callee.end().source_offset().unwrap_or(0) as usize;
                let callee_txt = src.get(s..e).unwrap_or("").trim();
                if callee_txt == "output" || callee_txt == "outputFromObservable" {
                    output_public_name = Some(prop_name.to_owned());
                }
            }

            if let Some(pub_name) = output_public_name
                && NATIVE_DOM_EVENTS.contains(&pub_name.as_str())
            {
                let off = node_start(name_node, Some(sf)).unwrap_or(0) as usize;
                let pos = offset_to_lsp_position(src, off);
                diagnostics.push(LintDiagnostic {
                    file: file_path.clone(),
                    line: pos.0 + 1,
                    column: pos.1 + 1,
                    severity: no_output_native_sev,
                    rule: "@angular-eslint/no-output-native".to_owned(),
                    message: format!(
                        "Output '{pub_name}' collides with standard native DOM event '{pub_name}'.",
                    ),
                    fixable: None,
                });
            }
        }
    }

    // 3. Template rules (inline + external `.html`)
    let Some((ext_tpl_path, nodes)) = preloaded_tpl else {
        return;
    };

    let (tpl_file, tpl_text) = if let Some(path_str) = ext_tpl_path {
        checked_files.insert(path_str.clone());
        let Some(txt) = overlay_reader
            .and_then(|r| r(path_str))
            .or_else(|| std::fs::read_to_string(path_str).ok())
        else {
            return;
        };
        suppression_cache
            .entry(path_str.clone())
            .or_insert_with(|| SuppressionMap::from_source(&txt));
        (path_str.clone(), txt)
    } else {
        (file_path.clone(), src.to_owned())
    };

    lint_template_nodes(nodes, &tpl_file, &tpl_text, opts, diagnostics, fixes);
}

fn lint_template_nodes(
    nodes: &[Node],
    tpl_file: &str,
    tpl_text: &str,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
    fixes: &mut Vec<RawByteFix>,
) {
    for node in nodes {
        match node {
            Node::Template(tpl) => {
                check_structural_control_flow(tpl, tpl_file, tpl_text, opts, diagnostics);
                for inp in &tpl.inputs {
                    check_expr_rules(&inp.value.ast, inp.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                }
                lint_template_nodes(&tpl.children, tpl_file, tpl_text, opts, diagnostics, fixes);
            }
            Node::Element(el) => {
                check_element_rules(el, tpl_file, tpl_text, opts, diagnostics, fixes);
                for inp in &el.inputs {
                    check_expr_rules(&inp.value.ast, inp.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                }
                for out in &el.outputs {
                    check_expr_rules(&out.handler.ast, out.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                }
                lint_template_nodes(&el.children, tpl_file, tpl_text, opts, diagnostics, fixes);
            }
            Node::BoundText(bt) => {
                check_expr_rules(&bt.value.ast, bt.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    if let Some(e) = &br.expression {
                        check_expr_rules(&e.ast, br.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                    }
                    lint_template_nodes(&br.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
            }
            Node::ForLoopBlock(fl) => {
                check_expr_rules(&fl.expression.ast, fl.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                lint_template_nodes(&fl.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                if let Some(emp) = &fl.empty {
                    lint_template_nodes(&emp.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
            }
            Node::SwitchBlock(sw) => {
                check_expr_rules(&sw.expression.ast, sw.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                for grp in &sw.groups {
                    lint_template_nodes(&grp.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
            }
            Node::DeferredBlock(def) => {
                lint_template_nodes(&def.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                if let Some(ph) = &def.placeholder {
                    lint_template_nodes(&ph.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
                if let Some(ld) = &def.loading {
                    lint_template_nodes(&ld.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
                if let Some(er) = &def.error {
                    lint_template_nodes(&er.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
            }
            _ => {}
        }
    }
}

fn check_structural_control_flow(
    tpl: &Template,
    tpl_file: &str,
    tpl_text: &str,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
) {
    let sev = effective_severity("template/prefer-control-flow", &opts.rule_overrides);
    if sev == RuleSeverity::Off {
        return;
    }
    for attr in &tpl.template_attrs {
        let name = attr.name();
        let replacement_hint = match name {
            "ngIf" => Some("@if"),
            "ngFor" | "ngForOf" => Some("@for"),
            "ngSwitchCase" | "ngSwitchDefault" => Some("@switch / @case"),
            _ => None,
        };
        if let Some(modern) = replacement_hint {
            let pos = offset_to_lsp_position(tpl_text, attr.source_span().start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: sev,
                rule: "@angular-eslint/template/prefer-control-flow".to_owned(),
                message: format!(
                    "Prefer built-in `{modern}` block syntax over legacy structural directive `*{name}` (run `ngrs migrate control-flow`)."
                ),
                fixable: None,
            });
            break;
        }
    }
}

fn check_element_rules(
    el: &Element,
    tpl_file: &str,
    tpl_text: &str,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
    fixes: &mut Vec<RawByteFix>,
) {
    let tag = el.name.as_str();
    let lower_tag = tag.to_ascii_lowercase();

    // 1. `template/prefer-self-closing-tags` on custom/component elements (`-` in tag name)
    let self_close_sev = effective_severity("template/prefer-self-closing-tags", &opts.rule_overrides);
    if self_close_sev != RuleSeverity::Off
        && tag.contains('-')
        && !el.is_void
        && !el.is_self_closing
        && el.children.is_empty()
        && let Some(end_span) = &el.end_source_span
    {
        let start_end = el.start_source_span.end.offset;
        let close_end = end_span.end.offset;
        if start_end > el.start_source_span.start.offset
            && close_end >= start_end
            && tpl_text.as_bytes().get(start_end - 1) == Some(&b'>')
        {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            let diag_line = pos.0 + 1;
            if opts.fix {
                let need_space = tpl_text
                    .as_bytes()
                    .get(start_end.saturating_sub(2))
                    .is_none_or(|b| !b.is_ascii_whitespace());
                let rep = if need_space { " />" } else { "/>" };
                fixes.push(RawByteFix {
                    file: tpl_file.to_owned(),
                    start: start_end - 1,
                    end: close_end,
                    replacement: rep.to_owned(),
                    rule: "@angular-eslint/template/prefer-self-closing-tags".to_owned(),
                    diag_line,
                });
            }
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: self_close_sev,
                rule: "@angular-eslint/template/prefer-self-closing-tags".to_owned(),
                message: format!("Empty component element `<{tag}></{tag}>` should be self-closing `<{tag} />`."),
                fixable: Some(true),
            });
        }
    }

    // 2. `template/alt-text` on `<img>`
    let alt_sev = effective_severity("template/alt-text", &opts.rule_overrides);
    if alt_sev != RuleSeverity::Off && lower_tag == "img" {
        let has_alt = has_attr_or_input(el, &["alt", "attr.alt", "aria-label", "aria-labelledby"])
            || el
                .attributes
                .iter()
                .any(|a| a.name == "role" && a.value == "presentation");
        if !has_alt {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: alt_sev,
                rule: "@angular-eslint/template/alt-text".to_owned(),
                message: "`<img>` element must have an `alt` attribute for screen-reader accessibility.".to_owned(),
                fixable: None,
            });
        }
    }

    // 3. `template/elements-content` on `<a>`, `<button>`, `<h1>`..`<h6>`
    let content_sev = effective_severity("template/elements-content", &opts.rule_overrides);
    if content_sev != RuleSeverity::Off
        && matches!(
            lower_tag.as_str(),
            "a" | "button" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        )
    {
        let has_accessible_label = has_attr_or_input(
            el,
            &[
                "aria-label",
                "attr.aria-label",
                "aria-labelledby",
                "attr.aria-labelledby",
                "title",
                "innerHTML",
                "innerText",
                "textContent",
            ],
        );
        let has_non_empty_child = el.children.iter().any(|c| match c {
            Node::Text(t) => !t.value.trim().is_empty(),
            Node::Comment(_) => false,
            _ => true,
        });
        if !has_accessible_label && !has_non_empty_child {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: content_sev,
                rule: "@angular-eslint/template/elements-content".to_owned(),
                message: format!("`<{tag}>` element must have accessible text content or `aria-label`."),
                fixable: None,
            });
        }
    }

    // 4. `template/click-events-have-key-events`
    let click_key_sev = effective_severity("template/click-events-have-key-events", &opts.rule_overrides);
    if click_key_sev != RuleSeverity::Off && NON_INTERACTIVE_HTML_TAGS.contains(&lower_tag.as_str()) {
        let has_click = el.outputs.iter().any(|o| o.name == "click");
        let has_key = el.outputs.iter().any(|o| {
            o.name.starts_with("keyup")
                || o.name.starts_with("keydown")
                || o.name.starts_with("keypress")
        });
        let is_hidden_or_presentational = el.attributes.iter().any(|a| {
            (a.name == "aria-hidden" && a.value == "true")
                || (a.name == "role" && matches!(a.value.as_str(), "presentation" | "none"))
        });
        if has_click && !has_key && !is_hidden_or_presentational {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: click_key_sev,
                rule: "@angular-eslint/template/click-events-have-key-events".to_owned(),
                message: format!(
                    "Non-interactive `<{tag}>` with `(click)` must also bind `(keydown)` or `(keyup)` (or use `<button>`)."
                ),
                fixable: None,
            });
        }
    }

    // 5. `template/label-has-associated-control`
    let label_sev = effective_severity("template/label-has-associated-control", &opts.rule_overrides);
    if label_sev != RuleSeverity::Off && lower_tag == "label" {
        let has_for = has_attr_or_input(el, &["for", "htmlFor", "attr.for"]);
        let wraps_control = contains_form_control(&el.children);
        if !has_for && !wraps_control {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: label_sev,
                rule: "@angular-eslint/template/label-has-associated-control".to_owned(),
                message: "`<label>` must either specify `for` or wrap a form control element.".to_owned(),
                fixable: None,
            });
        }
    }
}

fn has_attr_or_input(el: &Element, names: &[&str]) -> bool {
    el.attributes.iter().any(|a| names.contains(&a.name.as_str()))
        || el.inputs.iter().any(|i| names.contains(&i.name.as_str()))
}

fn contains_form_control(children: &[Node]) -> bool {
    for c in children {
        match c {
            Node::Element(el) => {
                let t = el.name.to_ascii_lowercase();
                if matches!(t.as_str(), "input" | "select" | "textarea") || t.contains('-') {
                    return true;
                }
                if contains_form_control(&el.children) {
                    return true;
                }
            }
            Node::Template(tpl)
                if contains_form_control(&tpl.children) => {
                    return true;
                }
            _ => {}
        }
    }
    false
}

fn check_expr_rules(
    ast: &AST,
    fallback_offset: usize,
    tpl_file: &str,
    tpl_text: &str,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
) {
    let neg_async_sev = effective_severity("template/no-negated-async", &opts.rule_overrides);
    if neg_async_sev == RuleSeverity::Off {
        return;
    }

    fn walk(
        ast: &AST,
        fallback_offset: usize,
        tpl_file: &str,
        tpl_text: &str,
        sev: RuleSeverity,
        diagnostics: &mut Vec<LintDiagnostic>,
    ) {
        match ast {
            AST::PrefixNot(pn) => {
                // Unwrap parentheses `!(obs$ | async)`
                let mut inner = pn.expression.as_ref();
                while let AST::ParenthesizedExpression(p) = inner {
                    inner = p.expression.as_ref();
                }
                if let AST::BindingPipe(bp) = inner
                    && bp.name == "async"
                {
                    let off = pn.source_span.start.max(fallback_offset);
                    let pos = offset_to_lsp_position(tpl_text, off);
                    diagnostics.push(LintDiagnostic {
                        file: tpl_file.to_owned(),
                        line: pos.0 + 1,
                        column: pos.1 + 1,
                        severity: sev,
                        rule: "@angular-eslint/template/no-negated-async".to_owned(),
                        message: "Avoid negating the `async` pipe `!(x$ | async)`; compare explicitly `(x$ | async) === false` so initial `null` emission is not treated as falsy.".to_owned(),
                        fixable: None,
                    });
                }
                walk(&pn.expression, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
            }
            AST::Interpolation(i) => {
                for e in &i.expressions {
                    walk(e, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
                }
            }
            AST::Binary(b) => {
                walk(&b.left, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
                walk(&b.right, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
            }
            AST::Conditional(c) => {
                walk(&c.condition, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
                walk(&c.true_exp, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
                walk(&c.false_exp, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
            }
            AST::ParenthesizedExpression(p) => {
                walk(&p.expression, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
            }
            _ => {}
        }
    }

    walk(ast, fallback_offset, tpl_file, tpl_text, neg_async_sev, diagnostics);
}

fn apply_non_overlapping_fixes(fixes: &[RawByteFix]) -> Vec<String> {
    let mut by_file: BTreeMap<String, Vec<RawByteFix>> = BTreeMap::new();
    for f in fixes {
        by_file.entry(f.file.clone()).or_default().push(f.clone());
    }

    let mut modified = Vec::new();
    for (file, mut list) in by_file {
        let Ok(mut content) = std::fs::read_to_string(&file) else {
            continue;
        };
        list.sort_by_key(|e| (e.start, e.end));
        list.dedup_by(|a, b| a.start == b.start && a.end == b.end && a.replacement == b.replacement);

        // Filter out overlapping spans
        let mut clean = Vec::new();
        let mut last_end = 0usize;
        for edit in list {
            if edit.start >= last_end && edit.end <= content.len() {
                last_end = edit.end;
                clean.push(edit);
            }
        }
        if clean.is_empty() {
            continue;
        }
        // Apply from back to front so byte offsets stay valid
        for edit in clean.into_iter().rev() {
            content.replace_range(edit.start..edit.end, &edit.replacement);
        }
        if std::fs::write(&file, content).is_ok() {
            modified.push(file);
        }
    }
    modified
}

/// CLI entrypoint for `ngrs lint [options]`.
pub fn run_lint_cli(
    args: &[String],
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut opts = LintOptions {
        workspace_root: cwd,
        project_tsconfig: None,
        fix: false,
        max_warnings: None,
        format: "stylish".to_owned(),
        rule_overrides: HashMap::new(),
    };

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                let _ = writeln!(
                    stdout,
                    "Usage: ngrs lint [options]\n\nOptions:\n  -p, --project <tsconfig>   Path to tsconfig.json\n  --fix                      Automatically fix safe lint issues\n  --format <stylish|json>    Output format (default: stylish)\n  --max-warnings <n>         Fail if warning count exceeds <n>\n  --rule <name=off|warn|error> Override rule severity"
                );
                return 0;
            }
            "--fix" => opts.fix = true,
            "-p" | "--project" if i + 1 < args.len() => {
                i += 1;
                opts.project_tsconfig = Some(PathBuf::from(&args[i]));
            }
            "--format" if i + 1 < args.len() => {
                i += 1;
                opts.format.clone_from(&args[i]);
            }
            "--max-warnings" if i + 1 < args.len() => {
                i += 1;
                opts.max_warnings = args[i].parse().ok();
            }
            "--rule" if i + 1 < args.len() => {
                i += 1;
                if let Some((k, v)) = args[i].split_once('=') {
                    let sev = match v {
                        "off" | "0" => RuleSeverity::Off,
                        "error" | "2" => RuleSeverity::Error,
                        _ => RuleSeverity::Warn,
                    };
                    opts.rule_overrides.insert(k.trim().to_owned(), sev);
                }
            }
            _ => {}
        }
        i += 1;
    }

    let report = lint_project(&opts);
    if opts.format == "json" {
        if let Ok(s) = serde_json::to_string_pretty(&report) {
            let _ = writeln!(stdout, "{s}");
        }
    } else {
        let mut current_file = String::new();
        for d in &report.diagnostics {
            if d.file != current_file {
                if !current_file.is_empty() {
                    let _ = writeln!(stdout);
                }
                let _ = writeln!(stdout, "{}", d.file);
                current_file.clone_from(&d.file);
            }
            let badge = match d.severity {
                RuleSeverity::Error => "error",
                RuleSeverity::Warn => "warning",
                RuleSeverity::Off => "off",
            };
            let _ = writeln!(
                stdout,
                "  {}:{}  {:7}  {}  {}",
                d.line, d.column, badge, d.message, d.rule
            );
        }
        if !report.fixed_files.is_empty() {
            let _ = writeln!(
                stdout,
                "\nFixed {} file(s) automatically.",
                report.fixed_files.len()
            );
        }
        let _ = writeln!(
            stdout,
            "\nChecked {} file(s): {} error(s), {} warning(s).",
            report.checked_files, report.error_count, report.warning_count
        );
    }

    if report.error_count > 0 {
        return 1;
    }
    if let Some(max_w) = opts.max_warnings
        && report.warning_count > max_w
    {
        let _ = writeln!(
            stderr,
            "[ngrs lint] Warning count ({}) exceeded --max-warnings ({max_w}).",
            report.warning_count
        );
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppression_map_handles_ts_and_html_eslint_disable_directives() {
        let ts_src = "\
/* eslint-disable prefer-standalone */
@Component({ standalone: false, template: '' })
export class A {}
/* eslint-enable prefer-standalone */
// eslint-disable-next-line @angular-eslint/no-output-native -- legacy API
@Output() click = new EventEmitter();
@Output() focus = new EventEmitter(); // eslint-disable-line no-output-native
";
        let sup = SuppressionMap::from_source(ts_src);
        assert!(sup.is_suppressed(2, "@angular-eslint/prefer-standalone"));
        assert!(!sup.is_suppressed(5, "@angular-eslint/prefer-standalone"));
        assert!(sup.is_suppressed(6, "@angular-eslint/no-output-native"));
        assert!(!sup.is_suppressed(6, "@angular-eslint/prefer-on-push-component-change-detection"));
        assert!(sup.is_suppressed(7, "@angular-eslint/no-output-native"));

        let html_src = "\
<!-- eslint-disable-next-line @angular-eslint/template/alt-text -->
<img src=\"/ok.png\">
<img src=\"/flagged.png\">
";
        let html_sup = SuppressionMap::from_source(html_src);
        assert!(html_sup.is_suppressed(2, "@angular-eslint/template/alt-text"));
        assert!(!html_sup.is_suppressed(3, "@angular-eslint/template/alt-text"));
    }

    #[test]
    fn eslint_config_discovery_parses_eslintrc_jsonc_and_flat_config() {
        let dir = std::env::temp_dir().join(format!(
            "ngrs_eslint_cfg_test_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let sub = dir.join("apps/web");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&sub).unwrap();

        std::fs::write(
            dir.join(".eslintrc.json"),
            r#"{
              // Workspace root ESLint config with JSONC comments & trailing commas
              "overrides": [
                {
                  "files": ["*.ts"],
                  "rules": {
                    "@angular-eslint/prefer-standalone": "off",
                    "@angular-eslint/prefer-on-push-component-change-detection": ["error", {}],
                  }
                }
              ]
            }"#,
        )
        .unwrap();

        std::fs::write(
            sub.join("eslint.config.mjs"),
            r#"export default [
              {
                rules: {
                  '@angular-eslint/template/alt-text': 0,
                  '@angular-eslint/no-unused-standalone-imports': ['error'],
                },
              },
            ];"#,
        )
        .unwrap();

        let rules = discover_eslint_rule_overrides(&dir, Some(&sub));
        assert_eq!(effective_severity("prefer-standalone", &rules), RuleSeverity::Off);
        assert_eq!(
            effective_severity("prefer-on-push-component-change-detection", &rules),
            RuleSeverity::Error
        );
        assert_eq!(effective_severity("template/alt-text", &rules), RuleSeverity::Off);
        assert_eq!(
            effective_severity("unused-standalone-imports", &rules),
            RuleSeverity::Error
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
