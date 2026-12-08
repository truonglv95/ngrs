//! Native Rust Angular HTML & Control-Flow Template Formatter (`ngrs fmt`).
//!
//! Formats standalone `.html` Angular templates as well as inline `@Component({ template: `...` })`
//! regions inside `.ts` files in sub-millisecond time using `ngrs_compiler::ml_parser::HtmlParser`
//! with zero Prettier / Node.js overhead.

use std::io::Write;
use std::path::{Path, PathBuf};

use ngrs_compiler::ml_parser::ast::{Attribute, Block, Comment, Element, Expansion, LetDeclaration, Node, Text};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::lsp::template_target::find_all_template_regions;

const RAW_TEXT_TAGS: &[&str] = &["pre", "textarea", "script", "style", "code"];

const VOID_HTML_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

const CONTINUATION_BLOCKS: &[&str] = &[
    "else",
    "else if",
    "empty",
    "placeholder",
    "loading",
    "error",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatOptions {
    pub print_width: usize,
    pub tab_width: usize,
    pub use_tabs: bool,
    pub single_attribute_per_line: bool,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            print_width: 100,
            tab_width: 2,
            use_tabs: false,
            single_attribute_per_line: false,
        }
    }
}

impl FormatOptions {
    fn indent_unit(&self) -> String {
        if self.use_tabs {
            "\t".to_owned()
        } else {
            " ".repeat(self.tab_width.max(1))
        }
    }

    fn indent_str(&self, depth: usize) -> String {
        self.indent_unit().repeat(depth)
    }

    fn visual_indent_width(&self, depth: usize) -> usize {
        depth * self.tab_width.max(1)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatResult {
    pub formatted: String,
    pub changed: bool,
}

#[derive(Debug, Clone)]
pub struct FmtCliOptions {
    pub targets: Vec<PathBuf>,
    pub check_only: bool,
    pub format_options: FormatOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FmtReport {
    pub checked_files: usize,
    pub changed_files: Vec<String>,
}

/// Formats an Angular HTML template string (including `@if`, `@for`, `@switch`, `@defer`, `@let`).
/// If the template has syntax errors, returns the original source untouched (`changed: false`).
pub fn format_angular_template(source: &str, opts: &FormatOptions) -> FormatResult {
    if source.trim().is_empty() {
        let formatted = if source.is_empty() {
            String::new()
        } else {
            "\n".to_owned()
        };
        let changed = formatted != source;
        return FormatResult { formatted, changed };
    }

    let uses_crlf = source.contains("\r\n");
    let normalized = if uses_crlf {
        source.replace("\r\n", "\n")
    } else {
        source.to_owned()
    };

    let parser = HtmlParser::new();
    let tok_opts = TokenizeOptions {
        tokenize_blocks: Some(true),
        tokenize_let: Some(true),
        preserve_line_endings: Some(true),
        ..TokenizeOptions::default()
    };
    let parsed = parser.parse(&normalized, "template.html", &tok_opts);
    if !parsed.errors.is_empty() {
        return FormatResult {
            formatted: source.to_owned(),
            changed: false,
        };
    }

    let mut out = String::with_capacity(normalized.len() + 64);
    format_node_list(&parsed.root_nodes, &normalized, 0, opts, &mut out);

    let mut final_text = out.trim_end().to_owned();
    if !final_text.is_empty() {
        final_text.push('\n');
    }

    if uses_crlf {
        final_text = final_text.replace('\n', "\r\n");
    }

    let changed = final_text != source;
    FormatResult {
        formatted: if changed { final_text } else { source.to_owned() },
        changed,
    }
}

/// Formats either a standalone `.html` template file or inline `@Component({ template: `...` })`
/// template literals inside a `.ts` file.
#[allow(clippy::case_sensitive_file_extension_comparisons)]
pub fn format_angular_file(file_path: &str, source: &str, opts: &FormatOptions) -> FormatResult {
    let lower = file_path.to_ascii_lowercase();
    if lower.ends_with(".html") || lower.ends_with(".svg") {
        return format_angular_template(source, opts);
    }

    if !lower.ends_with(".ts") || lower.ends_with(".d.ts") {
        return FormatResult {
            formatted: source.to_owned(),
            changed: false,
        };
    }

    let regions = find_all_template_regions(file_path, source);
    if regions.is_empty() {
        return FormatResult {
            formatted: source.to_owned(),
            changed: false,
        };
    }

    // Apply inline template replacements from back to front so byte offsets remain valid.
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for region in regions {
        if !region.is_inline_ts || region.template_text.contains("${") {
            continue;
        }
        let start = region.host_offset;
        let end = start + region.template_text.len();
        if end > source.len() || !source.is_char_boundary(start) || !source.is_char_boundary(end) {
            continue;
        }
        if region.template_text.trim().is_empty() {
            continue;
        }

        let inner_res = format_angular_template(&region.template_text, opts);
        let trimmed_inner = inner_res.formatted.trim();
        if trimmed_inner.is_empty() {
            continue;
        }

        // Determine base indentation of the line containing `template: \``
        let line_start = source[..start].rfind('\n').map_or(0, |p| p + 1);
        let line_prefix = &source[line_start..start];
        let base_ws: String = line_prefix
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();

        let is_multiline = trimmed_inner.contains('\n')
            || (base_ws.len() + trimmed_inner.len() + 14 > opts.print_width);

        let replacement = if is_multiline {
            let body_indent = format!("{base_ws}{}", opts.indent_unit());
            let mut buf = String::from("\n");
            for line in trimmed_inner.lines() {
                if line.trim().is_empty() {
                    buf.push('\n');
                } else {
                    buf.push_str(&body_indent);
                    buf.push_str(line);
                    buf.push('\n');
                }
            }
            buf.push_str(&base_ws);
            buf
        } else {
            trimmed_inner.to_owned()
        };

        if replacement != region.template_text {
            edits.push((start, end, replacement));
        }
    }

    if edits.is_empty() {
        return FormatResult {
            formatted: source.to_owned(),
            changed: false,
        };
    }

    edits.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut updated = source.to_owned();
    for (start, end, rep) in edits {
        updated.replace_range(start..end, &rep);
    }
    let changed = updated != source;
    FormatResult {
        formatted: updated,
        changed,
    }
}

fn is_whitespace_only_text(node: &Node, src: &str) -> Option<usize> {
    if let Node::Text(txt) = node {
        let raw = slice_span(src, txt.source_span.start.offset, txt.source_span.end.offset)
            .unwrap_or(&txt.value);
        if raw.trim().is_empty() {
            let newlines = raw.bytes().filter(|&b| b == b'\n').count();
            return Some(newlines);
        }
    }
    None
}

fn is_continuation_block(node: &Node) -> bool {
    matches!(node, Node::Block(b) if CONTINUATION_BLOCKS.contains(&b.name.as_str()))
}

fn slice_span(src: &str, start: usize, end: usize) -> Option<&str> {
    if start <= end && end <= src.len() && src.is_char_boundary(start) && src.is_char_boundary(end) {
        Some(&src[start..end])
    } else {
        None
    }
}

fn format_node_list(
    nodes: &[Node],
    src: &str,
    depth: usize,
    opts: &FormatOptions,
    out: &mut String,
) {
    let mut idx = 0usize;
    let mut wrote_any = false;
    let mut pending_blank_line = false;

    while idx < nodes.len() {
        let node = &nodes[idx];
        if let Some(nl_count) = is_whitespace_only_text(node, src) {
            if wrote_any && nl_count >= 2 {
                pending_blank_line = true;
            }
            idx += 1;
            continue;
        }

        if is_continuation_block(node)
            && wrote_any
            && out.ends_with("}\n")
            && let Node::Block(cont_block) = node
        {
            // Attach `} @else {` / `} @empty {` directly to preceding closing brace!
            out.pop(); // remove '\n'
            out.push(' ');
            format_block_inline_header_and_body(cont_block, src, depth, opts, out);
            pending_blank_line = false;
            idx += 1;
            continue;
        }

        if pending_blank_line {
            out.push('\n');
            pending_blank_line = false;
        }

        format_single_node(node, src, depth, opts, out);
        wrote_any = true;
        idx += 1;
    }
}

fn format_single_node(
    node: &Node,
    src: &str,
    depth: usize,
    opts: &FormatOptions,
    out: &mut String,
) {
    match node {
        Node::Element(el) => format_element(el, src, depth, opts, out),
        Node::Block(block) => {
            out.push_str(&opts.indent_str(depth));
            format_block_inline_header_and_body(block, src, depth, opts, out);
        }
        Node::LetDeclaration(let_decl) => format_let_declaration(let_decl, src, depth, opts, out),
        Node::Comment(comment) => format_comment(comment, src, depth, opts, out),
        Node::Text(text) => format_text_node(text, src, depth, opts, out),
        Node::Expansion(exp) => format_expansion(exp, src, depth, opts, out),
        _ => {
            let sp = node.source_span();
            if let Some(raw) = slice_span(src, sp.start.offset, sp.end.offset) {
                let trimmed = raw.trim();
                if !trimmed.is_empty() {
                    out.push_str(&opts.indent_str(depth));
                    out.push_str(trimmed);
                    out.push('\n');
                }
            }
        }
    }
}

fn is_raw_text_tag(tag_name: &str) -> bool {
    let local = tag_name.rsplit(':').next().unwrap_or(tag_name);
    RAW_TEXT_TAGS
        .iter()
        .any(|t| t.eq_ignore_ascii_case(local))
}

fn is_void_html_tag(tag_name: &str) -> bool {
    let local = tag_name.rsplit(':').next().unwrap_or(tag_name);
    VOID_HTML_TAGS
        .iter()
        .any(|t| t.eq_ignore_ascii_case(local))
}

fn format_attribute_raw(attr: &Attribute, src: &str) -> String {
    if let Some(raw) = slice_span(src, attr.source_span.start.offset, attr.source_span.end.offset) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    if attr.value.is_empty() && attr.value_span.is_none() {
        attr.name.clone()
    } else {
        format!("{}=\"{}\"", attr.name, attr.value)
    }
}

/// If all meaningful children can be rendered cleanly as a single inline string without newlines,
/// returns `Some(inline_content)`.
fn try_inline_children(children: &[Node], src: &str) -> Option<String> {
    if children.is_empty() {
        return Some(String::new());
    }
    // Only inline pure single-line text / interpolation children (1 text node with no raw newline,
    // or inline text without nested block control-flow).
    if children.len() == 1
        && let Node::Text(txt) = &children[0]
    {
        let raw = slice_span(src, txt.source_span.start.offset, txt.source_span.end.offset)
            .unwrap_or(&txt.value);
        if raw.contains('\n') {
            let collapsed = collapse_inline_whitespace(raw);
            if collapsed.contains('\n') {
                return None;
            }
            return Some(collapsed);
        }
        return Some(raw.trim().to_owned());
    }
    None
}

fn collapse_inline_whitespace(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_ws = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

fn format_element(el: &Element, src: &str, depth: usize, opts: &FormatOptions, out: &mut String) {
    let display_name = slice_span(
        src,
        el.start_source_span.start.offset,
        el.start_source_span.end.offset,
    )
    .and_then(|s| {
        let after_lt = s.strip_prefix('<')?;
        let name: String = after_lt
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/')
            .collect();
        (!name.is_empty()).then_some(name)
    })
    .unwrap_or_else(|| el.name.clone());

    let indent = opts.indent_str(depth);

    // Preserve raw whitespace inside `<pre>`, `<textarea>`, `<script>`, `<style>`, `<code>`
    if is_raw_text_tag(&display_name)
        && let Some(raw) = slice_span(src, el.source_span.start.offset, el.source_span.end.offset)
    {
        out.push_str(&indent);
        out.push_str(raw.trim());
        out.push('\n');
        return;
    }

    let is_void = el.is_void || is_void_html_tag(&display_name);
    let has_meaningful_children = el
        .children
        .iter()
        .any(|c| is_whitespace_only_text(c, src).is_none());
    let self_closing = if is_void {
        el.is_self_closing
    } else {
        el.is_self_closing && !has_meaningful_children
    };

    let formatted_attrs: Vec<String> = el
        .attrs
        .iter()
        .map(|a| format_attribute_raw(a, src))
        .collect();

    let single_line_open = if formatted_attrs.is_empty() {
        if self_closing {
            format!("<{display_name} />")
        } else {
            format!("<{display_name}>")
        }
    } else {
        let joined = formatted_attrs.join(" ");
        if self_closing {
            format!("<{display_name} {joined} />")
        } else {
            format!("<{display_name} {joined}>")
        }
    };

    let force_multiline_attrs = !formatted_attrs.is_empty()
        && ((opts.single_attribute_per_line && formatted_attrs.len() > 1)
            || opts.visual_indent_width(depth) + single_line_open.len() > opts.print_width
            || formatted_attrs.iter().any(|a| a.contains('\n')));

    if is_void || self_closing {
        if !force_multiline_attrs {
            out.push_str(&indent);
            out.push_str(&single_line_open);
            out.push('\n');
        } else {
            let attr_indent = opts.indent_str(depth + 1);
            out.push_str(&indent);
            out.push('<');
            out.push_str(&display_name);
            out.push('\n');
            for a in &formatted_attrs {
                out.push_str(&attr_indent);
                out.push_str(a);
                out.push('\n');
            }
            out.push_str(&indent);
            out.push_str(if self_closing { "/>\n" } else { ">\n" });
        }
        return;
    }

    let close_tag = format!("</{display_name}>");

    if !has_meaningful_children {
        if !force_multiline_attrs
            && opts.visual_indent_width(depth) + single_line_open.len() + close_tag.len()
                <= opts.print_width
        {
            out.push_str(&indent);
            out.push_str(&single_line_open);
            out.push_str(&close_tag);
            out.push('\n');
        } else {
            write_open_tag(&display_name, &formatted_attrs, force_multiline_attrs, depth, opts, out);
            out.push_str(&indent);
            out.push_str(&close_tag);
            out.push('\n');
        }
        return;
    }

    if !force_multiline_attrs
        && let Some(inline_text) = try_inline_children(&el.children, src)
        && opts.visual_indent_width(depth)
            + single_line_open.len()
            + inline_text.len()
            + close_tag.len()
            <= opts.print_width
    {
        out.push_str(&indent);
        out.push_str(&single_line_open);
        out.push_str(&inline_text);
        out.push_str(&close_tag);
        out.push('\n');
        return;
    }

    write_open_tag(&display_name, &formatted_attrs, force_multiline_attrs, depth, opts, out);
    format_node_list(&el.children, src, depth + 1, opts, out);
    out.push_str(&indent);
    out.push_str(&close_tag);
    out.push('\n');
}

fn write_open_tag(
    display_name: &str,
    formatted_attrs: &[String],
    multiline: bool,
    depth: usize,
    opts: &FormatOptions,
    out: &mut String,
) {
    let indent = opts.indent_str(depth);
    if !multiline {
        out.push_str(&indent);
        out.push('<');
        out.push_str(display_name);
        if !formatted_attrs.is_empty() {
            out.push(' ');
            out.push_str(&formatted_attrs.join(" "));
        }
        out.push_str(">\n");
    } else {
        let attr_indent = opts.indent_str(depth + 1);
        out.push_str(&indent);
        out.push('<');
        out.push_str(display_name);
        out.push('\n');
        for a in formatted_attrs {
            out.push_str(&attr_indent);
            out.push_str(a);
            out.push('\n');
        }
        out.push_str(&indent);
        out.push_str(">\n");
    }
}

fn format_block_inline_header_and_body(
    block: &Block,
    src: &str,
    depth: usize,
    opts: &FormatOptions,
    out: &mut String,
) {
    out.push('@');
    out.push_str(&block.name);
    if !block.parameters.is_empty() {
        let params: Vec<String> = block
            .parameters
            .iter()
            .map(|p| {
                slice_span(src, p.source_span.start.offset, p.source_span.end.offset)
                    .unwrap_or(&p.expression)
                    .trim()
                    .to_owned()
            })
            .collect();
        out.push_str(" (");
        out.push_str(&params.join("; "));
        out.push(')');
    }
    out.push_str(" {\n");

    let has_meaningful_children = block
        .children
        .iter()
        .any(|c| is_whitespace_only_text(c, src).is_none());
    if has_meaningful_children {
        format_node_list(&block.children, src, depth + 1, opts, out);
    }

    out.push_str(&opts.indent_str(depth));
    out.push_str("}\n");
}

fn format_let_declaration(
    let_decl: &LetDeclaration,
    src: &str,
    depth: usize,
    opts: &FormatOptions,
    out: &mut String,
) {
    let val = slice_span(
        src,
        let_decl.value_span.start.offset,
        let_decl.value_span.end.offset,
    )
    .unwrap_or(&let_decl.value)
    .trim();
    out.push_str(&opts.indent_str(depth));
    out.push_str("@let ");
    out.push_str(let_decl.name.trim());
    out.push_str(" = ");
    out.push_str(val);
    out.push_str(";\n");
}

fn format_comment(
    comment: &Comment,
    src: &str,
    depth: usize,
    opts: &FormatOptions,
    out: &mut String,
) {
    let indent = opts.indent_str(depth);
    if let Some(raw) = slice_span(
        src,
        comment.source_span.start.offset,
        comment.source_span.end.offset,
    ) {
        let trimmed = raw.trim();
        if !trimmed.contains('\n') {
            let body = comment
                .value
                .as_deref()
                .map(str::trim)
                .unwrap_or("");
            out.push_str(&indent);
            if body.is_empty() {
                out.push_str("<!---->\n");
            } else {
                out.push_str("<!-- ");
                out.push_str(body);
                out.push_str(" -->\n");
            }
            return;
        }
        out.push_str(&indent);
        out.push_str(trimmed);
        out.push('\n');
    }
}

fn format_text_node(text: &Text, src: &str, depth: usize, opts: &FormatOptions, out: &mut String) {
    let raw = slice_span(src, text.source_span.start.offset, text.source_span.end.offset)
        .unwrap_or(&text.value);
    let collapsed = collapse_inline_whitespace(raw);
    if collapsed.is_empty() {
        return;
    }
    out.push_str(&opts.indent_str(depth));
    out.push_str(&collapsed);
    out.push('\n');
}

fn format_expansion(
    exp: &Expansion,
    src: &str,
    depth: usize,
    opts: &FormatOptions,
    out: &mut String,
) {
    if let Some(raw) = slice_span(src, exp.source_span.start.offset, exp.source_span.end.offset) {
        out.push_str(&opts.indent_str(depth));
        out.push_str(raw.trim());
        out.push('\n');
    }
}

// ============================================================================
// Multi-Core Workspace File Discovery & `ngrs fmt` CLI
// ============================================================================

const IGNORED_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".angular",
    ".nx",
    "dist",
    "out-tsc",
    "coverage",
    "target",
];

#[allow(clippy::case_sensitive_file_extension_comparisons)]
fn collect_formattable_files(target: &Path, out: &mut Vec<PathBuf>) {
    if !target.exists() {
        return;
    }
    if target.is_file() {
        let name = target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.ends_with(".html")
            || (name.ends_with(".ts") && !name.ends_with(".d.ts"))
        {
            out.push(target.to_path_buf());
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(target) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|d| d.path())).collect();
    children.sort();
    for path in children {
        if path.is_dir() {
            let dir_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if IGNORED_DIRS.contains(&dir_name) || dir_name.starts_with('.') {
                continue;
            }
            collect_formattable_files(&path, out);
        } else {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            // Skip plain workspace root index.html when formatting whole directory unless explicitly passed
            if name == "index.html" {
                continue;
            }
            if name.ends_with(".html") || name.ends_with(".component.ts") {
                out.push(path);
            }
        }
    }
}

pub fn format_workspace(cli_opts: &FmtCliOptions) -> FmtReport {
    let mut files = Vec::new();
    if cli_opts.targets.is_empty() {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        collect_formattable_files(&cwd, &mut files);
    } else {
        for t in &cli_opts.targets {
            collect_formattable_files(t, &mut files);
        }
    }
    files.sort();
    files.dedup();

    let checked_files = files.len();
    let changed_files: Vec<String> = crate::worker_pool().install(|| {
        files
            .par_iter()
            .filter_map(|path| {
                let text = std::fs::read_to_string(path).ok()?;
                let path_str = path.to_string_lossy();
                let res = format_angular_file(&path_str, &text, &cli_opts.format_options);
                if res.changed {
                    if !cli_opts.check_only {
                        let _ = std::fs::write(path, res.formatted.as_bytes());
                    }
                    Some(path_str.replace('\\', "/"))
                } else {
                    None
                }
            })
            .collect()
    });

    FmtReport {
        checked_files,
        changed_files,
    }
}

pub fn run_fmt_cli(args: &[String], stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    let mut check_only = false;
    let mut format_options = FormatOptions::default();
    let mut targets = Vec::new();

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                let _ = writeln!(
                    stdout,
                    "ngrs fmt — Native Rust Angular HTML & Control-Flow Template Formatter\n\n\
                     USAGE:\n  \
                       ngrs fmt [FILES_OR_DIRS...] [OPTIONS]\n\n\
                     OPTIONS:\n  \
                       --check                      Check if files are formatted without writing\n  \
                       --write                      Write formatted output in-place (default)\n  \
                       --print-width <N>            Line width threshold (default: 100)\n  \
                       --tab-width <N>              Spaces per indentation level (default: 2)\n  \
                       --use-tabs                   Indent with tabs instead of spaces\n  \
                       --single-attribute-per-line  Put each HTML/Angular attribute on its own line\n  \
                       -h, --help                   Show this help message"
                );
                return 0;
            }
            "--check" | "-c" => check_only = true,
            "--write" | "-w" => check_only = false,
            "--use-tabs" => format_options.use_tabs = true,
            "--single-attribute-per-line" => format_options.single_attribute_per_line = true,
            "--print-width" if i + 1 < args.len() => {
                i += 1;
                if let Ok(v) = args[i].parse::<usize>() {
                    format_options.print_width = v.max(20);
                }
            }
            "--tab-width" if i + 1 < args.len() => {
                i += 1;
                if let Ok(v) = args[i].parse::<usize>() {
                    format_options.tab_width = v.max(1);
                }
            }
            other if other.starts_with("--print-width=") => {
                if let Ok(v) = other["--print-width=".len()..].parse::<usize>() {
                    format_options.print_width = v.max(20);
                }
            }
            other if other.starts_with("--tab-width=") => {
                if let Ok(v) = other["--tab-width=".len()..].parse::<usize>() {
                    format_options.tab_width = v.max(1);
                }
            }
            other if other.starts_with('-') => {
                let _ = writeln!(stderr, "error: Unknown flag '{other}' for `ngrs fmt`");
                return 1;
            }
            path_arg => targets.push(PathBuf::from(path_arg)),
        }
        i += 1;
    }

    let report = format_workspace(&FmtCliOptions {
        targets,
        check_only,
        format_options,
    });

    if check_only {
        if report.changed_files.is_empty() {
            let _ = writeln!(
                stdout,
                "All {} Angular template file(s) are properly formatted.",
                report.checked_files
            );
            0
        } else {
            for f in &report.changed_files {
                let _ = writeln!(stderr, "[warn] {f}");
            }
            let _ = writeln!(
                stderr,
                "Found {} unformatted file(s) out of {} checked. Run `ngrs fmt` to fix.",
                report.changed_files.len(),
                report.checked_files
            );
            1
        }
    } else {
        let _ = writeln!(
            stdout,
            "Formatted {} file(s) ({} checked).",
            report.changed_files.len(),
            report.checked_files
        );
        0
    }
}
