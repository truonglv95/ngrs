//! Port of `@angular/compiler/src/shadow_css.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/shadow_css.ts`

use std::borrow::Cow;
use std::collections::HashSet;

use crate::util::namespace_css_variable;

const POLYFILL_HOST: &str = "-shadowcsshost";
const POLYFILL_HOST_CONTEXT: &str = "-shadowcsscontext";
const POLYFILL_HOST_NO_COMBINATOR: &str = "-shadowcsshost-no-combinator";

const COMMENT_PLACEHOLDER: &str = "%COMMENT%";
const BLOCK_PLACEHOLDER: &str = "%BLOCK%";

const COMMA_IN_PLACEHOLDER: &str = "%COMMA_IN_PLACEHOLDER%";
const SEMI_IN_PLACEHOLDER: &str = "%SEMI_IN_PLACEHOLDER%";
const COLON_IN_PLACEHOLDER: &str = "%COLON_IN_PLACEHOLDER%";
const LBRACE_IN_PLACEHOLDER: &str = "%LBRACE_IN_PLACEHOLDER%";
const RBRACE_IN_PLACEHOLDER: &str = "%RBRACE_IN_PLACEHOLDER%";

const SCOPED_AT_RULE_IDENTIFIERS: &[&str] = &[
    "@media",
    "@supports",
    "@document",
    "@layer",
    "@container",
    "@scope",
    "@starting-style",
];

fn is_animation_keyword(s: &str) -> bool {
    matches!(
        s,
        // global values
        "inherit"
            | "initial"
            | "revert"
            | "unset"
            // animation-direction
            | "alternate"
            | "alternate-reverse"
            | "normal"
            | "reverse"
            // animation-fill-mode
            | "backwards"
            | "both"
            | "forwards"
            | "none"
            // animation-play-state
            | "paused"
            | "running"
            // animation-timing-function
            | "ease"
            | "ease-in"
            | "ease-in-out"
            | "ease-out"
            | "linear"
            | "step-start"
            | "step-end"
            // `steps()` function
            | "end"
            | "jump-both"
            | "jump-end"
            | "jump-none"
            | "jump-start"
            | "start"
    )
}

/// Limited shim for `ShadowDOM` CSS styling tailored to Angular's ViewEncapsulation.Emulated.
#[derive(Debug, Clone)]
pub struct ShadowCss {
    pub strict_styling: bool,
}

impl Default for ShadowCss {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Default)]
struct ScopeState {
    safe_selector: Option<SafeSelector>,
    should_scope_indicator: bool,
}

impl ShadowCss {
    pub fn new() -> Self {
        Self {
            strict_styling: true,
        }
    }

    pub fn with_strict_styling(strict_styling: bool) -> Self {
        Self { strict_styling }
    }

    /// Shim `css_text` with the given `selector` (content attribute) and `host_selector` (host attribute).
    pub fn shim_css_text(&self, css_text: &str, selector: &str, host_selector: &str) -> String {
        let mut comments: Vec<String> = Vec::new();
        let has_comment_syntax =
            css_text.contains("/*") || css_text.contains(COMMENT_PLACEHOLDER);
        let css_without_comments: Cow<'_, str> = if has_comment_syntax {
            Cow::Owned(extract_comments_with_placeholders(css_text, &mut comments))
        } else {
            Cow::Borrowed(css_text)
        };

        let mut state = ScopeState::default();
        let scoped_css_text =
            self.scope_css_text(&css_without_comments, selector, host_selector, &mut state);

        if has_comment_syntax {
            restore_comment_placeholders(&scoped_css_text, &comments)
        } else {
            scoped_css_text
        }
    }

    fn scope_css_text(
        &self,
        css_text: &str,
        scope_selector: &str,
        host_selector: &str,
        state: &mut ScopeState,
    ) -> String {
        let has_host_syntax = find_ascii_ci(css_text, ":host").is_some()
            || find_ascii_ci(css_text, POLYFILL_HOST).is_some()
            || find_ascii_ci(css_text, POLYFILL_HOST_CONTEXT).is_some();
        let mut css: Cow<'_, str> = if has_host_syntax {
            let mut host_css = self.insert_polyfill_host_in_css_text(css_text);
            if find_ascii_ci(&host_css, POLYFILL_HOST).is_some() {
                host_css = self.convert_colon_host(&host_css);
            }
            if find_ascii_ci(&host_css, POLYFILL_HOST_CONTEXT).is_some() {
                host_css = self.convert_colon_host_context(&host_css);
            }
            Cow::Owned(host_css)
        } else {
            Cow::Borrowed(css_text)
        };
        if !scope_selector.is_empty() {
            if find_ascii_ci(&css, "keyframes").is_some() {
                css = Cow::Owned(self.scope_keyframes_related_css(&css, scope_selector));
            }
            css = Cow::Owned(self.scope_selectors(&css, scope_selector, host_selector, state));
        }
        js_trim(&css).to_string()
    }

    fn scope_keyframes_related_css(&self, css_text: &str, scope_selector: &str) -> String {
        let mut unscoped_keyframes_set = HashSet::new();
        let scoped_keyframes_css_text = process_rules(css_text, |rule| {
            self.scope_local_keyframe_declarations(rule, scope_selector, &mut unscoped_keyframes_set)
        });
        if unscoped_keyframes_set.is_empty() {
            return scoped_keyframes_css_text;
        }
        process_rules(&scoped_keyframes_css_text, |rule| {
            self.scope_animation_rule(rule, scope_selector, &unscoped_keyframes_set)
        })
    }

    fn scope_local_keyframe_declarations(
        &self,
        rule: CssRule,
        scope_selector: &str,
        unscoped_keyframes_set: &mut HashSet<String>,
    ) -> CssRule {
        let selector = if let Some((start, quote, keyframe_name, end_spaces)) =
            match_keyframe_selector(&rule.selector)
        {
            unscoped_keyframes_set.insert(unescape_quotes(keyframe_name, !quote.is_empty()));
            format!("{start}{quote}{scope_selector}_{keyframe_name}{quote}{end_spaces}")
        } else {
            rule.selector
        };
        CssRule::new(selector, rule.content, rule.is_block)
    }

    fn scope_animation_keyframe(
        &self,
        keyframe: &str,
        scope_selector: &str,
        unscoped_keyframes_set: &HashSet<String>,
    ) -> String {
        let Some((spaces1, quote, name, spaces2)) = match_keyframe_ident(keyframe) else {
            return keyframe.to_string();
        };
        let is_quoted = !quote.is_empty();
        let prefix = if unscoped_keyframes_set.contains(&unescape_quotes(name, is_quoted)) {
            format!("{scope_selector}_")
        } else {
            String::new()
        };
        format!("{spaces1}{quote}{prefix}{name}{quote}{spaces2}")
    }

    fn scope_animation_rule(
        &self,
        rule: CssRule,
        scope_selector: &str,
        unscoped_keyframes_set: &HashSet<String>,
    ) -> CssRule {
        let content =
            self.replace_animation_shorthand(&rule.content, scope_selector, unscoped_keyframes_set);
        let content =
            self.replace_animation_name(&content, scope_selector, unscoped_keyframes_set);
        CssRule::new(rule.selector, content, rule.is_block)
    }

    fn replace_animation_shorthand(
        &self,
        content: &str,
        scope_selector: &str,
        unscoped_keyframes_set: &HashSet<String>,
    ) -> String {
        let mut out = String::with_capacity(content.len());
        let mut pos = 0;
        while pos < content.len() {
            if let Some((start_prefix, decls, next_pos)) =
                match_animation_prop_at(content, pos, false)
            {
                out.push_str(start_prefix);
                out.push_str(&self.scope_animation_declarations(
                    decls,
                    scope_selector,
                    unscoped_keyframes_set,
                ));
                pos = next_pos;
            } else {
                let ch = content[pos..].chars().next().unwrap();
                out.push(ch);
                pos += ch.len_utf8();
            }
        }
        out
    }

    fn scope_animation_declarations(
        &self,
        decls: &str,
        scope_selector: &str,
        unscoped_keyframes_set: &HashSet<String>,
    ) -> String {
        // Matches: /(^|\s+|,)(?:(?:(['"])((?:\\\\|\\\2|(?!\2).)+)\2)|(-?[A-Za-z][\w\-]*))(?=[,\s]|$)/g
        let mut out = String::with_capacity(decls.len());
        let mut pos = 0;
        while pos < decls.len() {
            if let Some((leading, quoted, unquoted, next_pos)) =
                match_animation_decl_keyframe_at(decls, pos)
            {
                if let Some((quote, q_name)) = quoted {
                    let wrapped = format!("{quote}{q_name}{quote}");
                    out.push_str(leading);
                    out.push_str(&self.scope_animation_keyframe(
                        &wrapped,
                        scope_selector,
                        unscoped_keyframes_set,
                    ));
                } else if let Some(non_quoted) = unquoted {
                    if is_animation_keyword(non_quoted) {
                        out.push_str(&decls[pos..next_pos]);
                    } else {
                        out.push_str(leading);
                        out.push_str(&self.scope_animation_keyframe(
                            non_quoted,
                            scope_selector,
                            unscoped_keyframes_set,
                        ));
                    }
                }
                pos = next_pos;
            } else {
                let ch = decls[pos..].chars().next().unwrap();
                out.push(ch);
                pos += ch.len_utf8();
            }
        }
        out
    }

    fn replace_animation_name(
        &self,
        content: &str,
        scope_selector: &str,
        unscoped_keyframes_set: &HashSet<String>,
    ) -> String {
        let mut out = String::with_capacity(content.len());
        let mut pos = 0;
        while pos < content.len() {
            if let Some((start_prefix, comma_separated, next_pos)) =
                match_animation_prop_at(content, pos, true)
            {
                out.push_str(start_prefix);
                let scoped = comma_separated
                    .split(',')
                    .map(|kf| {
                        self.scope_animation_keyframe(kf, scope_selector, unscoped_keyframes_set)
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                out.push_str(&scoped);
                pos = next_pos;
            } else {
                let ch = content[pos..].chars().next().unwrap();
                out.push(ch);
                pos += ch.len_utf8();
            }
        }
        out
    }

    fn convert_colon_host(&self, css_text: &str) -> String {
        // Matches `_cssColonHostRe = /-shadowcsshost(?:\((${_level2Parens})\))?([^,{]*)/gim`
        let mut out = String::with_capacity(css_text.len());
        let mut pos = 0;
        while pos < css_text.len() {
            if starts_with_ascii_ci(&css_text[pos..], POLYFILL_HOST) {
                let after_host = pos + POLYFILL_HOST.len();
                let (host_selectors, other_start) =
                    if let Some((inner, consumed)) = match_paren_suffix(&css_text[after_host..]) {
                        (Some(inner), after_host + consumed)
                    } else {
                        (None, after_host)
                    };
                let other_end = css_text[other_start..]
                    .find([',', '{'])
                    .map_or(css_text.len(), |i| other_start + i);
                let other_selectors = &css_text[other_start..other_end];

                if let Some(hs) = host_selectors
                    && !hs.is_empty()
                {
                    let parts = split_on_top_level_commas(hs, true);
                    if parts.len() > 1 {
                        out.push_str(":host(");
                        out.push_str(hs);
                        out.push(')');
                        out.push_str(other_selectors);
                        pos = other_end;
                        continue;
                    }
                    let trimmed = js_trim(parts[0]);
                    if !trimmed.is_empty() {
                        out.push_str(POLYFILL_HOST_NO_COMBINATOR);
                        out.push_str(&replace_first_exact(trimmed, POLYFILL_HOST, ""));
                        out.push_str(other_selectors);
                        pos = other_end;
                        continue;
                    }
                }
                out.push_str(POLYFILL_HOST_NO_COMBINATOR);
                out.push_str(other_selectors);
                pos = other_end;
            } else {
                let ch = css_text[pos..].chars().next().unwrap();
                out.push(ch);
                pos += ch.len_utf8();
            }
        }
        out
    }

    fn convert_colon_host_context(&self, css_text: &str) -> String {
        split_on_top_level_commas(css_text, false)
            .into_iter()
            .map(|part| self.convert_colon_host_context_in_selector_part(part))
            .collect::<Vec<_>>()
            .join(",")
    }

    fn convert_colon_host_context_in_selector_part(&self, css_text: &str) -> String {
        // Matches `_cssColonHostContextReGlobal = /(:(where|is)\()?(-shadowcsscontext(?:\((...)\))([^{]*))/gim`
        let mut out = String::with_capacity(css_text.len());
        let mut pos = 0;
        while pos < css_text.len() {
            if let Some((pseudo_prefix, full_match, next_pos)) =
                match_colon_host_context_at(css_text, pos)
            {
                let mut context_selector_groups: Vec<Vec<String>> = vec![vec![]];
                let mut selector_text = full_match.to_string();

                while let Some(start_idx) = find_ascii_ci(&selector_text, POLYFILL_HOST_CONTEXT) {
                    let after_prefix =
                        &selector_text[start_idx + POLYFILL_HOST_CONTEXT.len()..];
                    if !after_prefix.starts_with('(') {
                        selector_text = after_prefix.to_string();
                        continue;
                    }

                    let mut new_context_selectors: Vec<String> = Vec::new();
                    let mut end_index = 0usize;
                    for sel in split_on_top_level_commas(&after_prefix[1..], true) {
                        end_index += sel.len() + 1;
                        let trimmed = js_trim(sel);
                        if !trimmed.is_empty() {
                            new_context_selectors.push(trimmed.to_string());
                        }
                    }

                    let groups_len = context_selector_groups.len();
                    repeat_groups(&mut context_selector_groups, new_context_selectors.len());
                    for (i, new_sel) in new_context_selectors.iter().enumerate() {
                        for j in 0..groups_len {
                            context_selector_groups[j + i * groups_len].push(new_sel.clone());
                        }
                    }

                    selector_text = after_prefix
                        .get(end_index + 1..)
                        .unwrap_or("")
                        .to_string();
                }

                let combined = context_selector_groups
                    .into_iter()
                    .map(|cs| combine_host_context_selectors(cs, &selector_text, pseudo_prefix))
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&combined);
                pos = next_pos;
            } else {
                let ch = css_text[pos..].chars().next().unwrap();
                out.push(ch);
                pos += ch.len_utf8();
            }
        }
        out
    }

    fn scope_selectors(
        &self,
        css_text: &str,
        scope_selector: &str,
        host_selector: &str,
        state: &mut ScopeState,
    ) -> String {
        process_rules(css_text, |rule| {
            let mut selector = rule.selector;
            let mut content = rule.content;
            if !selector.starts_with('@') {
                if rule.is_block {
                    let selector_parts = split_selector(&selector);
                    let contains_deep = selector_parts.iter().any(|p| contains_shadow_deep(p));

                    selector = self.scope_selector(
                        &selector,
                        scope_selector,
                        host_selector,
                        true,
                        state,
                    );

                    content = if !contains_deep && content.contains('{') {
                        self.scope_selectors(&content, scope_selector, host_selector, state)
                    } else {
                        self.strip_scoping_selectors(&content)
                    };
                }
            } else if SCOPED_AT_RULE_IDENTIFIERS
                .iter()
                .any(|at_rule| selector.starts_with(at_rule))
            {
                content = self.scope_selectors(&content, scope_selector, host_selector, state);
            } else if selector.starts_with("@font-face") || selector.starts_with("@page") {
                content = self.strip_scoping_selectors(&content);
            }
            CssRule::new(selector, content, rule.is_block)
        })
    }

    fn strip_scoping_selectors(&self, css_text: &str) -> String {
        process_rules(css_text, |rule| {
            let s = replace_shadow_deep_selectors(&rule.selector, " ");
            let s = replace_first_polyfill_host_no_combinator(&s, " ");
            CssRule::new(s, rule.content, rule.is_block)
        })
    }

    fn scope_selector(
        &self,
        selector: &str,
        scope_selector: &str,
        host_selector: &str,
        is_parent_selector: bool,
        state: &mut ScopeState,
    ) -> String {
        split_selector(selector)
            .into_iter()
            .map(|part| {
                let deep_parts = split_shadow_deep_selectors(part);
                let mut iter = deep_parts.into_iter();
                let shallow_part = iter.next().unwrap_or("");
                let scoped_shallow = if self.selector_needs_scoping(shallow_part, scope_selector) {
                    self.apply_selector_scope(
                        shallow_part,
                        scope_selector,
                        host_selector,
                        is_parent_selector,
                        state,
                    )
                } else {
                    shallow_part.to_string()
                };
                let mut out = vec![scoped_shallow];
                out.extend(iter.map(str::to_string));
                out.join(" ")
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn selector_needs_scoping(&self, selector: &str, scope_selector: &str) -> bool {
        !matches_scope_matcher(selector, scope_selector)
    }

    fn apply_simple_selector_scope(
        &self,
        selector: &str,
        scope_selector: &str,
        host_selector: &str,
    ) -> String {
        if find_ascii_ci(selector, POLYFILL_HOST).is_some() {
            let replace_by = format!("[{host_selector}]");
            let mut result = selector.to_string();
            while let Some((idx, end_idx, sel_part)) =
                find_polyfill_host_no_combinator_part(&result)
            {
                let split_at = sel_part
                    .find([':', ')'])
                    .unwrap_or(sel_part.len());
                let before = &sel_part[..split_at];
                let after = &sel_part[split_at..];
                let replacement = format!("{before}{replace_by}{after}");
                result.replace_range(idx..end_idx, &replacement);
            }
            return replace_all_ascii_ci(&result, POLYFILL_HOST, &replace_by);
        }
        format!("{scope_selector} {selector}")
    }

    fn apply_selector_scope(
        &self,
        selector: &str,
        scope_selector: &str,
        host_selector: &str,
        is_parent_selector: bool,
        state: &mut ScopeState,
    ) -> String {
        let normalized_scope = replace_is_attr(scope_selector);
        let attr_name = format!("[{normalized_scope}]");

        let selector_owned: String;
        let working_selector: &str = if is_parent_selector {
            let safe = SafeSelector::new(selector);
            if safe.has_placeholders() {
                selector_owned = safe.content().to_string();
                state.safe_selector = Some(safe);
                &selector_owned
            } else {
                state.safe_selector = None;
                selector
            }
        } else {
            selector
        };

        let has_host = working_selector.contains(POLYFILL_HOST_NO_COMBINATOR);
        if is_parent_selector || state.should_scope_indicator {
            state.should_scope_indicator = !has_host;
        }

        let mut scoped_selector = String::with_capacity(working_selector.len() + 16);
        let mut start_index = 0usize;
        let mut scan_pos = 0usize;

        while scan_pos < working_selector.len() {
            if let Some((sep_char, match_end)) = match_combinator_sep(working_selector, scan_pos) {
                let part = &working_selector[start_index..scan_pos];

                // Escaped hex value followed by space and another hex char (e.g. `.\fc ber`)
                if state.safe_selector.is_some()
                    && contains_esc_placeholder(part)
                    && working_selector
                        .as_bytes()
                        .get(scan_pos + 1)
                        .is_some_and(u8::is_ascii_hexdigit)
                {
                    scan_pos = match_end;
                    continue;
                }

                let scoped_part = self.pseudo_function_aware_scope_selector_part(
                    part,
                    &normalized_scope,
                    host_selector,
                    &attr_name,
                    state,
                );
                scoped_selector.push_str(&scoped_part);
                scoped_selector.push(' ');
                scoped_selector.push(sep_char);
                scoped_selector.push(' ');
                start_index = match_end;
                scan_pos = match_end;
            } else {
                scan_pos += working_selector[scan_pos..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            }
        }

        let tail = &working_selector[start_index..];
        scoped_selector.push_str(&self.pseudo_function_aware_scope_selector_part(
            tail,
            &normalized_scope,
            host_selector,
            &attr_name,
            state,
        ));

        match &state.safe_selector {
            Some(safe) => safe.restore_owned(scoped_selector),
            None => scoped_selector,
        }
    }

    fn pseudo_function_aware_scope_selector_part(
        &self,
        selector_part: &str,
        scope_selector: &str,
        host_selector: &str,
        attr_name: &str,
        state: &mut ScopeState,
    ) -> String {
        if !selector_part.is_empty() && match_where_or_is_prefix(selector_part).is_some() {
            let pseudo_parts = collect_outer_where_is_parts(selector_part);
            let joined_len: usize = pseudo_parts.iter().map(|s| s.len()).sum();
            if joined_len == selector_part.len()
                && pseudo_parts
                    .iter()
                    .copied()
                    .collect::<String>()
                    == selector_part
            {
                let mut out = String::with_capacity(selector_part.len());
                for part in pseudo_parts {
                    let prefix_len = match_where_or_is_prefix(part).unwrap_or(0);
                    let css_pseudo_fn = &part[..prefix_len];
                    let inner_end = part.len().saturating_sub(1);
                    let selector_to_scope = if inner_end >= prefix_len {
                        &part[prefix_len..inner_end]
                    } else {
                        ""
                    };

                    if selector_to_scope.contains(POLYFILL_HOST_NO_COMBINATOR) {
                        state.should_scope_indicator = true;
                    }

                    let scoped_inner = self.scope_selector(
                        selector_to_scope,
                        scope_selector,
                        host_selector,
                        false,
                        state,
                    );
                    out.push_str(css_pseudo_fn);
                    out.push_str(&scoped_inner);
                    out.push(')');
                }
                return out;
            }
        }

        state.should_scope_indicator =
            state.should_scope_indicator || selector_part.contains(POLYFILL_HOST_NO_COMBINATOR);
        if state.should_scope_indicator {
            self.scope_selector_part(selector_part, scope_selector, host_selector, attr_name)
        } else {
            selector_part.to_string()
        }
    }

    fn scope_selector_part(
        &self,
        p: &str,
        scope_selector: &str,
        host_selector: &str,
        attr_name: &str,
    ) -> String {
        let trimmed = js_trim(p);
        if trimmed.is_empty() || trimmed == "&" || is_only_comment_placeholders(trimmed) {
            return p.to_string();
        }

        if p.contains(POLYFILL_HOST_NO_COMBINATOR) {
            let mut scoped_p = self.apply_simple_selector_scope(p, scope_selector, host_selector);
            if !has_polyfill_host_no_combinator_outside_pseudo_fn(p) {
                scoped_p = insert_before_first_colon(&scoped_p, attr_name);
            }
            scoped_p
        } else {
            let t = replace_all_ascii_ci(p, POLYFILL_HOST, "");
            if !t.is_empty() {
                insert_before_first_colon(&t, attr_name)
            } else {
                trimmed.to_string()
            }
        }
    }

    fn insert_polyfill_host_in_css_text(&self, selector: &str) -> String {
        // 1. Replace `:host-context(?=\(\s*[^)\s])` (case-insensitive)
        let mut pass1 = String::with_capacity(selector.len());
        let mut pos = 0;
        while pos < selector.len() {
            if starts_with_ascii_ci(&selector[pos..], ":host-context") {
                let after = &selector[pos + ":host-context".len()..];
                if let Some(inner) = after.strip_prefix('(') {
                    let trimmed = js_trim_start(inner);
                    if !trimmed.is_empty() && !trimmed.starts_with(')') {
                        pass1.push_str(POLYFILL_HOST_CONTEXT);
                        pos += ":host-context".len();
                        continue;
                    }
                }
            }
            let ch = selector[pos..].chars().next().unwrap();
            pass1.push(ch);
            pos += ch.len_utf8();
        }

        // 2. Replace `:host(?!-context)` (case-insensitive)
        let mut pass2 = String::with_capacity(pass1.len());
        let mut pos = 0;
        while pos < pass1.len() {
            if starts_with_ascii_ci(&pass1[pos..], ":host") {
                let after = &pass1[pos + ":host".len()..];
                if !starts_with_ascii_ci(after, "-context") {
                    pass2.push_str(POLYFILL_HOST);
                    pos += ":host".len();
                    continue;
                }
            }
            let ch = pass1[pos..].chars().next().unwrap();
            pass2.push(ch);
            pos += ch.len_utf8();
        }
        pass2
    }
}

/// Protects attribute selectors, backslash escapes, and `:nth-*()` expressions with placeholders.
struct SafeSelector {
    placeholders: Vec<String>,
    content: String,
}

impl SafeSelector {
    fn new(selector: &str) -> Self {
        let has_attr = selector.contains('[');
        let has_esc = selector.contains('\\');
        let has_nth = selector.contains(":nth-");
        if !has_attr && !has_esc && !has_nth {
            return Self {
                placeholders: Vec::new(),
                content: String::new(),
            };
        }

        let mut placeholders = Vec::new();

        // 1. Replace attribute selectors `(\[[^\]]*\])`
        let s1: Cow<'_, str> = if has_attr {
            let mut out = String::with_capacity(selector.len());
            let mut pos = 0;
            while pos < selector.len() {
                if selector.as_bytes()[pos] == b'['
                    && let Some(rel_end) = selector[pos + 1..].find(']')
                {
                    let end = pos + 1 + rel_end + 1;
                    let idx = placeholders.len();
                    placeholders.push(selector[pos..end].to_string());
                    out.push_str("__ph-");
                    out.push_str(&idx.to_string());
                    out.push_str("__");
                    pos = end;
                    continue;
                }
                let ch = selector[pos..].chars().next().unwrap();
                out.push(ch);
                pos += ch.len_utf8();
            }
            Cow::Owned(out)
        } else {
            Cow::Borrowed(selector)
        };

        // 2. Replace escape sequences `(\\.)` (where `.` does not match JS LineTerminators)
        let s2: Cow<'_, str> = if s1.contains('\\') {
            let mut out = String::with_capacity(s1.len());
            let mut pos = 0;
            while pos < s1.len() {
                if s1.as_bytes()[pos] == b'\\'
                    && let Some(next_ch) = s1[pos + 1..].chars().next()
                    && !is_js_line_terminator(next_ch)
                {
                    let end = pos + 1 + next_ch.len_utf8();
                    let idx = placeholders.len();
                    placeholders.push(s1[pos..end].to_string());
                    out.push_str("__esc-ph-");
                    out.push_str(&idx.to_string());
                    out.push_str("__");
                    pos = end;
                    continue;
                }
                let ch = s1[pos..].chars().next().unwrap();
                out.push(ch);
                pos += ch.len_utf8();
            }
            Cow::Owned(out)
        } else {
            s1
        };

        // 3. Replace `:nth-[-\w]+(...)`
        let s3: String = if s2.contains(":nth-") {
            let mut out = String::with_capacity(s2.len());
            let mut pos = 0;
            while pos < s2.len() {
                if s2[pos..].starts_with(":nth-") {
                    let name_start = pos + 5;
                    let bytes = s2.as_bytes();
                    let mut name_end = name_start;
                    while name_end < bytes.len()
                        && (bytes[name_end].is_ascii_alphanumeric()
                            || bytes[name_end] == b'-'
                            || bytes[name_end] == b'_')
                    {
                        name_end += 1;
                    }
                    if name_end > name_start
                        && let Some((exp, consumed)) = match_paren_suffix(&s2[name_end..])
                    {
                        let idx = placeholders.len();
                        placeholders.push(format!("({exp})"));
                        out.push_str(&s2[pos..name_end]);
                        out.push_str("__ph-");
                        out.push_str(&idx.to_string());
                        out.push_str("__");
                        pos = name_end + consumed;
                        continue;
                    }
                }
                let ch = s2[pos..].chars().next().unwrap();
                out.push(ch);
                pos += ch.len_utf8();
            }
            out
        } else {
            s2.into_owned()
        };

        Self {
            placeholders,
            content: s3,
        }
    }

    #[inline]
    fn has_placeholders(&self) -> bool {
        !self.placeholders.is_empty()
    }

    fn content(&self) -> &str {
        &self.content
    }

    fn restore_owned(&self, content: String) -> String {
        if self.placeholders.is_empty() {
            return content;
        }
        restore_safe_placeholders_once(&content, &self.placeholders)
    }
}

fn restore_safe_placeholders_once(content: &str, placeholders: &[String]) -> String {
    let mut out = String::with_capacity(content.len());
    let mut pos = 0;
    while pos < content.len() {
        let rest = &content[pos..];
        let prefix_len = if rest.starts_with("__ph-") {
            Some(5)
        } else if rest.starts_with("__esc-ph-") {
            Some(9)
        } else {
            None
        };
        if let Some(plen) = prefix_len {
            let digits_start = pos + plen;
            let bytes = content.as_bytes();
            let mut digits_end = digits_start;
            while digits_end < bytes.len() && bytes[digits_end].is_ascii_digit() {
                digits_end += 1;
            }
            if digits_end > digits_start
                && content[digits_end..].starts_with("__")
                && let Ok(idx) = content[digits_start..digits_end].parse::<usize>()
                && let Some(val) = placeholders.get(idx)
            {
                out.push_str(val);
                pos = digits_end + 2;
                continue;
            }
        }
        let ch = content[pos..].chars().next().unwrap();
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

fn contains_esc_placeholder(s: &str) -> bool {
    let mut pos = 0;
    while let Some(rel) = s[pos..].find("__esc-ph-") {
        let d_start = pos + rel + 9;
        let bytes = s.as_bytes();
        let mut d_end = d_start;
        while d_end < bytes.len() && bytes[d_end].is_ascii_digit() {
            d_end += 1;
        }
        if d_end > d_start && s[d_end..].starts_with("__") {
            return true;
        }
        pos = d_start;
    }
    false
}

/// Transforms CSS variables within a stylesheet to include a `%NS%` namespace placeholder.
pub fn namespace_css_variables(css_text: &str) -> String {
    if !css_text.contains("--") {
        return css_text.to_string();
    }
    // Matches: /(var\(\s*|@property\s+)?(--(?:[a-zA-Z0-9_-]|[^\x00-\x7F])+)(\s*:)?/g
    let bytes = css_text.as_bytes();
    let mut out = String::with_capacity(css_text.len());
    let mut pos = 0;
    while pos < bytes.len() {
        if !matches!(bytes[pos], b'v' | b'@' | b'-') {
            let start = pos;
            pos += 1;
            while pos < bytes.len() && !matches!(bytes[pos], b'v' | b'@' | b'-') {
                pos += 1;
            }
            out.push_str(&css_text[start..pos]);
            continue;
        }
        if let Some((prefix, var_name, trailing_colon, next_pos)) =
            match_css_variable_at(css_text, pos)
        {
            if prefix.is_none() && trailing_colon.is_none() {
                out.push_str(&css_text[pos..next_pos]);
            } else {
                if let Some(p) = prefix {
                    out.push_str(p);
                }
                out.push_str(&namespace_css_variable(var_name));
                if let Some(tc) = trailing_colon {
                    out.push_str(tc);
                }
            }
            pos = next_pos;
        } else {
            let ch = css_text[pos..].chars().next().unwrap();
            out.push(ch);
            pos += ch.len_utf8();
        }
    }
    out
}

fn is_css_var_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || !ch.is_ascii()
}

fn match_css_var_name(s: &str) -> Option<usize> {
    if !s.starts_with("--") {
        return None;
    }
    let mut len = 2;
    for ch in s[2..].chars() {
        if is_css_var_ident_char(ch) {
            len += ch.len_utf8();
        } else {
            break;
        }
    }
    (len > 2).then_some(len)
}

fn match_css_variable_at(s: &str, pos: usize) -> Option<(Option<&str>, &str, Option<&str>, usize)> {
    let rest = &s[pos..];
    let (prefix, var_offset) = if let Some(after_var) = rest.strip_prefix("var(") {
        let ws_len = after_var.len() - js_trim_start(after_var).len();
        let p_len = 4 + ws_len;
        if match_css_var_name(&rest[p_len..]).is_some() {
            (Some(&rest[..p_len]), p_len)
        } else {
            return None;
        }
    } else if let Some(after_prop) = rest.strip_prefix("@property") {
        let ws_len = after_prop.len() - js_trim_start(after_prop).len();
        let p_len = 9 + ws_len;
        if ws_len > 0 && match_css_var_name(&rest[p_len..]).is_some() {
            (Some(&rest[..p_len]), p_len)
        } else {
            return None;
        }
    } else {
        (None, 0)
    };

    let var_len = match_css_var_name(&rest[var_offset..])?;
    let var_end = var_offset + var_len;
    let var_name = &rest[var_offset..var_end];

    let after_name = &rest[var_end..];
    let ws_len = after_name.len() - js_trim_start(after_name).len();
    let (trailing_colon, total_len) = if after_name[ws_len..].starts_with(':') {
        let tc_len = ws_len + 1;
        (Some(&after_name[..tc_len]), var_end + tc_len)
    } else {
        (None, var_end)
    };

    Some((prefix, var_name, trailing_colon, pos + total_len))
}

/// Represents a parsed CSS rule or at-rule statement/block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssRule {
    pub selector: String,
    pub content: String,
    pub is_block: bool,
}

impl CssRule {
    pub fn new(selector: impl Into<String>, content: impl Into<String>, is_block: bool) -> Self {
        Self {
            selector: selector.into(),
            content: content.into(),
            is_block,
        }
    }
}

/// Parse top-level CSS rules in `input` and transform each via `rule_callback`.
pub fn process_rules<F>(input: &str, mut rule_callback: F) -> String
where
    F: FnMut(CssRule) -> CssRule,
{
    let escaped = escape_in_strings(input);
    let (escaped_string, blocks) = escape_blocks(&escaped);
    let mut next_block_index = 0usize;
    let block_marker = format!("{{{BLOCK_PLACEHOLDER}");

    let mut out = String::with_capacity(escaped_string.len());
    let mut pos = 0usize;
    let bytes = escaped_string.as_bytes();

    while pos < bytes.len() {
        // Find maximal run of `[^;\{\}]*`
        let mut run_end = pos;
        while run_end < bytes.len() && !matches!(bytes[run_end], b';' | b'{' | b'}') {
            run_end += 1;
        }

        if run_end == pos {
            // `pos` is `;`, `{`, or `}` -> Group 2 `[^;\{\}]+?` cannot match here; copy verbatim.
            let ch = escaped_string[pos..].chars().next().unwrap();
            out.push(ch);
            pos += ch.len_utf8();
            continue;
        }

        // Check if Group 4 `((?:{%BLOCK%}?\s*;?)|(?:\s*;)|$)` can match at `run_end`
        let group4_end = if escaped_string[run_end..].starts_with(&block_marker) {
            let mut g4 = run_end + block_marker.len();
            if escaped_string.as_bytes().get(g4) == Some(&b'}') {
                g4 += 1;
            }
            while let Some(ch) = escaped_string[g4..].chars().next() {
                if is_js_whitespace(ch) {
                    g4 += ch.len_utf8();
                } else {
                    break;
                }
            }
            if escaped_string.as_bytes().get(g4) == Some(&b';') {
                g4 += 1;
            }
            Some(g4)
        } else if run_end == bytes.len() {
            Some(run_end)
        } else if bytes[run_end] == b';' {
            Some(run_end + 1)
        } else {
            None
        };

        let Some(g4_end) = group4_end else {
            // Unmatched `}` or `{` without `%BLOCK%`: copy through `run_end` verbatim.
            out.push_str(&escaped_string[pos..=run_end]);
            pos = run_end + 1;
            continue;
        };

        // Split `escaped_string[pos..run_end]` into Group 1 `(\s*(?:%COMMENT%\s*)*)`,
        // Group 2 `([^;\{\}]+?)` (non-empty, lazy), and Group 3 `(\s*)`.
        let g1_end = match_rule_group1(&escaped_string, pos, run_end);
        let rem = &escaped_string[g1_end..run_end];
        let trimmed_rem_len = js_trim_end(rem).len();
        let g2_end = if trimmed_rem_len > 0 {
            g1_end + trimmed_rem_len
        } else {
            g1_end + rem.chars().next().map_or(1, char::len_utf8)
        };

        let m1 = &escaped_string[pos..g1_end];
        let selector = &escaped_string[g1_end..g2_end];
        let m3 = &escaped_string[g2_end..run_end];
        let mut suffix = &escaped_string[run_end..g4_end];

        let mut content = String::new();
        let mut content_prefix = "";
        let mut has_block = false;
        if suffix.starts_with(&block_marker) {
            content = blocks.get(next_block_index).cloned().unwrap_or_default();
            next_block_index += 1;
            suffix = &suffix[block_marker.len()..];
            content_prefix = "{";
            has_block = true;
        }

        let rule = rule_callback(CssRule::new(selector, content, has_block));
        out.push_str(m1);
        out.push_str(&rule.selector);
        out.push_str(m3);
        out.push_str(content_prefix);
        out.push_str(&rule.content);
        out.push_str(suffix);

        pos = g4_end;
    }

    unescape_in_strings(&out)
}

fn match_rule_group1(s: &str, pos: usize, run_end: usize) -> usize {
    let run = &s[pos..run_end];
    let ws0 = run.len() - js_trim_start(run).len();
    let mut checkpoints: Vec<(usize, usize)> = Vec::new(); // (before_comment, after_comment_ws)
    let mut cur = pos + ws0;
    while s[cur..run_end].starts_with(COMMENT_PLACEHOLDER) {
        let after_c = cur + COMMENT_PLACEHOLDER.len();
        let r = &s[after_c..run_end];
        let ws = r.len() - js_trim_start(r).len();
        let next = after_c + ws;
        checkpoints.push((after_c, next));
        cur = next;
    }

    if cur < run_end {
        return cur;
    }

    // `cur == run_end`: Group 2 needs at least 1 char, so backtrack Group 1 just like JS RegExp.
    if let Some(&(after_c, after_ws)) = checkpoints.last() {
        if after_ws > after_c {
            // Backtrack 1 whitespace char from trailing `\s*` of last `%COMMENT%\s*`
            let last_ws_len = s[after_c..after_ws]
                .chars()
                .next_back()
                .map_or(1, char::len_utf8);
            return after_ws - last_ws_len;
        }
        // Drop the last `%COMMENT%` repetition
        return if checkpoints.len() >= 2 {
            checkpoints[checkpoints.len() - 2].1
        } else {
            pos + ws0
        };
    }

    // Only `\s+` was present in `pos..run_end`: backtrack 1 whitespace char
    let last_ws_len = run.chars().next_back().map_or(1, char::len_utf8);
    run_end - last_ws_len
}

fn escape_blocks(input: &str) -> (String, Vec<String>) {
    let mut result = String::with_capacity(input.len());
    let mut escaped_blocks = Vec::new();
    let mut open_char_count = 0usize;
    let mut non_block_start = 0usize;
    let mut block_start: Option<usize> = None;

    let mut iter = input.char_indices();
    while let Some((i, ch)) = iter.next() {
        if ch == '\\' {
            let _ = iter.next();
        } else if open_char_count > 0 && ch == '}' {
            open_char_count -= 1;
            if open_char_count == 0 {
                let b_start = block_start.take().unwrap();
                escaped_blocks.push(input[b_start..i].to_string());
                result.push_str(BLOCK_PLACEHOLDER);
                non_block_start = i;
            }
        } else if open_char_count > 0 && ch == '{' {
            open_char_count += 1;
        } else if open_char_count == 0 && ch == '{' {
            open_char_count = 1;
            let b_start = i + 1;
            block_start = Some(b_start);
            result.push_str(&input[non_block_start..b_start]);
        }
    }

    if let Some(b_start) = block_start {
        escaped_blocks.push(input[b_start..].to_string());
        result.push_str(BLOCK_PLACEHOLDER);
    } else {
        result.push_str(&input[non_block_start..]);
    }

    (result, escaped_blocks)
}

fn escape_in_strings(input: &str) -> Cow<'_, str> {
    if !input.contains(['\'', '"']) {
        return Cow::Borrowed(input);
    }
    let mut out = String::with_capacity(input.len());
    let mut current_quote: Option<char> = None;
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            out.push('\\');
            if let Some(next_ch) = chars.next() {
                out.push(next_ch);
            }
        } else if let Some(q) = current_quote {
            if ch == q {
                current_quote = None;
                out.push(ch);
            } else {
                match ch {
                    ';' => out.push_str(SEMI_IN_PLACEHOLDER),
                    ',' => out.push_str(COMMA_IN_PLACEHOLDER),
                    ':' => out.push_str(COLON_IN_PLACEHOLDER),
                    '{' => out.push_str(LBRACE_IN_PLACEHOLDER),
                    '}' => out.push_str(RBRACE_IN_PLACEHOLDER),
                    _ => out.push(ch),
                }
            }
        } else {
            if ch == '\'' || ch == '"' {
                current_quote = Some(ch);
            }
            out.push(ch);
        }
    }
    Cow::Owned(out)
}

fn unescape_in_strings(input: &str) -> String {
    if !input.contains("_IN_PLACEHOLDER%") {
        return input.to_string();
    }
    input
        .replace(COMMA_IN_PLACEHOLDER, ",")
        .replace(SEMI_IN_PLACEHOLDER, ";")
        .replace(COLON_IN_PLACEHOLDER, ":")
        .replace(LBRACE_IN_PLACEHOLDER, "{")
        .replace(RBRACE_IN_PLACEHOLDER, "}")
}

fn unescape_quotes(s: &str, is_quoted: bool) -> String {
    if !is_quoted {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut pos = 0;
    let bytes = s.as_bytes();
    while pos < bytes.len() {
        if bytes[pos] == b'\\' {
            let mut bs_end = pos;
            while bs_end < bytes.len() && bytes[bs_end] == b'\\' {
                bs_end += 1;
            }
            let count = bs_end - pos;
            let followed_by_quote =
                bs_end < bytes.len() && (bytes[bs_end] == b'\'' || bytes[bs_end] == b'"');
            let keep = if followed_by_quote && count % 2 == 1 {
                count - 1
            } else {
                count
            };
            for _ in 0..keep {
                out.push('\\');
            }
            pos = bs_end;
        } else {
            let ch = s[pos..].chars().next().unwrap();
            out.push(ch);
            pos += ch.len_utf8();
        }
    }
    out
}

fn combine_host_context_selectors(
    mut context_selectors: Vec<String>,
    other_selectors: &str,
    pseudo_prefix: &str,
) -> String {
    let host_marker = POLYFILL_HOST_NO_COMBINATOR;
    let other_selectors_has_host = find_ascii_ci(other_selectors, POLYFILL_HOST).is_some();

    if context_selectors.is_empty() {
        return format!("{host_marker}{other_selectors}");
    }

    let mut combined = vec![context_selectors.pop().unwrap_or_default()];
    while let Some(context_selector) = context_selectors.pop() {
        let length = combined.len();
        combined.resize(length * 3, String::new());
        for i in 0..length {
            let previous_selectors = combined[i].clone();
            combined[length * 2 + i] = format!("{previous_selectors} {context_selector}");
            combined[length + i] = format!("{context_selector} {previous_selectors}");
            combined[i] = format!("{context_selector}{previous_selectors}");
        }
    }

    combined
        .into_iter()
        .map(|s| {
            if other_selectors_has_host {
                format!("{pseudo_prefix}{s}{other_selectors}")
            } else {
                format!(
                    "{pseudo_prefix}{s}{host_marker}{other_selectors}, {pseudo_prefix}{s} {host_marker}{other_selectors}"
                )
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Mutate `groups` so that there are `multiples` clones of the original array stored.
pub fn repeat_groups(groups: &mut Vec<Vec<String>>, multiples: usize) {
    if multiples <= 1 {
        return;
    }
    let length = groups.len();
    groups.reserve(length * (multiples - 1));
    for _ in 1..multiples {
        for j in 0..length {
            let cloned = groups[j].clone();
            groups.push(cloned);
        }
    }
}

fn extract_comments_with_placeholders(css_text: &str, comments: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(css_text.len());
    let mut pos = 0;
    while let Some(rel_start) = css_text[pos..].find("/*") {
        let start = pos + rel_start;
        out.push_str(&css_text[pos..start]);
        if let Some(rel_end) = css_text[start + 2..].find("*/") {
            let end = start + 2 + rel_end + 2;
            let comment = &css_text[start..end];
            if is_source_url_comment(comment) {
                comments.push(comment.to_string());
            } else {
                comments.push(extract_newlines(comment));
            }
            out.push_str(COMMENT_PLACEHOLDER);
            pos = end;
        } else {
            // Unclosed `/*`: leave rest untouched
            out.push_str(&css_text[start..]);
            return out;
        }
    }
    out.push_str(&css_text[pos..]);
    out
}

fn is_source_url_comment(comment: &str) -> bool {
    let mut pos = 0;
    while let Some(rel) = comment[pos..].find("/*") {
        let after_open = js_trim_start(&comment[pos + rel + 2..]);
        if let Some(after_hash) = after_open.strip_prefix('#') {
            let after_ws = js_trim_start(after_hash);
            if after_ws.starts_with("sourceMappingURL=") || after_ws.starts_with("sourceURL=") {
                return true;
            }
        }
        pos += rel + 2;
    }
    false
}

fn extract_newlines(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::new();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            if i > 0 && bytes[i - 1] == b'\r' {
                out.push_str("\r\n");
            } else {
                out.push('\n');
            }
        }
    }
    out
}

fn restore_comment_placeholders(css: &str, comments: &[String]) -> String {
    let mut out = String::with_capacity(css.len());
    let mut comment_idx = 0usize;
    let mut pos = 0usize;
    while let Some(rel) = css[pos..].find(COMMENT_PLACEHOLDER) {
        out.push_str(&css[pos..pos + rel]);
        if let Some(c) = comments.get(comment_idx) {
            out.push_str(c);
        }
        comment_idx += 1;
        pos += rel + COMMENT_PLACEHOLDER.len();
    }
    out.push_str(&css[pos..]);
    out
}

fn is_only_comment_placeholders(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut cur = s;
    while let Some(rest) = cur.strip_prefix(COMMENT_PLACEHOLDER) {
        cur = rest;
    }
    cur.is_empty()
}

fn split_on_top_level_commas(text: &str, return_on_closing_paren: bool) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut parens: i32 = 0;
    let mut prev = 0usize;
    let mut out = Vec::new();

    for (i, &b) in bytes.iter().enumerate() {
        if b == b'(' {
            parens += 1;
        } else if b == b')' {
            parens -= 1;
            if parens < 0 && return_on_closing_paren {
                out.push(&text[prev..i]);
                return out;
            }
        } else if b == b',' && parens == 0 {
            out.push(&text[prev..i]);
            prev = i + 1;
        }
    }
    out.push(&text[prev..]);
    out
}

/// Matches `(?:\((${_level2Parens})\))` at the beginning of `s` (up to 2 nested paren levels inside).
fn match_paren_suffix(s: &str) -> Option<(&str, usize)> {
    let bytes = s.as_bytes();
    if bytes.first() != Some(&b'(') {
        return None;
    }
    let mut depth = 0usize;
    for (i, &b) in bytes.iter().enumerate().skip(1) {
        if b == b'(' {
            depth += 1;
            if depth > 2 {
                return None;
            }
        } else if b == b')' {
            if depth == 0 {
                return Some((&s[1..i], i + 1));
            }
            depth -= 1;
        }
    }
    None
}

fn match_colon_host_context_at(
    s: &str,
    pos: usize,
) -> Option<(&str, &str, usize)> {
    let rest = &s[pos..];
    let prefix_len = match_where_or_is_prefix(rest).unwrap_or(0);
    let (pseudo_prefix, hc_offset) = if prefix_len > 0
        && starts_with_ascii_ci(&rest[prefix_len..], POLYFILL_HOST_CONTEXT)
        && match_paren_suffix(&rest[prefix_len + POLYFILL_HOST_CONTEXT.len()..]).is_some()
    {
        (&rest[..prefix_len], prefix_len)
    } else if starts_with_ascii_ci(rest, POLYFILL_HOST_CONTEXT)
        && match_paren_suffix(&rest[POLYFILL_HOST_CONTEXT.len()..]).is_some()
    {
        ("", 0)
    } else {
        return None;
    };

    let (_, paren_consumed) =
        match_paren_suffix(&rest[hc_offset + POLYFILL_HOST_CONTEXT.len()..])?;
    let after_paren = hc_offset + POLYFILL_HOST_CONTEXT.len() + paren_consumed;
    let tail_len = rest[after_paren..]
        .find('{')
        .unwrap_or(rest.len() - after_paren);
    let total_len = after_paren + tail_len;
    Some((pseudo_prefix, &rest[..total_len], pos + total_len))
}

fn match_where_or_is_prefix(s: &str) -> Option<usize> {
    if starts_with_ascii_ci(s, ":where(") {
        Some(7)
    } else if starts_with_ascii_ci(s, ":is(") {
        Some(4)
    } else {
        None
    }
}

fn collect_outer_where_is_parts(selector_part: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut pos = 0usize;
    while pos < selector_part.len() {
        if let Some(plen) = match_where_or_is_prefix(&selector_part[pos..]) {
            let mut opened = 1usize;
            let mut idx = pos + plen;
            let bytes = selector_part.as_bytes();
            while idx < bytes.len() {
                let b = bytes[idx];
                idx += 1;
                if b == b'(' {
                    opened += 1;
                } else if b == b')' {
                    opened -= 1;
                    if opened == 0 {
                        break;
                    }
                }
            }
            parts.push(&selector_part[pos..idx]);
            pos = idx;
        } else {
            pos += selector_part[pos..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
        }
    }
    parts
}

/// Checks negative lookahead `(?!(?:[^)(]*(?:\(...up to 3 levels...\))*[^)(]*\)))`
/// Returns `true` if `after` hits an unmatched closing `)` within <= 3 nested paren levels.
fn is_inside_parens_lookahead(after: &str) -> bool {
    let mut depth = 0usize;
    for &b in after.as_bytes() {
        if b == b')' {
            if depth == 0 {
                return true;
            }
            depth -= 1;
        } else if b == b'(' {
            depth += 1;
            if depth > 3 {
                return false;
            }
        }
    }
    false
}

/// Splits selector on `/ ?,(?!...) ?/`
fn split_selector(selector: &str) -> Vec<&str> {
    let bytes = selector.as_bytes();
    let mut parts = Vec::new();
    let mut last_end = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b',' && !is_inside_parens_lookahead(&selector[i + 1..]) {
            let match_start = if i > last_end && bytes[i - 1] == b' ' {
                i - 1
            } else {
                i
            };
            let match_end = if i + 1 < bytes.len() && bytes[i + 1] == b' ' {
                i + 2
            } else {
                i + 1
            };
            parts.push(&selector[last_end..match_start]);
            last_end = match_end;
            i = match_end;
        } else {
            i += 1;
        }
    }
    parts.push(&selector[last_end..]);
    parts
}

/// Matches `/( |>|\+|~(?!=))(?!...)\s*/` at `pos`
fn match_combinator_sep(selector: &str, pos: usize) -> Option<(char, usize)> {
    let bytes = selector.as_bytes();
    let b = *bytes.get(pos)?;
    let sep_char = match b {
        b' ' => ' ',
        b'>' => '>',
        b'+' => '+',
        b'~' if bytes.get(pos + 1) != Some(&b'=') => '~',
        _ => return None,
    };
    let after_sep = pos + 1;
    if is_inside_parens_lookahead(&selector[after_sep..]) {
        return None;
    }
    let mut end = after_sep;
    while let Some(ch) = selector[end..].chars().next() {
        if is_js_whitespace(ch) {
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    Some((sep_char, end))
}

fn match_shadow_deep_at(s: &str, pos: usize) -> Option<usize> {
    let rest = &s[pos..];
    if rest.starts_with(">>>") {
        Some(3)
    } else if rest.starts_with("/deep/") {
        Some(6)
    } else if rest.starts_with("::ng-deep") {
        Some(9)
    } else {
        None
    }
}

fn contains_shadow_deep(s: &str) -> bool {
    s.contains(">>>") || s.contains("/deep/") || s.contains("::ng-deep")
}

fn split_shadow_deep_selectors(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut last = 0usize;
    let mut pos = 0usize;
    while pos < s.len() {
        if let Some(len) = match_shadow_deep_at(s, pos) {
            parts.push(&s[last..pos]);
            pos += len;
            last = pos;
        } else {
            pos += s[pos..].chars().next().map_or(1, char::len_utf8);
        }
    }
    parts.push(&s[last..]);
    parts
}

fn replace_shadow_deep_selectors(s: &str, replacement: &str) -> String {
    let parts = split_shadow_deep_selectors(s);
    parts.join(replacement)
}

fn find_polyfill_host_no_combinator_part(s: &str) -> Option<(usize, usize, &str)> {
    let idx = s.find(POLYFILL_HOST_NO_COMBINATOR)?;
    let part_start = idx + POLYFILL_HOST_NO_COMBINATOR.len();
    let mut part_end = part_start;
    while let Some(ch) = s[part_end..].chars().next() {
        if is_js_whitespace(ch) || ch == ',' {
            break;
        }
        part_end += ch.len_utf8();
    }
    Some((idx, part_end, &s[part_start..part_end]))
}

fn replace_first_polyfill_host_no_combinator(s: &str, replacement: &str) -> String {
    if let Some((idx, end_idx, _)) = find_polyfill_host_no_combinator_part(s) {
        let mut out = String::with_capacity(s.len());
        out.push_str(&s[..idx]);
        out.push_str(replacement);
        out.push_str(&s[end_idx..]);
        out
    } else {
        s.to_string()
    }
}

fn has_polyfill_host_no_combinator_outside_pseudo_fn(p: &str) -> bool {
    // Matches `/-shadowcsshost-no-combinator(?![^(]*\))/g`
    let mut pos = 0;
    while let Some(rel) = p[pos..].find(POLYFILL_HOST_NO_COMBINATOR) {
        let after = &p[pos + rel + POLYFILL_HOST_NO_COMBINATOR.len()..];
        let first_paren = after.find(['(', ')']).map(|i| after.as_bytes()[i]);
        if first_paren != Some(b')') {
            return true;
        }
        pos += rel + POLYFILL_HOST_NO_COMBINATOR.len();
    }
    false
}

fn matches_scope_matcher(selector: &str, scope_selector: &str) -> bool {
    // Matches `new RegExp('^(' + escapedScopeSelector + ')([>\\s~+[.,{:][\\s\\S]*)?$', 'm')`
    for (idx, _) in selector.char_indices() {
        let is_line_start =
            idx == 0 || selector[..idx].chars().next_back().is_some_and(is_js_line_terminator);
        if is_line_start && let Some(after) = selector[idx..].strip_prefix(scope_selector) {
            if after.is_empty() {
                return true;
            }
            let next_ch = after.chars().next().unwrap();
            if is_js_whitespace(next_ch)
                || matches!(next_ch, '>' | '~' | '+' | '[' | '.' | ',' | '{' | ':')
            {
                return true;
            }
        }
    }
    false
}

fn replace_is_attr(scope_selector: &str) -> Cow<'_, str> {
    if !scope_selector.contains("[is=") {
        return Cow::Borrowed(scope_selector);
    }
    // Replaces `/\[is=([^\]]*)\]/g` with `$1`
    let mut out = String::with_capacity(scope_selector.len());
    let mut pos = 0;
    while pos < scope_selector.len() {
        if let Some(after_is) = scope_selector[pos..].strip_prefix("[is=")
            && let Some(end_rel) = after_is.find(']')
        {
            out.push_str(&after_is[..end_rel]);
            pos += 4 + end_rel + 1;
            continue;
        }
        let ch = scope_selector[pos..].chars().next().unwrap();
        out.push(ch);
        pos += ch.len_utf8();
    }
    Cow::Owned(out)
}

fn insert_before_first_colon(s: &str, attr_name: &str) -> String {
    let colon_idx = s.find(':').unwrap_or(s.len());
    let mut out = String::with_capacity(s.len() + attr_name.len());
    out.push_str(&s[..colon_idx]);
    out.push_str(attr_name);
    out.push_str(&s[colon_idx..]);
    out
}

fn match_keyframe_selector(sel: &str) -> Option<(&str, &str, &str, &str)> {
    // Matches `/(^@(?:-webkit-)?keyframes(?:\s+))(['"]?)(.+)\2(\s*)$/` (no `s` flag: `.` != LineTerminator)
    let kw_len = if sel.starts_with("@keyframes") {
        10
    } else if sel.starts_with("@-webkit-keyframes") {
        18
    } else {
        return None;
    };
    let after_kw = &sel[kw_len..];
    let ws_len = after_kw.len() - js_trim_start(after_kw).len();
    if ws_len == 0 {
        return None;
    }
    let start_end = kw_len + ws_len;
    let start = &sel[..start_end];
    let rest = &sel[start_end..];

    // Check quoted first (`['"]?` is greedy)
    let trimmed_end_len = js_trim_end(rest).len();
    let core = &rest[..trimmed_end_len];
    let end_spaces = &rest[trimmed_end_len..];

    if core.len() >= 2 {
        let first = core.as_bytes()[0];
        if (first == b'\'' || first == b'"') && core.as_bytes()[core.len() - 1] == first {
            let inner = &core[1..core.len() - 1];
            if !inner.is_empty() && !inner.chars().any(is_js_line_terminator) {
                return Some((start, &core[..1], inner, end_spaces));
            }
        }
    }

    // Unquoted: `(.+)` is greedy on non-LineTerminator chars, followed by `(\s*)$`
    let nl_idx = rest.find(is_js_line_terminator).unwrap_or(rest.len());
    if nl_idx == 0 {
        return None;
    }
    if !rest[nl_idx..].chars().all(is_js_whitespace) {
        return None;
    }
    Some((start, "", &rest[..nl_idx], &rest[nl_idx..]))
}

fn match_keyframe_ident(kf: &str) -> Option<(&str, &str, &str, &str)> {
    // Matches `/^(\s*)(['"]?)(.+?)\2(\s*)$/`
    let ws1_len = kf.len() - js_trim_start(kf).len();
    let spaces1 = &kf[..ws1_len];
    let after_ws1 = &kf[ws1_len..];
    if after_ws1.is_empty() {
        return None;
    }
    let core_len = js_trim_end(after_ws1).len();
    let core = &after_ws1[..core_len];
    let spaces2 = &after_ws1[core_len..];
    if core.is_empty() || core.chars().any(is_js_line_terminator) {
        return None;
    }
    if core.len() >= 2 {
        let first = core.as_bytes()[0];
        if (first == b'\'' || first == b'"') && core.as_bytes()[core.len() - 1] == first {
            let inner = &core[1..core.len() - 1];
            if !inner.is_empty() {
                return Some((spaces1, &core[..1], inner, spaces2));
            }
        }
    }
    Some((spaces1, "", core, spaces2))
}

fn match_animation_prop_at<'a>(
    content: &'a str,
    pos: usize,
    is_animation_name: bool,
) -> Option<(&'a str, &'a str, usize)> {
    // Matches `/((?:^|[\s;{])(?:-webkit-)?animation(?:-name)?\s*:\s*)([^;}]+)/`
    let rest = &content[pos..];
    let try_prop = |prop_start_offset: usize| -> Option<(&'a str, &'a str, usize)> {
        let after_lead = &rest[prop_start_offset..];
        let prop_len = if is_animation_name {
            if after_lead.starts_with("animation-name") {
                14
            } else if after_lead.starts_with("-webkit-animation-name") {
                22
            } else {
                return None;
            }
        } else if after_lead.starts_with("animation") {
            9
        } else if after_lead.starts_with("-webkit-animation") {
            17
        } else {
            return None;
        };

        let after_prop = &after_lead[prop_len..];
        let ws1 = after_prop.len() - js_trim_start(after_prop).len();
        if !after_prop[ws1..].starts_with(':') {
            return None;
        }
        let after_colon = &after_prop[ws1 + 1..];
        let ws2 = after_colon.len() - js_trim_start(after_colon).len();

        let prefix_end = prop_start_offset + prop_len + ws1 + 1 + ws2;
        let val_rest = &rest[prefix_end..];
        let val_len = val_rest.find([';', '}']).unwrap_or(val_rest.len());
        if val_len == 0 {
            return None;
        }
        Some((
            &rest[..prefix_end],
            &val_rest[..val_len],
            pos + prefix_end + val_len,
        ))
    };

    if pos == 0
        && let Some(res) = try_prop(0)
    {
        return Some(res);
    }
    let ch = rest.chars().next()?;
    if is_js_whitespace(ch) || ch == ';' || ch == '{' {
        return try_prop(ch.len_utf8());
    }
    None
}

fn match_animation_decl_keyframe_at(
    decls: &str,
    pos: usize,
) -> Option<(&str, Option<(&str, &str)>, Option<&str>, usize)> {
    // Matches: /(^|\s+|,)(?:(?:(['"])((?:\\\\|\\\2|(?!\2).)+)\2)|(-?[A-Za-z][\w\-]*))(?=[,\s]|$)/
    let rest = &decls[pos..];
    let try_body = |lead_len: usize| -> Option<(&str, Option<(&str, &str)>, Option<&str>, usize)> {
        let leading = &rest[..lead_len];
        let body = &rest[lead_len..];
        if body.is_empty() {
            return None;
        }
        let b0 = body.as_bytes()[0];
        if b0 == b'\'' || b0 == b'"' {
            let q_char = b0 as char;
            let mut idx = 1usize;
            while idx < body.len() {
                let rem = &body[idx..];
                if rem.starts_with("\\\\") || (rem.starts_with('\\') && rem[1..].starts_with(q_char))
                {
                    idx += 2;
                } else {
                    let ch = rem.chars().next().unwrap();
                    if ch == q_char || is_js_line_terminator(ch) {
                        break;
                    }
                    idx += ch.len_utf8();
                }
            }
            if idx > 1 && body[idx..].starts_with(q_char) {
                let end = lead_len + idx + 1;
                if check_anim_end_lookahead(&rest[end..]) {
                    return Some((
                        leading,
                        Some((&body[..1], &body[1..idx])),
                        None,
                        pos + end,
                    ));
                }
            }
            return None;
        }

        // Unquoted ident: `-?[A-Za-z][\w\-]*`
        let bytes = body.as_bytes();
        let start_alpha = usize::from(b0 == b'-');
        if bytes.get(start_alpha).is_some_and(u8::is_ascii_alphabetic) {
            let mut idx = start_alpha + 1;
            while idx < bytes.len()
                && (bytes[idx].is_ascii_alphanumeric()
                    || bytes[idx] == b'_'
                    || bytes[idx] == b'-')
            {
                idx += 1;
            }
            let end = lead_len + idx;
            if check_anim_end_lookahead(&rest[end..]) {
                return Some((leading, None, Some(&body[..idx]), pos + end));
            }
        }
        None
    };

    if pos == 0
        && let Some(res) = try_body(0)
    {
        return Some(res);
    }
    let ws_len = rest.len() - js_trim_start(rest).len();
    if ws_len > 0 {
        return try_body(ws_len);
    }
    if rest.starts_with(',') {
        return try_body(1);
    }
    None
}

fn check_anim_end_lookahead(after: &str) -> bool {
    match after.chars().next() {
        None => true,
        Some(ch) => ch == ',' || is_js_whitespace(ch),
    }
}

#[inline]
fn is_js_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

#[inline]
fn is_js_line_terminator(ch: char) -> bool {
    matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

#[inline]
fn js_trim_start(s: &str) -> &str {
    s.trim_start_matches(is_js_whitespace)
}

#[inline]
fn js_trim_end(s: &str) -> &str {
    s.trim_end_matches(is_js_whitespace)
}

#[inline]
fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

fn starts_with_ascii_ci(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if haystack.len() < needle.len() {
        return None;
    }
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    let end = hb.len() - nb.len();
    for i in 0..=end {
        if hb[i..i + nb.len()].eq_ignore_ascii_case(nb) {
            return Some(i);
        }
    }
    None
}

fn replace_all_ascii_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(haystack.len());
    let mut pos = 0;
    while let Some(rel) = find_ascii_ci(&haystack[pos..], needle) {
        out.push_str(&haystack[pos..pos + rel]);
        out.push_str(replacement);
        pos += rel + needle.len();
    }
    out.push_str(&haystack[pos..]);
    out
}

fn replace_first_exact(haystack: &str, needle: &str, replacement: &str) -> String {
    if let Some(idx) = haystack.find(needle) {
        let mut out = String::with_capacity(haystack.len());
        out.push_str(&haystack[..idx]);
        out.push_str(replacement);
        out.push_str(&haystack[idx + needle.len()..]);
        out
    } else {
        haystack.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shim(css: &str, content_attr: &str, host_attr: &str) -> String {
        ShadowCss::new().shim_css_text(css, content_attr, host_attr)
    }

    fn normalize_css(css: &str) -> String {
        let mut s = css.to_string();
        // Strip leading `^\n\s+` and trailing `\n\s+$`
        if s.starts_with('\n') {
            let trimmed = s[1..].trim_start();
            if trimmed.len() < s.len() - 1 {
                s = trimmed.to_string();
            }
        }
        if let Some(last_nl) = s.rfind('\n')
            && last_nl + 1 < s.len()
            && s[last_nl + 1..].chars().all(char::is_whitespace)
        {
            s.truncate(last_nl);
        }
        // Collapse `\s+` -> `' '`
        let mut collapsed = String::with_capacity(s.len());
        let mut in_ws = false;
        for ch in s.chars() {
            if ch.is_whitespace() {
                if !in_ws {
                    collapsed.push(' ');
                    in_ws = true;
                }
            } else {
                in_ws = false;
                collapsed.push(ch);
            }
        }
        collapsed.replace(": ", ":").replace(" }", "}")
    }

    fn assert_css_eq(actual: &str, expected: &str) {
        assert_eq!(
            normalize_css(actual),
            normalize_css(expected),
            "\nraw actual:   {actual:?}\nraw expected: {expected:?}"
        );
    }

    #[test]
    fn basic_selectors_combinators_and_pseudo_elements() {
        assert_css_eq(&shim("", "contenta", ""), "");
        assert_css_eq(
            &shim("one {color: red;}two {color: red;}", "contenta", ""),
            "one[contenta] {color:red;}two[contenta] {color:red;}",
        );
        assert_css_eq(
            &shim("one {color: red;}garbage", "contenta", ""),
            "one[contenta] {color:red;}garbage",
        );
        assert_css_eq(
            &shim("one, two {color: red;}", "contenta", ""),
            "one[contenta], two[contenta] {color:red;}",
        );
        assert_css_eq(
            &shim("one::before {}", "contenta", ""),
            "one[contenta]::before {}",
        );
        assert_css_eq(
            &shim("div::placeholder {}", "contenta", ""),
            "div[contenta]::placeholder {}",
        );
        assert_css_eq(
            &shim("one > two + three ~ four {}", "contenta", ""),
            "one[contenta] > two[contenta] + three[contenta] ~ four[contenta] {}",
        );
        assert_css_eq(
            &shim(".one.two > three {}", "contenta", ""),
            ".one.two[contenta] > three[contenta] {}",
        );
        assert_css_eq(
            &shim("one[attr=\"va lue\"] {}", "contenta", ""),
            "one[attr=\"va lue\"][contenta] {}",
        );
        assert_css_eq(
            &shim("one[attr~=\"value\"] {}", "contenta", ""),
            "one[attr~=\"value\"][contenta] {}",
        );
        assert_eq!(
            shim(".foo,\n.bar { color: red;}", "contenta", ""),
            ".foo[contenta], \n.bar[contenta] { color: red;}"
        );
    }

    #[test]
    fn escaped_sequences_and_strings() {
        assert_css_eq(
            &shim(r"one\/two {}", "contenta", ""),
            r"one\/two[contenta] {}",
        );
        assert_css_eq(
            &shim(r"one\:two {}", "contenta", ""),
            r"one\:two[contenta] {}",
        );
        assert_css_eq(
            &shim(r"one\\:two {}", "contenta", ""),
            r"one\\[contenta]:two {}",
        );
        assert_eq!(
            shim(r".\fc ber {}", "contenta", ""),
            r".\fc ber[contenta] {}"
        );
        assert_eq!(
            shim(r".\fc ker {}", "contenta", ""),
            r".\fc[contenta]   ker[contenta] {}"
        );
        assert_css_eq(
            &shim(
                r#"p { background-image: url(")") } p { color: red }"#,
                "contenta",
                "",
            ),
            r#"p[contenta] { background-image: url(")") } p[contenta] { color: red }"#,
        );
        assert_css_eq(
            &shim(r#"div::after { content: "{}" }"#, "contenta", ""),
            r#"div[contenta]::after { content:"{}"}"#,
        );
        assert_css_eq(
            &shim(r#"div::after { content: "\"" }"#, "contenta", ""),
            r#"div[contenta]::after { content:"\""}"#,
        );
    }

    #[test]
    fn where_is_has_and_nth_pseudo_functions() {
        assert_css_eq(
            &shim(":where(.one) {}", "contenta", "hosta"),
            ":where(.one[contenta]) {}",
        );
        assert_css_eq(
            &shim(":where(div.one span.two) {}", "contenta", "hosta"),
            ":where(div.one[contenta] span.two[contenta]) {}",
        );
        assert_css_eq(
            &shim(":where(.one) :where(:host) {}", "contenta", "hosta"),
            ":where(.one) :where([hosta]) {}",
        );
        assert_css_eq(
            &shim(":where(> .one) {}", "contenta", "hosta"),
            ":where( > .one[contenta]) {}",
        );
        assert_css_eq(
            &shim(":where(:not(.one) ~ .two) {}", "contenta", "hosta"),
            ":where([contenta]:not(.one) ~ .two[contenta]) {}",
        );
        assert_css_eq(
            &shim(":is(.foo):is(:host):is(.two) {}", "contenta", "hosta"),
            ":is(.foo):is([hosta]):is(.two[contenta]) {}",
        );
        assert_css_eq(
            &shim(
                ":where(:where(a:has(.foo), b) :is(.one, .two:where(.foo > .bar))) {}",
                "contenta",
                "hosta",
            ),
            ":where(:where(a[contenta]:has(.foo), b[contenta]) :is(.one[contenta], .two[contenta]:where(.foo > .bar))) {}",
        );
        assert_css_eq(
            &shim(
                ":nth-child(3n of :not(p, a), :is(.foo)) {}",
                "contenta",
                "hosta",
            ),
            "[contenta]:nth-child(3n of :not(p, a), :is(.foo)) {}",
        );
        assert_css_eq(
            &shim("li:nth-last-child(-n + 3) {}", "contenta", "a-host"),
            "li[contenta]:nth-last-child(-n + 3) {}",
        );
    }

    #[test]
    fn host_and_host_context_rules() {
        assert_css_eq(&shim(":host {}", "contenta", "a-host"), "[a-host] {}");
        assert_css_eq(&shim(":host(ul) {}", "contenta", "a-host"), "ul[a-host] {}");
        assert_css_eq(
            &shim(":host(.a.b) {}", "contenta", "a-host"),
            ".a.b[a-host] {}",
        );
        assert_css_eq(
            &shim(":host(.a, .b) {}", "contenta", "a-host"),
            "[contenta]:host(.a, .b) {}",
        );
        assert_css_eq(
            &shim(":host[foo]>div {}", "contenta", "a-host"),
            "[foo][a-host] > div[contenta] {}",
        );
        assert_css_eq(
            &shim(":host:not(:host.foo, :host.bar) {}", "contenta", "a-host"),
            "[a-host]:not([a-host].foo, .bar[a-host]) {}",
        );
        assert_css_eq(
            &shim(".foo:not(\n  :host) { color: green; }", "contenta", "a-host"),
            ".foo[contenta]:not( [a-host]) { color:green;}",
        );

        // :host-context
        assert_css_eq(
            &shim(":host-context(.x) > .y {}", "contenta", "a-host"),
            ".x[a-host] > .y[contenta], .x [a-host] > .y[contenta] {}",
        );
        assert_css_eq(
            &shim(":host-context(.one,.two) .inner {}", "contenta", "a-host"),
            ".one[a-host] .inner[contenta], .one [a-host] .inner[contenta], .two[a-host] .inner[contenta], .two [a-host] .inner[contenta] {}",
        );
        assert_css_eq(
            &shim(
                ":host-context(.one):host-context(.two) {}",
                "contenta",
                "a-host",
            ),
            ".one.two[a-host], .one.two [a-host], .one .two[a-host], .one .two [a-host], .two .one[a-host], .two .one [a-host] {}",
        );
        assert_css_eq(
            &shim(":where(:host-context(backdrop)) {}", "contenta", "hosta"),
            ":where(backdrop[hosta]), :where(backdrop [hosta]) {}",
        );
        assert_css_eq(
            &shim(":host-context(div):host(.x) > .y {}", "contenta", "a-host"),
            "div.x[a-host] > .y[contenta] {}",
        );
        assert_css_eq(
            &shim(":host-context .inner {}", "contenta", "a-host"),
            "[contenta]:host-context .inner[contenta] {}",
        );
        assert_css_eq(
            &shim(":host-context() .inner {}", "contenta", "a-host"),
            "[contenta]:host-context() .inner[contenta] {}",
        );
    }

    #[test]
    fn ng_deep_and_deprecated_deep_combinators() {
        assert_css_eq(
            &shim("x /deep/ y {}", "contenta", ""),
            "x[contenta] y {}",
        );
        assert_css_eq(&shim("x >>> y {}", "contenta", ""), "x[contenta] y {}");
        assert_css_eq(&shim("::ng-deep y {}", "contenta", ""), "y {}");
        assert_css_eq(
            &shim("x ::ng-deep y {}", "contenta", ""),
            "x[contenta] y {}",
        );
        assert_css_eq(
            &shim(":host > ::ng-deep .x {}", "contenta", "h"),
            "[h] > .x {}",
        );
        assert_css_eq(
            &shim(".foo ::ng-deep { .bar { .baz { color: red; } } }", "contenta", ""),
            ".foo[contenta] { .bar { .baz { color: red; } } }",
        );
    }

    #[test]
    fn keyframes_and_animations_scoping() {
        assert_eq!(
            shim(
                "@keyframes foo {0% {transform:translate(-50%) scaleX(0);}}",
                "host-a",
                ""
            ),
            "@keyframes host-a_foo {0% {transform:translate(-50%) scaleX(0);}}"
        );
        assert_eq!(
            shim(
                "@-webkit-keyframes foo {0% {-webkit-transform:translate(-50%) scaleX(0);}} ",
                "host-a",
                ""
            ),
            "@-webkit-keyframes host-a_foo {0% {-webkit-transform:translate(-50%) scaleX(0);}}"
        );

        let css = r#"
            div {
                animation: 3s ease reverse foo;
                animation: 5s "forwards" 1s forwards;
                animation: foo 0.5s alternate infinite cubic-bezier(.17, .67, .83, .67);
                animation-name: "bar,, baz", foo, 'ease, linear , inherit', global_anim;
                --variable-animation: foo;
            }
            @keyframes foo {}
            @keyframes forwards {}
            @keyframes 'bar,, baz' {}
            @keyframes 'ease, linear , inherit' {}
            @keyframes reverse {}
        "#;
        let shimmed = shim(css, "host-a", "");
        assert!(shimmed.contains("animation: 3s ease reverse host-a_foo;"));
        assert!(shimmed.contains(r#"animation: 5s "host-a_forwards" 1s forwards;"#));
        assert!(shimmed.contains(
            "animation: host-a_foo 0.5s alternate infinite cubic-bezier(.17, .67, .83, .67);"
        ));
        assert!(shimmed.contains(
            r#"animation-name: "host-a_bar,, baz", host-a_foo, 'host-a_ease, linear , inherit', global_anim;"#
        ));
        assert!(shimmed.contains("--variable-animation: foo;"));
    }

    #[test]
    fn scoped_and_unscoped_at_rules_and_nesting() {
        assert_css_eq(
            &shim(
                "@media screen and (max-width: 800px) {div {font-size: 50px;}} div {}",
                "contenta",
                "",
            ),
            "@media screen and (max-width:800px) {div[contenta] {font-size:50px;}} div[contenta] {}",
        );
        assert_css_eq(
            &shim(
                "@supports (display: flex) {section {display: flex;}}",
                "contenta",
                "",
            ),
            "@supports (display:flex) {section[contenta] {display:flex;}}",
        );
        assert_css_eq(
            &shim(
                "@container max(max-width: 500px) { .item { color: red; } }",
                "host-a",
                "",
            ),
            "@container max(max-width: 500px) { .item[host-a] { color: red; } }",
        );
        assert_css_eq(
            &shim(
                "@scope (.light-scheme) { a { color: darkmagenta; } }",
                "host-a",
                "",
            ),
            "@scope (.light-scheme) { a[host-a] { color: darkmagenta; } }",
        );
        assert_css_eq(
            &shim(
                "@layer utilities {section {display: flex;}}",
                "contenta",
                "",
            ),
            "@layer utilities {section[contenta] {display:flex;}}",
        );
        assert_css_eq(
            &shim("@starting-style { img { border-radius: 50%; } }", "host-a", ""),
            "@starting-style { img[host-a] { border-radius: 50%; } }",
        );
        assert_css_eq(
            &shim(
                "@page { :host ::ng-deep @top-left { content:\"Hamlet\";}}",
                "contenta",
                "h",
            ),
            "@page { @top-left { content:\"Hamlet\";}}",
        );
        assert_css_eq(
            &shim(
                "@font-face { :host ::ng-deep font-family{} }",
                "contenta",
                "h",
            ),
            "@font-face { font-family{}}",
        );
        assert_css_eq(
            &shim(
                r#"@import url("https://fonts.googleapis.com/css2?family=Roboto:wght@400;500&display=swap"); div {}"#,
                "contenta",
                "",
            ),
            r#"@import url("https://fonts.googleapis.com/css2?family=Roboto:wght@400;500&display=swap"); div[contenta] {}"#,
        );

        // CSS Nesting
        assert_css_eq(
            &shim(
                ".parent { color: blue; & .child { color: red; } &.modifier { color: green; } & ~ & { color: orange; } }",
                "contenta",
                "",
            ),
            ".parent[contenta] { color: blue; & .child[contenta] { color: red; } &.modifier[contenta] { color: green; } & ~ & { color: orange; } }",
        );
    }

    #[test]
    fn comments_preservation_and_stripping() {
        assert_eq!(shim("/* b {} */ b {}", "contenta", ""), " b[contenta] {}");
        assert_eq!(
            shim("/* b {}\n */ b {}", "contenta", ""),
            "\n b[contenta] {}"
        );
        assert_eq!(
            shim("b {} /*# sourceMappingURL=data:x */", "contenta", ""),
            "b[contenta] {} /*# sourceMappingURL=data:x */"
        );
        assert_eq!(
            shim(".a > /* comment */ .b {}", "contenta", ""),
            ".a[contenta]    >    .b[contenta] {}"
        );
        assert_eq!(
            shim(".a/* comment */.b {}", "contenta", ""),
            ".a.b[contenta] {}"
        );
    }

    #[test]
    fn css_variables_namespacing() {
        assert_css_eq(
            &namespace_css_variables(".foo { --my-color: red; color: var(--my-color, blue); }"),
            ".foo { --%NS%my-color: red; color: var(--%NS%my-color, blue); }",
        );
        assert_css_eq(
            &namespace_css_variables(
                ".foo { --global--my-color: green; background: var(--global--my-color); }",
            ),
            ".foo { --my-color: green; background: var(--my-color); }",
        );
        assert_eq!(
            namespace_css_variables("/* --bar */ .foo--bar [data---bar] { content: \"--bar\"; }"),
            "/* --bar */ .foo--bar [data---bar] { content: \"--bar\"; }"
        );
        assert_eq!(
            namespace_css_variables("@property --myColor { syntax: \"<color>\"; }"),
            "@property --%NS%myColor { syntax: \"<color>\"; }"
        );
        assert_css_eq(
            &namespace_css_variables("p { --🅰️ngular: red; color: var(--🅰️ngular); }"),
            "p { --%NS%🅰️ngular: red; color: var(--%NS%🅰️ngular); }",
        );
    }

    #[test]
    fn process_rules_and_repeat_groups() {
        let mut captured = Vec::new();
        process_rules("@import a ; b {c {d}} e {f}", |r| {
            captured.push(r.clone());
            r
        });
        assert_eq!(
            captured,
            vec![
                CssRule::new("@import a", "", false),
                CssRule::new("b", "c {d}", true),
                CssRule::new("e", "f", true),
            ]
        );

        let modified = process_rules("@import a; b {c {d}} e {f}", |r| {
            CssRule::new(format!("{}2", r.selector), r.content, false)
        });
        assert_eq!(modified, "@import a2; b2 {c {d}} e2 {f}");

        let mut groups = vec![vec!["a".to_string()], vec!["b".to_string()]];
        repeat_groups(&mut groups, 3);
        assert_eq!(
            groups,
            vec![
                vec!["a".to_string()],
                vec!["b".to_string()],
                vec!["a".to_string()],
                vec!["b".to_string()],
                vec!["a".to_string()],
                vec!["b".to_string()],
            ]
        );
    }

    #[test]
    fn keyframes_escaped_quotes_and_has_selectors() {
        let css = r#"
            div {
                animation: 1s 'f\"oo', 1.5s "ba\'r";
                animation: 3s 'foo\\', 3.5s "b\\\"ar", 4.7s "baz\'";
            }
            @keyframes 'f"oo' {}
            @keyframes 'ba\'r' {}
            @keyframes 'foo\\' {}
            @keyframes 'b\\\"ar' {}
        "#;
        let shimmed = shim(css, "host-a", "");
        assert!(shimmed.contains(r#"animation: 1s 'host-a_f\"oo', 1.5s "host-a_ba\'r";"#));
        assert!(
            shimmed.contains(r#"animation: 3s 'host-a_foo\\', 3.5s "host-a_b\\\"ar", 4.7s "baz\'";"#)
        );

        assert_css_eq(
            &shim(":has(a, b:where(.foo), :is(.bar)) {}", "contenta", "hosta"),
            "[contenta]:has(a, b:where(.foo), :is(.bar)) {}",
        );
        assert_css_eq(
            &shim(":has(.one :host, .two) {}", "contenta", "hosta"),
            "[contenta]:has(.one [hosta], .two) {}",
        );
    }

    #[test]
    fn placeholder_collision_bom_and_js_line_terminator_parity() {
        // SafeSelector single-pass restoration: literal `__ph-0__` / `__esc-ph-0__` in attribute
        // selectors must NOT be re-expanded on a second pass.
        assert_eq!(
            shim(r#"div[data-x="__ph-0__"] {}"#, "contenta", "hosta"),
            r#"div[data-x="__ph-0__"][contenta] {}"#
        );
        assert_eq!(
            shim(r#"div[data-x="__esc-ph-0__"] {}"#, "contenta", "hosta"),
            r#"div[data-x="__esc-ph-0__"][contenta] {}"#
        );
        assert_eq!(
            shim(":nth-child(3n of [foo]) {}", "contenta", "hosta"),
            "[contenta]:nth-child(3n of __ph-0__) {}"
        );
        assert_eq!(
            shim(":where(:nth-child(3n of [foo])) {}", "contenta", "hosta"),
            ":where([contenta]:nth-child(3n of [foo])) {}"
        );

        // UTF-8 BOM (`\u{FEFF}`) and ECMAScript whitespace parity (`\s` / `String.prototype.trim`)
        assert_eq!(
            shim(
                "\u{FEFF}@media screen { div { color: red; } }",
                "contenta",
                "hosta"
            ),
            "@media screen { div[contenta] { color: red; } }"
        );
        assert_eq!(
            shim(
                "\u{FEFF}@keyframes foo {} div { animation: foo 1s; }",
                "host-a",
                ""
            ),
            "@keyframes host-a_foo {} div[host-a] { animation: host-a_foo 1s; }"
        );
        assert_eq!(namespace_css_variables("var(\u{FEFF}--foo)"), "var(\u{FEFF}--%NS%foo)");
        assert_eq!(
            namespace_css_variables("@property\u{FEFF}--foo {}"),
            "@property\u{FEFF}--%NS%foo {}"
        );

        // ECMAScript LineTerminators (`\u{2028}`, `\u{2029}`) are excluded from `.` in `/(\\.)/g`
        assert_eq!(
            shim("div\\\u{2028} a {}", "contenta", "hosta"),
            "div\\\u{2028}[contenta]   a[contenta] {}"
        );
        assert_eq!(
            shim("div\\\u{2029} a {}", "contenta", "hosta"),
            "div\\\u{2029}[contenta]   a[contenta] {}"
        );

        // Additional byte-for-byte parity checks against TypeScript ShadowCss oracle
        assert_eq!(
            shim(":HOST-CONTEXT(.bar) {}", "contenta", "hosta"),
            ".bar[hosta], .bar   [hosta] {}"
        );
        assert_eq!(
            shim(":IS(:host-context(.one)) {}", "contenta", "hosta"),
            ":IS(.one[hosta]), :IS(.one   [hosta]) {}"
        );
        assert_eq!(
            shim(":host-context( , ) .inner {}", "contenta", "hosta"),
            "[hosta]   .inner[contenta] {}"
        );
        assert_eq!(shim("div {}", "[is=my-btn]", "hosta"), "div[my-btn] {}");
        assert_eq!(
            shim("a,\ncontenta div {}", "contenta", "hosta"),
            "a[contenta], \ncontenta div {}"
        );
        assert_eq!(
            shim(
                r#"div { animation: 1s "a;b:c{d}e,f"; } @keyframes "a;b:c{d}e,f" {}"#,
                "host-a",
                ""
            ),
            r#"div[host-a] { animation: 1s "host-a_a;b:c{d}e,f"; } @keyframes "host-a_a;b:c{d}e,f" {}"#
        );
        assert_eq!(
            shim("/* c1 */\r\n/* c2 */ b {}", "contenta", "hosta"),
            "\r\n b[contenta] {}"
        );
        assert_eq!(
            shim("/* c */{ color: red; }", "contenta", "hosta"),
            "{ color: red; }"
        );
        assert_eq!(
            shim("/* c1 */ /* c2 */ { color: red; }", "contenta", "hosta"),
            "    { color: red; }"
        );
        assert_eq!(
            shim("a {}   ; div {}", "contenta", "hosta"),
            "a[contenta] {}   ; div[contenta] {}"
        );
        assert_eq!(
            shim(":where(.one {}", "contenta", "hosta"),
            ":where(.on[contenta]) {}"
        );
        assert_eq!(shim(":where( {}", "contenta", "hosta"), ":where() {}");
        assert_eq!(shim(".a\t.b {}", "contenta", "hosta"), ".a\t.b[contenta] {}");
        assert_eq!(shim(".a\n.b {}", "contenta", "hosta"), ".a\n.b[contenta] {}");
    }
}
