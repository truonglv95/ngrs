//! Native Rust + Rayon Angular `$localize` Compile-Time Bundle Translator.
//!
//! Replaces fragile JS regular expressions with a full comment-, string-, and nested-brace-aware
//! JavaScript lexer that translates both:
//! 1. Tagged template literals: `` $localize`:meaning|desc@@id:Hello ${fn({ a: 1 })}:USER:!` ``
//! 2. Downleveled helper calls: `$localize([":@@id:Hello ", ":USER:!"], fn({ a: 1 }))` (including
//!    `__makeTemplateObject([...], [...])` wrappers in pre-compiled `node_modules` bundles)
//!
//! Supports named placeholder reordering across languages (`{$USER}`, `{USER}`, `{$PH_0}`, `{{0}}`)
//! and parallel multi-file × multi-locale translation on `ngrs_ngtsc::worker_pool()`.

use std::collections::HashMap;

use napi_derive::napi;
use rayon::prelude::*;

use crate::VirtualFile;

#[napi(object)]
#[derive(Debug, Clone)]
pub struct LocalizeTranslateResult {
    pub code: String,
    pub missing_ids: Vec<String>,
    pub translated_count: u32,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct LocalizeLocaleSpec {
    pub locale: String,
    pub is_source_locale: bool,
    pub translations: HashMap<String, String>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct LocalizeLocaleOutput {
    pub locale: String,
    pub files: Vec<VirtualFile>,
    pub missing_ids: Vec<String>,
    pub translated_count: u32,
}

#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn translate_localize_code(
    code: String,
    translations: HashMap<String, String>,
) -> LocalizeTranslateResult {
    if !code.contains("$localize") {
        return LocalizeTranslateResult {
            code,
            missing_ids: Vec::new(),
            translated_count: 0,
        };
    }
    translate_js_str(&code, &translations, false)
}

#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn translate_localize_bundles(
    files: Vec<VirtualFile>,
    locales: Vec<LocalizeLocaleSpec>,
) -> Vec<LocalizeLocaleOutput> {
    if locales.is_empty() {
        return Vec::new();
    }
    ngrs_ngtsc::worker_pool().install(|| {
        locales
            .par_iter()
            .map(|spec| {
                let per_file: Vec<(VirtualFile, Vec<String>, u32)> = files
                    .par_iter()
                    .map(|vf| {
                        if !vf.content.contains("$localize") {
                            return (vf.clone(), Vec::new(), 0);
                        }
                        let res = translate_js_str(
                            &vf.content,
                            &spec.translations,
                            spec.is_source_locale,
                        );
                        (
                            VirtualFile {
                                path: vf.path.clone(),
                                content: res.code,
                            },
                            res.missing_ids,
                            res.translated_count,
                        )
                    })
                    .collect();

                let mut out_files = Vec::with_capacity(per_file.len());
                let mut all_missing = Vec::new();
                let mut total_count = 0u32;
                for (vf, missing, cnt) in per_file {
                    out_files.push(vf);
                    if !spec.is_source_locale {
                        for m in missing {
                            if !all_missing.contains(&m) {
                                all_missing.push(m);
                            }
                        }
                    }
                    total_count += cnt;
                }
                LocalizeLocaleOutput {
                    locale: spec.locale.clone(),
                    files: out_files,
                    missing_ids: all_missing,
                    translated_count: total_count,
                }
            })
            .collect()
    })
}

#[inline]
fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

#[inline]
fn utf8_char_width_at(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b < 0xE0 {
        2
    } else if b < 0xF0 {
        3
    } else {
        4
    }
}

fn translate_js_str(
    src: &str,
    translations: &HashMap<String, String>,
    is_source_locale: bool,
) -> LocalizeTranslateResult {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut missing_ids = Vec::new();
    let mut translated_count = 0u32;
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];

        // 1. Line comment `// ...`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&src[start..i]);
            continue;
        }

        // 2. Block comment `/* ... */`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = if i + 1 < len { i + 2 } else { len };
            out.push_str(&src[start..i]);
            continue;
        }

        // 3. Single or double quoted string `'...'` / `"..."`
        if b == b'\'' || b == b'"' {
            let end = skip_quoted_string(bytes, i);
            out.push_str(&src[i..end]);
            i = end;
            continue;
        }

        // 4. Plain template literal (not preceded by `$localize`)
        if b == b'`' {
            let end = skip_template_literal(src, i, translations, is_source_locale, &mut missing_ids, &mut translated_count, &mut out);
            i = end;
            continue;
        }

        // 5. Check for `$localize` identifier boundary (compare raw bytes to avoid slicing inside multi-byte UTF-8 like `ɵ`)
        if b == b'$'
            && i + 9 <= len
            && &bytes[i..i + 9] == b"$localize"
            && (i == 0 || !is_ident_char(bytes[i - 1]) && bytes[i - 1] != b'.')
            && (i + 9 == len || !is_ident_char(bytes[i + 9]))
        {
            let mut after = i + 9;
            while after < len && bytes[after].is_ascii_whitespace() {
                after += 1;
            }

            // Form A: `$localize` tagged template literal `` $localize`...` ``
            if after < len
                && bytes[after] == b'`'
                && let Some((end_idx, replacement)) = parse_and_translate_tagged_template(
                    src,
                    after,
                    translations,
                    is_source_locale,
                    &mut missing_ids,
                )
            {
                out.push_str(&replacement);
                translated_count += 1;
                i = end_idx;
                continue;
            }

            // Form B: `$localize(["...", ...], expr0, ...)` or `$localize(__makeTemplateObject([...], [...]), expr0, ...)`
            if after < len
                && bytes[after] == b'('
                && let Some((end_idx, replacement)) = parse_and_translate_call_form(
                    src,
                    after,
                    translations,
                    is_source_locale,
                    &mut missing_ids,
                )
            {
                out.push_str(&replacement);
                translated_count += 1;
                i = end_idx;
                continue;
            }
        }

        let ch = src[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8().max(1);
    }

    LocalizeTranslateResult {
        code: out,
        missing_ids,
        translated_count,
    }
}

fn skip_quoted_string(bytes: &[u8], start: usize) -> usize {
    let quote = bytes[start];
    let len = bytes.len();
    let mut i = start + 1;
    while i < len {
        if bytes[i] == b'\\' {
            if i + 1 < len {
                i = (i + 1 + utf8_char_width_at(bytes[i + 1])).min(len);
            } else {
                i += 1;
            }
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    len
}

/// Copies a non-`$localize` template literal while still translating any `$localize` calls nested
/// inside `${ ... }` interpolation expressions!
fn skip_template_literal(
    src: &str,
    start: usize,
    translations: &HashMap<String, String>,
    is_source_locale: bool,
    missing_ids: &mut Vec<String>,
    translated_count: &mut u32,
    out: &mut String,
) -> usize {
    let bytes = src.as_bytes();
    let len = bytes.len();
    out.push('`');
    let mut i = start + 1;
    while i < len {
        if bytes[i] == b'\\' {
            out.push('\\');
            if i + 1 < len {
                let ch = src[i + 1..].chars().next().unwrap_or('\0');
                out.push(ch);
                i += 1 + ch.len_utf8().max(1);
            } else {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'`' {
            out.push('`');
            return i + 1;
        }
        if bytes[i] == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
            let expr_start = i + 2;
            if let Some(close_brace) = find_matching_brace_end(bytes, expr_start) {
                out.push_str("${");
                let inner_expr = &src[expr_start..close_brace];
                if inner_expr.contains("$localize") {
                    let sub = translate_js_str(inner_expr, translations, is_source_locale);
                    out.push_str(&sub.code);
                    *translated_count += sub.translated_count;
                    for m in sub.missing_ids {
                        if !missing_ids.contains(&m) {
                            missing_ids.push(m);
                        }
                    }
                } else {
                    out.push_str(inner_expr);
                }
                out.push('}');
                i = close_brace + 1;
                continue;
            }
        }
        let ch = src[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8().max(1);
    }
    len
}

/// Finds the matching `}` for `${` starting right after `{`, balancing nested `{...}`, strings,
/// comments, and nested template literals.
fn find_matching_brace_end(bytes: &[u8], start_after_open_brace: usize) -> Option<usize> {
    let len = bytes.len();
    let mut depth = 1usize;
    let mut i = start_after_open_brace;
    while i < len {
        let b = bytes[i];
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = if i + 1 < len { i + 2 } else { len };
            continue;
        }
        if b == b'\'' || b == b'"' {
            i = skip_quoted_string(bytes, i);
            continue;
        }
        if b == b'`' {
            i = skip_raw_template(bytes, i);
            continue;
        }
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn skip_raw_template(bytes: &[u8], start_backtick: usize) -> usize {
    let len = bytes.len();
    let mut i = start_backtick + 1;
    while i < len {
        if bytes[i] == b'\\' {
            if i + 1 < len {
                i = (i + 1 + utf8_char_width_at(bytes[i + 1])).min(len);
            } else {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'`' {
            return i + 1;
        }
        if bytes[i] == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
            if let Some(close_brace) = find_matching_brace_end(bytes, i + 2) {
                i = close_brace + 1;
                continue;
            }
            return len;
        }
        i += 1;
    }
    len
}

fn parse_and_translate_tagged_template(
    src: &str,
    backtick_idx: usize,
    translations: &HashMap<String, String>,
    is_source_locale: bool,
    missing_ids: &mut Vec<String>,
) -> Option<(usize, String)> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = backtick_idx + 1;
    let mut parts: Vec<String> = Vec::new();
    let mut exprs: Vec<String> = Vec::new();
    let mut cur_part = String::new();

    while i < len {
        if bytes[i] == b'\\' {
            if i + 1 < len {
                cur_part.push('\\');
                let ch = src[i + 1..].chars().next().unwrap_or('\0');
                cur_part.push(ch);
                i += 1 + ch.len_utf8().max(1);
            } else {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'`' {
            parts.push(cur_part);
            let translated = render_localized_parts_and_exprs(
                &parts,
                &exprs,
                translations,
                is_source_locale,
                missing_ids,
            );
            return Some((i + 1, translated));
        }
        if bytes[i] == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
            let close_brace = find_matching_brace_end(bytes, i + 2)?;
            parts.push(std::mem::take(&mut cur_part));
            let raw_expr = &src[i + 2..close_brace];
            let translated_expr = if raw_expr.contains("$localize") {
                let sub = translate_js_str(raw_expr, translations, is_source_locale);
                for m in sub.missing_ids {
                    if !missing_ids.contains(&m) {
                        missing_ids.push(m);
                    }
                }
                sub.code
            } else {
                raw_expr.to_owned()
            };
            exprs.push(translated_expr);
            i = close_brace + 1;
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or('\0');
        cur_part.push(ch);
        i += ch.len_utf8().max(1);
    }
    None
}

/// Parses `$localize(["...", "..."], expr0, expr1)` or
/// `$localize(__makeTemplateObject(["..."], ["..."]), expr0, expr1)`.
fn parse_and_translate_call_form(
    src: &str,
    open_paren_idx: usize,
    translations: &HashMap<String, String>,
    is_source_locale: bool,
    missing_ids: &mut Vec<String>,
) -> Option<(usize, String)> {
    let bytes = src.as_bytes();
    let close_paren = find_matching_delim_end(bytes, open_paren_idx + 1, b'(', b')')?;
    let args_slice = &src[open_paren_idx + 1..close_paren];
    let top_args = split_top_level_comma_args(args_slice);
    if top_args.is_empty() {
        return None;
    }

    let first_arg = top_args[0].trim();
    let array_slice = if first_arg.starts_with('[') && first_arg.ends_with(']') {
        first_arg
    } else if let Some(open_p) = first_arg.find('(')
        && first_arg[..open_p].contains("makeTemplateObject")
        && first_arg.ends_with(')')
    {
        let inner = &first_arg[open_p + 1..first_arg.len() - 1];
        let inner_args = split_top_level_comma_args(inner);
        inner_args.first().copied()?.trim()
    } else {
        return None;
    };

    if !(array_slice.starts_with('[') && array_slice.ends_with(']')) {
        return None;
    }
    let elem_strs = split_top_level_comma_args(&array_slice[1..array_slice.len() - 1]);
    let mut parts = Vec::with_capacity(elem_strs.len());
    for elem in elem_strs {
        let t = elem.trim();
        if t.is_empty() {
            continue;
        }
        parts.push(unescape_js_string_literal_for_template(t)?);
    }
    let exprs: Vec<String> = top_args[1..]
        .iter()
        .map(|e| {
            let trimmed = e.trim();
            if trimmed.contains("$localize") {
                let sub = translate_js_str(trimmed, translations, is_source_locale);
                for m in sub.missing_ids {
                    if !missing_ids.contains(&m) {
                        missing_ids.push(m);
                    }
                }
                sub.code
            } else {
                trimmed.to_owned()
            }
        })
        .collect();

    if parts.len() != exprs.len() + 1 {
        return None;
    }

    let rendered = render_localized_parts_and_exprs(
        &parts,
        &exprs,
        translations,
        is_source_locale,
        missing_ids,
    );
    Some((close_paren + 1, rendered))
}

fn find_matching_delim_end(bytes: &[u8], start_after_open: usize, open_ch: u8, close_ch: u8) -> Option<usize> {
    let len = bytes.len();
    let mut depth = 1usize;
    let mut i = start_after_open;
    while i < len {
        let b = bytes[i];
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = if i + 1 < len { i + 2 } else { len };
            continue;
        }
        if b == b'\'' || b == b'"' {
            i = skip_quoted_string(bytes, i);
            continue;
        }
        if b == b'`' {
            i = skip_raw_template(bytes, i);
            continue;
        }
        if b == open_ch {
            depth += 1;
        } else if b == close_ch {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn split_top_level_comma_args(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut seg_start = 0usize;
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];
        if b == b'\'' || b == b'"' {
            i = skip_quoted_string(bytes, i);
            continue;
        }
        if b == b'`' {
            i = skip_raw_template(bytes, i);
            continue;
        }
        match b {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            b',' if paren == 0 && bracket == 0 && brace == 0 => {
                out.push(&s[seg_start..i]);
                seg_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = &s[seg_start..];
    if !tail.trim().is_empty() || !out.is_empty() {
        out.push(tail);
    }
    out
}

fn unescape_js_string_literal_for_template(lit: &str) -> Option<String> {
    let bytes = lit.as_bytes();
    if bytes.len() < 2 {
        return None;
    }
    let q = bytes[0];
    if (q != b'\'' && q != b'"') || bytes[bytes.len() - 1] != q {
        return None;
    }
    let inner = &lit[1..lit.len() - 1];
    let mut out = String::with_capacity(inner.len() + 4);
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '`' {
            out.push_str("\\`");
        } else if c == '\\' {
            if let Some(nc) = chars.next() {
                if nc == '\'' || nc == '"' {
                    out.push(nc);
                } else {
                    out.push('\\');
                    out.push(nc);
                }
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Parses Angular's leading `:meaning|description@@id:` metadata block from `part0`, returning
/// `(custom_id_opt, clean_text)`.
fn extract_leading_meta_block(part0: &str) -> (Option<String>, String) {
    let Some(after_first_colon) = part0.strip_prefix(':') else {
        return (None, part0.to_owned());
    };
    let bytes = after_first_colon.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b':' {
            let meta = &after_first_colon[..i];
            let body = &after_first_colon[i + 1..];
            let custom_id = meta.rfind("@@").map(|idx| meta[idx + 2..].to_owned());
            return (custom_id, body.to_owned());
        }
        i += 1;
    }
    (None, part0.to_owned())
}

/// Parses optional leading `:PLACEHOLDER_NAME:` metadata from subsequent template parts (`parts[1..]`).
fn extract_placeholder_meta(part: &str, default_index: usize) -> (String, String) {
    if let Some(after_colon) = part.strip_prefix(':')
        && let Some(end_colon) = after_colon.find(':')
    {
        let ph_name = &after_colon[..end_colon];
        if !ph_name.is_empty()
            && ph_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return (ph_name.to_owned(), after_colon[end_colon + 1..].to_owned());
        }
    }
    (format!("PH_{default_index}"), part.to_owned())
}

fn escape_for_backtick_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            out.push('\\');
            let ch = s[i + 1..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += 1 + ch.len_utf8().max(1);
            continue;
        }
        if bytes[i] == b'`' {
            out.push_str("\\`");
            i += 1;
            continue;
        }
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            out.push_str("\\${");
            i += 2;
            continue;
        }
        let ch = s[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8().max(1);
    }
    out
}

fn render_localized_parts_and_exprs(
    parts: &[String],
    exprs: &[String],
    translations: &HashMap<String, String>,
    is_source_locale: bool,
    missing_ids: &mut Vec<String>,
) -> String {
    if parts.is_empty() {
        return "``".to_owned();
    }
    let (custom_id_opt, first_clean) = extract_leading_meta_block(&parts[0]);
    let mut clean_parts = Vec::with_capacity(parts.len());
    clean_parts.push(first_clean);

    let mut named_exprs: HashMap<String, &str> = HashMap::with_capacity(exprs.len() * 2);
    let mut ph_names = Vec::with_capacity(exprs.len());
    for (idx, part) in parts.iter().enumerate().skip(1) {
        let (ph_name, rest) = extract_placeholder_meta(part, idx - 1);
        if let Some(expr) = exprs.get(idx - 1) {
            named_exprs.insert(ph_name.clone(), expr.as_str());
            named_exprs.insert(format!("PH_{}", idx - 1), expr.as_str());
            named_exprs.insert((idx - 1).to_string(), expr.as_str());
        }
        ph_names.push(ph_name);
        clean_parts.push(rest);
    }

    // Build fallback source message and default message ID when no `@@id` was specified
    let mut source_fallback = String::new();
    let mut default_id_key = String::new();
    for (idx, cp) in clean_parts.iter().enumerate() {
        source_fallback.push_str(cp);
        default_id_key.push_str(cp);
        if let Some(expr) = exprs.get(idx) {
            source_fallback.push_str("${");
            source_fallback.push_str(expr);
            source_fallback.push('}');
            default_id_key.push_str("{$");
            default_id_key.push_str(&ph_names[idx]);
            default_id_key.push('}');
        }
    }

    if is_source_locale {
        return format!("`{source_fallback}`");
    }

    let msg_id = custom_id_opt.unwrap_or(default_id_key);
    let Some(translated) = translations.get(&msg_id) else {
        if !missing_ids.contains(&msg_id) {
            missing_ids.push(msg_id);
        }
        return format!("`{source_fallback}`");
    };

    // Substitute `{$NAME}`, `{{0}}`, or `{NAME}` (ARB) placeholders by name or sequential order
    let t_bytes = translated.as_bytes();
    let t_len = t_bytes.len();
    let mut out = String::with_capacity(t_len + 32);
    out.push('`');
    let mut pos_idx = 0usize;
    let mut k = 0usize;

    while k < t_len {
        // `{$NAME}`
        if t_bytes[k] == b'{'
            && k + 2 < t_len
            && t_bytes[k + 1] == b'$'
            && let Some(rel_close) = translated[k + 2..].find('}')
        {
            let name = translated[k + 2..k + 2 + rel_close].trim();
            let chosen = named_exprs
                .get(name)
                .copied()
                .or_else(|| exprs.get(pos_idx).map(String::as_str))
                .unwrap_or("");
            pos_idx += 1;
            out.push_str("${");
            out.push_str(chosen);
            out.push('}');
            k += 2 + rel_close + 1;
            continue;
        }
        // `{{0}}` or `{{NAME}}`
        if t_bytes[k] == b'{'
            && k + 3 < t_len
            && t_bytes[k + 1] == b'{'
            && let Some(rel_close) = translated[k + 2..].find("}}")
        {
            let name = translated[k + 2..k + 2 + rel_close].trim();
            if let Some(chosen) = named_exprs
                .get(name)
                .copied()
                .or_else(|| exprs.get(pos_idx).map(String::as_str))
            {
                pos_idx += 1;
                out.push_str("${");
                out.push_str(chosen);
                out.push('}');
                k += 2 + rel_close + 2;
                continue;
            }
        }
        // ARB `{NAME}` when `NAME` matches a known placeholder name in `named_exprs`
        if t_bytes[k] == b'{'
            && let Some(rel_close) = translated[k + 1..].find('}')
        {
            let cand_name = translated[k + 1..k + 1 + rel_close].trim();
            if !cand_name.is_empty()
                && let Some(&chosen) = named_exprs.get(cand_name)
            {
                pos_idx += 1;
                out.push_str("${");
                out.push_str(chosen);
                out.push('}');
                k += 1 + rel_close + 1;
                continue;
            }
        }

        // Literal `${` inside translated message -> escape as `\${` without splitting `$` and `{`
        if t_bytes[k] == b'$' && k + 1 < t_len && t_bytes[k + 1] == b'{' {
            out.push_str("\\${");
            k += 2;
            continue;
        }

        // Regular literal character inside translated message -> escape backticks and `${`
        let next_brace = translated[k..].find('{').map_or(t_len, |r| k + r);
        let seg_end = if next_brace == k {
            k + 1
        } else if next_brace > k && t_bytes[next_brace - 1] == b'$' {
            if next_brace - 1 > k {
                next_brace - 1
            } else {
                next_brace + 1
            }
        } else {
            next_brace
        };
        out.push_str(&escape_for_backtick_literal(&translated[k..seg_end]));
        k = seg_end;
    }

    out.push('`');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_nested_object_literal_interpolations_reordered_placeholders_and_call_forms() {
        let mut vi = HashMap::new();
        vi.insert(
            "welcomeCard".to_owned(),
            "Ngày {$DATE}, xin chào {$USER}!".to_owned(),
        );
        vi.insert("libBtn".to_owned(), "Lưu ({$COUNT})".to_owned());

        let js = r#"
// $localize`:@@ignoredInComment:Do not touch`
const a = $localize`:meaning|desc@@welcomeCard:Hello ${formatUser({ name: "Ada", meta: { admin: true } })}:USER: on ${getDate()}:DATE:!`;
const b = $localize([":@@libBtn:Save (", "):COUNT:"], items.filter(x => x.ok).length);
"#;

        let res = translate_js_str(js, &vi, false);
        assert_eq!(res.translated_count, 2);
        assert!(res.missing_ids.is_empty());
        assert!(
            res.code.contains(
                r#"const a = `Ngày ${getDate()}, xin chào ${formatUser({ name: "Ada", meta: { admin: true } })}!`;"#
            ),
            "actual: {}",
            res.code
        );
        assert!(
            res.code
                .contains("const b = `Lưu (${items.filter(x => x.ok).length})`;"),
            "actual: {}",
            res.code
        );
    }

    #[test]
    fn handles_dollar_adjacent_to_multibyte_utf8_and_escaped_unicode_without_panicking() {
        let mut vi = HashMap::new();
        vi.insert("helloId".to_owned(), "Xin chào {$NAME} — `thử` ${ok}".to_owned());

        // Exact repro class: `$` followed within < 9 bytes by `'ɵ'` (2-byte UTF-8), `'ệ'` (3-byte),
        // `'🎉'` (4-byte emoji), plus `\ɵ` inside template literals and quoted strings!
        let js = concat!(
            "const $ɵ = 1; const $aɵb = 2; const $locɵ = 3; const $localiɵ = 4;\n",
            "const $việ = 5; const $e🎉 = 6;\n",
            "const tplEsc = `ok\\ɵ \\🎉 \\ệ ${$localize`:@@helloId:Hi ${userName}:NAME:!`}`;\n",
            "const strEsc = \"quote \\ɵ $localize`ignored`\";\n",
            "const prop = obj.$localize`:@@ignoredProp:Stay`;\n",
            "const pref = my$localize`:@@ignoredPref:Stay`;\n",
            "const missing = $localize`:@@missingKey:Fallback ${x}:VAL:`;\n",
        );

        let res = translate_js_str(js, &vi, false);
        assert_eq!(res.translated_count, 2);
        assert_eq!(res.missing_ids, vec!["missingKey".to_owned()]);
        assert!(res.code.contains("const $ɵ = 1;"));
        assert!(res.code.contains("const $localiɵ = 4;"));
        assert!(res.code.contains("`Xin chào ${userName} — \\`thử\\` \\${ok}`"));
        assert!(res.code.contains("obj.$localize`:@@ignoredProp:Stay`"));
        assert!(res.code.contains("my$localize`:@@ignoredPref:Stay`"));
        assert!(res.code.contains("const missing = `Fallback ${x}`;"));

        // Source-locale mode strips metadata without requiring translation lookup
        let src_res = translate_js_str(js, &HashMap::new(), true);
        assert_eq!(src_res.translated_count, 2);
        assert!(src_res.missing_ids.is_empty());
        assert!(src_res.code.contains("`Hi ${userName}!`"));
        assert!(src_res.code.contains("const missing = `Fallback ${x}`;"));
    }

    #[test]
    fn translates_parallel_bundles_with_angular_theta_symbols_make_template_object_and_arb_placeholders() {
        let mut fr = HashMap::new();
        fr.insert("nav.title".to_owned(), "Tableau ({COUNT})".to_owned());
        fr.insert("indexed".to_owned(), "B={{1}} A={{0}}".to_owned());

        let files: Vec<VirtualFile> = (0..12)
            .map(|idx| VirtualFile {
                path: format!("chunk-{idx}.js"),
                content: format!(
                    "function Cmp{idx}() {{}} Cmp{idx}.ɵcmp = 1; const $ɵ{idx} = 0;\n\
                     export const t{idx} = $localize(__makeTemplateObject([\":@@nav.title:Board (\", \":COUNT:)\"], [\":@@nav.title:Board (\", \":COUNT:)\"]), count{idx});\n\
                     export const r{idx} = $localize`:@@indexed:A=${{a{idx}}} B=${{b{idx}}}`;\n"
                ),
            })
            .collect();

        let out = translate_localize_bundles(
            files,
            vec![
                LocalizeLocaleSpec {
                    locale: "en-US".to_owned(),
                    is_source_locale: true,
                    translations: HashMap::new(),
                },
                LocalizeLocaleSpec {
                    locale: "fr".to_owned(),
                    is_source_locale: false,
                    translations: fr,
                },
            ],
        );

        assert_eq!(out.len(), 2);
        assert_eq!(out[0].translated_count, 24);
        assert!(out[0].missing_ids.is_empty());
        assert!(out[0].files[0].content.contains("`Board (${count0})`"));

        assert_eq!(out[1].translated_count, 24);
        assert!(out[1].missing_ids.is_empty());
        assert!(out[1].files[5].content.contains("`Tableau (${count5})`"));
        assert!(out[1].files[5].content.contains("`B=${b5} A=${a5}`"));
    }
}
