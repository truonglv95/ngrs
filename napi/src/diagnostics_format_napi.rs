//! Native Rust Esbuild / `@angular/build`-style ANSI Code-Frame & Summary Diagnostic Formatters.

use super::*;

#[napi(object)]
#[derive(Debug, Clone, Default)]
pub struct NapiFormatDiagnosticsOptions {
    pub root_dir: Option<String>,
    pub colors: Option<bool>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiFormattedDiagnostics {
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub first_error: Option<NgrsDiagnostic>,
}

fn to_posix(p: &str) -> String {
    p.replace('\\', "/")
}

fn relativize_diag_path(raw_file: &str, root_dir: &Path) -> String {
    if raw_file.is_empty() {
        return String::new();
    }
    let file_path = Path::new(raw_file);
    if file_path.is_absolute()
        && let Ok(rel) = file_path.strip_prefix(root_dir)
    {
        let rel_str = rel.to_string_lossy();
        if !rel_str.is_empty() && !rel_str.starts_with("..") {
            return to_posix(&rel_str);
        }
    }
    to_posix(raw_file)
}

fn resolve_diag_line_text(
    file: Option<&str>,
    line1: Option<u32>,
    provided: Option<&str>,
    file_cache: &mut FxHashMap<String, Vec<String>>,
) -> Option<String> {
    if let Some(txt) = provided {
        return Some(txt.trim_end_matches(['\r', '\n']).to_owned());
    }
    let f = file.filter(|s| !s.is_empty())?;
    let l1 = line1.filter(|&n| n >= 1)? as usize;
    let lines = file_cache.entry(f.to_owned()).or_insert_with(|| {
        std::fs::read_to_string(f).map_or_else(
            |_| Vec::new(),
            |raw| raw.lines().map(str::to_owned).collect(),
        )
    });
    lines.get(l1 - 1).cloned()
}

fn char_slice(s: &str, start_chars: usize, len_chars: usize) -> &str {
    let mut iter = s.char_indices();
    let byte_start = if start_chars == 0 {
        0
    } else {
        iter.nth(start_chars - 1)
            .and_then(|_| iter.next().map(|(b, _)| b))
            .unwrap_or(s.len())
    };
    if len_chars == 0 || byte_start >= s.len() {
        return &s[byte_start..byte_start];
    }
    let mut end_iter = s[byte_start..].char_indices();
    let rel_end = end_iter
        .nth(len_chars)
        .map_or(s.len() - byte_start, |(b, _)| b);
    &s[byte_start..byte_start + rel_end]
}

fn render_esbuild_code_frame(
    raw_line_text: &str,
    line1: u32,
    raw_col0: usize,
    raw_len: usize,
    kind: &str,
    colors: bool,
) -> String {
    let mut expanded = String::with_capacity(raw_line_text.len() + 8);
    let mut adj_col0 = raw_col0;
    let base_len = raw_len.max(1);
    let mut adj_len = raw_len;

    for (idx, ch) in raw_line_text.chars().enumerate() {
        if ch == '\t' {
            expanded.push_str("  ");
            if idx < raw_col0 {
                adj_col0 += 1;
            } else if idx < raw_col0 + base_len {
                adj_len += 1;
            }
        } else {
            expanded.push(ch);
        }
    }

    let expanded_chars = expanded.chars().count();
    let max_line_width = 70usize;
    let mut visible_line = expanded.clone();
    let mut vis_col = adj_col0.min(expanded_chars);
    let mut vis_len = adj_len;

    if expanded_chars > max_line_width {
        let mut slice_start = vis_col.saturating_sub(24);
        let slice_end = (slice_start + max_line_width).min(expanded_chars);
        if slice_end - slice_start < max_line_width {
            slice_start = slice_end.saturating_sub(max_line_width);
        }
        let prefix_dots = if slice_start > 0 { "..." } else { "" };
        let suffix_dots = if slice_end < expanded_chars { "..." } else { "" };
        let mid = char_slice(&expanded, slice_start, slice_end - slice_start);
        visible_line = format!("{prefix_dots}{mid}{suffix_dots}");
        vis_col = vis_col - slice_start + prefix_dots.len();
        let max_vis_len = (slice_end - slice_start)
            .saturating_sub(vis_col.saturating_sub(prefix_dots.len()))
            .max(1);
        vis_len = vis_len.min(max_vis_len);
    } else {
        let vis_chars = visible_line.chars().count();
        if vis_col + vis_len > vis_chars {
            vis_len = vis_chars.saturating_sub(vis_col).max(1);
        }
    }

    let line_num_str = line1.to_string();
    let code_indent = "      ";
    let bar_indent = " ".repeat(code_indent.len() + line_num_str.len());
    let underline_str = if vis_len <= 1 {
        "^".to_owned()
    } else {
        "~".repeat(vis_len)
    };
    let pad_spaces = " ".repeat(vis_col);

    if !colors {
        return format!(
            "{code_indent}{line_num_str} │ {visible_line}\n{bar_indent} ╵ {pad_spaces}{underline_str}"
        );
    }

    let underline_color = match kind {
        "error" => "\x1b[31m",
        "warning" => "\x1b[33m",
        _ => "\x1b[32m",
    };
    let span_len = vis_len.max(1);
    let vis_total = visible_line.chars().count();
    let before = char_slice(&visible_line, 0, vis_col);
    let span = char_slice(&visible_line, vis_col, span_len);
    let after = char_slice(
        &visible_line,
        (vis_col + span_len).min(vis_total),
        vis_total.saturating_sub(vis_col + span_len),
    );
    format!(
        "\x1b[37m{code_indent}{line_num_str} │ {before}\x1b[0m{underline_color}{span}\x1b[37m{after}\x1b[0m\n\x1b[37m{bar_indent} ╵ \x1b[0m{pad_spaces}{underline_color}{underline_str}\x1b[0m"
    )
}

fn format_single_esbuild_diag(
    diag: &NgrsDiagnostic,
    kind: &str,
    root_dir: &Path,
    colors: bool,
    file_cache: &mut FxHashMap<String, Vec<String>>,
) -> String {
    let is_sass =
        diag.plugin.as_deref() == Some("angular-sass") || diag.source.as_deref() == Some("sass");
    let plugin_name = diag
        .plugin
        .as_deref()
        .unwrap_or(if is_sass { "angular-sass" } else { "angular-compiler" });

    let headline_text = if is_sass {
        let msg = if diag.message.is_empty() {
            "Warning"
        } else {
            diag.message.as_str()
        };
        msg.trim_end().to_owned()
    } else {
        let code_label = if diag.source.as_deref() == Some("ngtsc") && diag.code < 0 {
            let s = diag.code.to_string();
            format!("NG{}", s.get(3..).unwrap_or(&s))
        } else if diag.code != 0 {
            format!("TS{}", diag.code)
        } else {
            String::new()
        };
        let clean_msg = diag.message.trim_end();
        if code_label.is_empty() {
            clean_msg.to_owned()
        } else {
            format!("{code_label}: {clean_msg}")
        }
    };

    let is_error = kind == "error";
    let header_line = if colors {
        let badge = if is_error {
            "\x1b[31m✘ \x1b[41;31m[\x1b[41;97mERROR\x1b[41;31m]\x1b[0m"
        } else {
            "\x1b[33m▲ \x1b[43;33m[\x1b[43;30mWARNING\x1b[43;33m]\x1b[0m"
        };
        format!("{badge} \x1b[1m{headline_text}\x1b[0m \x1b[35m[plugin {plugin_name}]\x1b[0m")
    } else {
        let badge = if is_error { "✘ [ERROR]" } else { "▲ [WARNING]" };
        format!("{badge} {headline_text} [plugin {plugin_name}]")
    };

    let mut out_lines = vec![header_line];

    if let Some(ref f) = diag.file
        && !f.is_empty()
    {
        let display_file = relativize_diag_path(f, root_dir);
        let col0 = diag
            .character
            .or_else(|| diag.column.map(|c| c.saturating_sub(1)));
        out_lines.push(String::new());
        if let (Some(line1), Some(c0)) = (diag.line, col0) {
            out_lines.push(format!("    {display_file}:{line1}:{c0}:"));
            if let Some(line_str) =
                resolve_diag_line_text(Some(f), Some(line1), diag.line_text.as_deref(), file_cache)
            {
                out_lines.push(render_esbuild_code_frame(
                    &line_str,
                    line1,
                    c0 as usize,
                    diag.length.unwrap_or(1) as usize,
                    kind,
                    colors,
                ));
            }
        } else {
            out_lines.push(format!("    {display_file}:"));
        }
    }

    if let Some(ref related) = diag.related_information {
        for rel in related {
            let rel_msg = rel.message.replace("\r\n", "\n").trim_end().to_owned();
            if let (Some(rf), Some(rline)) = (rel.file.as_deref().filter(|s| !s.is_empty()), rel.line)
            {
                out_lines.push(String::new());
                for msg_line in rel_msg.split('\n') {
                    out_lines.push(format!("  {msg_line}"));
                }
                let rel_display = relativize_diag_path(rf, root_dir);
                let rel_col0 = rel
                    .character
                    .or_else(|| rel.column.map(|c| c.saturating_sub(1)))
                    .unwrap_or(0);
                out_lines.push(String::new());
                out_lines.push(format!("    {rel_display}:{rline}:{rel_col0}:"));
                if let Some(rel_line_str) = resolve_diag_line_text(
                    Some(rf),
                    Some(rline),
                    rel.line_text.as_deref(),
                    file_cache,
                ) {
                    out_lines.push(render_esbuild_code_frame(
                        &rel_line_str,
                        rline,
                        rel_col0 as usize,
                        rel.length.unwrap_or(1) as usize,
                        "note",
                        colors,
                    ));
                }
            } else if !rel_msg.is_empty() {
                out_lines.push(String::new());
                if is_sass {
                    out_lines.push(String::new());
                }
                for msg_line in rel_msg.split('\n') {
                    if msg_line.is_empty() {
                        out_lines.push("  ".to_owned());
                    } else {
                        out_lines.push(format!("  {msg_line}"));
                    }
                }
            }
        }
    }

    let mut joined = out_lines.join("\n");
    joined.push('\n');
    joined
}

/// Formats `NgrsDiagnostic[]` in 1:1 `@angular/build` / `esbuild.formatMessages` style with
/// `▲ [WARNING]` / `✘ [ERROR]` badges, code frames, and `relatedInformation` notes.
#[napi(js_name = "formatEsbuildDiagnostics")]
#[allow(clippy::needless_pass_by_value)]
pub fn format_esbuild_diagnostics(
    diagnostics: Vec<NgrsDiagnostic>,
    options: Option<NapiFormatDiagnosticsOptions>,
) -> NapiFormattedDiagnostics {
    let opts = options.unwrap_or_default();
    let root_dir = opts
        .root_dir
        .filter(|s| !s.is_empty())
        .map_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")), PathBuf::from);
    let colors = opts.colors.unwrap_or(false);
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let mut first_error = None;
    let mut file_cache = FxHashMap::default();

    for diag in diagnostics {
        if diag.code == 5101 || diag.code == 5107 {
            continue;
        }
        if diag.category == "error" {
            errors.push(format_single_esbuild_diag(
                &diag,
                "error",
                &root_dir,
                colors,
                &mut file_cache,
            ));
            if first_error.is_none() {
                first_error = Some(diag);
            }
        } else {
            warnings.push(format_single_esbuild_diag(
                &diag,
                "warning",
                &root_dir,
                colors,
                &mut file_cache,
            ));
        }
    }

    NapiFormattedDiagnostics {
        warnings,
        errors,
        first_error,
    }
}

/// Formats `NgrsDiagnostic[]` into concise single-line compiler messages.
#[napi(js_name = "formatDiagnosticsSummary")]
#[allow(clippy::needless_pass_by_value)]
pub fn format_diagnostics_summary(
    diagnostics: Vec<NgrsDiagnostic>,
    root_dir: Option<String>,
) -> NapiFormattedDiagnostics {
    let root = root_dir
        .filter(|s| !s.is_empty())
        .map_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")), PathBuf::from);
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let mut first_error = None;

    for diag in diagnostics {
        if diag.code == 5101 || diag.code == 5107 {
            continue;
        }
        let code_prefix = match diag.code.cmp(&0) {
            std::cmp::Ordering::Less => format!("NG{}", diag.code.unsigned_abs()),
            std::cmp::Ordering::Greater => format!("TS{}", diag.code),
            std::cmp::Ordering::Equal => "NGRS".to_owned(),
        };
        let location = if let Some(ref f) = diag.file
            && !f.is_empty()
        {
            let display_file = relativize_diag_path(f, &root);
            if let (Some(l), Some(c)) = (diag.line.filter(|&v| v > 0), diag.column.filter(|&v| v > 0))
            {
                format!("{display_file}:{l}:{c} - ")
            } else {
                format!("{display_file} - ")
            }
        } else {
            String::new()
        };
        let formatted = format!("{location}{} {code_prefix}: {}", diag.category, diag.message);
        if diag.category == "error" {
            errors.push(formatted);
            if first_error.is_none() {
                first_error = Some(diag);
            }
        } else {
            warnings.push(formatted);
        }
    }

    NapiFormattedDiagnostics {
        warnings,
        errors,
        first_error,
    }
}
