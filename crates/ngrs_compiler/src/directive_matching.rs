//! Port of `@angular/compiler/src/directive_matching.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/directive_matching.ts`

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustc_hash::FxHashMap;

use crate::schema::{ElementSchemaRegistry, MATH_ML_NAMESPACE, SVG_NAMESPACE, SecurityContext};

thread_local! {
    static CSS_SELECTOR_PARSE_CACHE: RefCell<FxHashMap<String, Result<Vec<CssSelector>, String>>> =
        RefCell::new(FxHashMap::default());
}

/// A CSS selector containing an element name, CSS classes, attribute/value pairs,
/// and `:not(...)` negations for matching directive selectors against template nodes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CssSelector {
    pub element: Option<String>,
    pub class_names: Vec<String>,
    /// Selectors are encoded in pairs where:
    /// - even locations are attribute names
    /// - odd locations are attribute values (lowercased, or `""` when valueless).
    pub attrs: Vec<String>,
    pub not_selectors: Vec<CssSelector>,
}

impl CssSelector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse a comma-separated CSS selector string into a list of [`CssSelector`]s.
    ///
    /// Matches Angular's `_SELECTOR_REGEXP`:
    /// `(\:not\()|(([.#]?)[-\w]+)|(?:\[([-.\w*\\$]+)(?:=(["']?)([^\]"']*)\5)?\])|(\))|(\s*,\s*)`
    pub fn parse(selector: &str) -> Result<Vec<CssSelector>, String> {
        if selector.len() <= 256 {
            if let Some(cached) =
                CSS_SELECTOR_PARSE_CACHE.with(|cache| cache.borrow().get(selector).cloned())
            {
                return cached;
            }
            let parsed = Self::parse_uncached(selector);
            CSS_SELECTOR_PARSE_CACHE.with(|cache| {
                let mut map = cache.borrow_mut();
                if map.len() >= 4096 {
                    map.clear();
                }
                map.insert(selector.to_owned(), parsed.clone());
            });
            return parsed;
        }
        Self::parse_uncached(selector)
    }

    fn parse_uncached(selector: &str) -> Result<Vec<CssSelector>, String> {
        let mut results: Vec<CssSelector> = Vec::new();
        let add_result = |res: &mut Vec<CssSelector>, mut css_sel: CssSelector| {
            if !css_sel.not_selectors.is_empty()
                && !css_sel.has_element_selector()
                && css_sel.class_names.is_empty()
                && css_sel.attrs.is_empty()
            {
                css_sel.element = Some("*".to_string());
            }
            res.push(css_sel);
        };

        let mut css_selector = CssSelector::new();
        let mut in_not = false;
        let bytes = selector.as_bytes();
        let len = bytes.len();
        let mut pos = 0;

        while pos < len {
            // 1: `(\:not\()`
            if selector[pos..].starts_with(":not(") {
                if in_not {
                    return Err("Nesting :not in a selector is not allowed".to_string());
                }
                in_not = true;
                css_selector.not_selectors.push(CssSelector::new());
                pos += 5;
                continue;
            }

            // 2: `(([\.\#]?)[-\w]+)`
            if let Some((prefix, ident_start, ident_end)) = match_tag_or_class_or_id(bytes, pos) {
                let current = if in_not {
                    css_selector.not_selectors.last_mut().unwrap()
                } else {
                    &mut css_selector
                };
                let ident = &selector[ident_start..ident_end];
                match prefix {
                    Some(b'#') => current.add_attribute("id", ident),
                    Some(b'.') => current.add_class_name(ident),
                    _ => current.set_element(Some(ident)),
                }
                pos = ident_end;
                continue;
            }

            // 3: `(?:\[([-.\w*\\$]+)(?:=(["']?)([^\]"']*)\5)?\])`
            if let Some((attr_raw, attr_val, next_pos)) = match_attribute_selector(selector, pos) {
                let current = if in_not {
                    css_selector.not_selectors.last_mut().unwrap()
                } else {
                    &mut css_selector
                };
                let unescaped = current.unescape_attribute(attr_raw)?;
                current.add_attribute(&unescaped, attr_val);
                pos = next_pos;
                continue;
            }

            // 4: `(\))`
            if bytes[pos] == b')' {
                in_not = false;
                pos += 1;
                continue;
            }

            // 5: `(\s*,\s*)`
            if let Some(next_pos) = match_comma_separator(selector, pos) {
                if in_not {
                    return Err("Multiple selectors in :not are not supported".to_string());
                }
                add_result(&mut results, css_selector);
                css_selector = CssSelector::new();
                pos = next_pos;
                continue;
            }

            // No alternative matched at `pos`; advance by one UTF-8 character (matching JS `g` exec).
            pos += selector[pos..].chars().next().map_or(1, char::len_utf8);
        }

        add_result(&mut results, css_selector);
        Ok(results)
    }

    /// Unescape `\$` sequences from the CSS attribute selector.
    ///
    /// Returns an error if an unescaped `$` is encountered.
    pub fn unescape_attribute(&self, attr: &str) -> Result<String, String> {
        let mut result = String::with_capacity(attr.len());
        let mut escaping = false;
        for ch in attr.chars() {
            if ch == '\\' {
                escaping = true;
                continue;
            }
            if ch == '$' && !escaping {
                return Err(format!(
                    "Error in attribute selector \"{attr}\". Unescaped \"$\" is not supported. Please escape with \"\\$\"."
                ));
            }
            escaping = false;
            result.push(ch);
        }
        Ok(result)
    }

    /// Escape `\` and `$` sequences for formatting a CSS attribute selector.
    pub fn escape_attribute(&self, attr: &str) -> String {
        let mut out = String::with_capacity(attr.len());
        for ch in attr.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '$' => out.push_str("\\$"),
                _ => out.push(ch),
            }
        }
        out
    }

    pub fn is_element_selector(&self) -> bool {
        self.has_element_selector()
            && self.class_names.is_empty()
            && self.attrs.is_empty()
            && self.not_selectors.is_empty()
    }

    pub fn has_element_selector(&self) -> bool {
        self.element.as_deref().is_some_and(|e| !e.is_empty())
    }

    pub fn set_element(&mut self, element: Option<&str>) {
        self.element = element.map(str::to_string);
    }

    pub fn get_attrs(&self) -> Vec<String> {
        let mut result = Vec::new();
        if !self.class_names.is_empty() {
            result.push("class".to_string());
            result.push(self.class_names.join(" "));
        }
        result.extend(self.attrs.iter().cloned());
        result
    }

    pub fn add_attribute(&mut self, name: &str, value: &str) {
        self.attrs.push(name.to_string());
        self.attrs.push(value.to_lowercase());
    }

    pub fn add_class_name(&mut self, name: &str) {
        self.class_names.push(name.to_lowercase());
    }

    /// Calculate possible [`SecurityContext`]s for binding `prop_name` on elements matching `self`.
    pub fn calc_possible_security_contexts(
        &self,
        registry: &dyn ElementSchemaRegistry,
        prop_name: &str,
        is_attribute: bool,
    ) -> Vec<SecurityContext> {
        if !registry.has_non_none_security_context(prop_name, is_attribute) {
            return vec![SecurityContext::None];
        }
        let mut element_names: Vec<String> = match self.element.as_deref() {
            Some(el) if !el.is_empty() && el != "*" => {
                let mut names = vec![el.to_string()];
                if !registry.has_element(el, &[]) {
                    let svg_el = format!(":{SVG_NAMESPACE}:{el}");
                    let math_el = format!(":{MATH_ML_NAMESPACE}:{el}");
                    if registry.has_element(&svg_el, &[]) {
                        names = vec![svg_el];
                    } else if registry.has_element(&math_el, &[]) {
                        names = vec![math_el];
                    }
                }
                names
            }
            _ => registry.all_known_element_names(),
        };

        if !self.not_selectors.is_empty() {
            let not_element_names: HashSet<String> = self
                .not_selectors
                .iter()
                .filter(|sel| sel.is_element_selector())
                .filter_map(|sel| sel.element.as_deref().map(str::to_lowercase))
                .collect();

            if !not_element_names.is_empty() {
                element_names.retain(|el_name| {
                    let lower = el_name.to_lowercase();
                    !not_element_names.contains(&lower)
                        && !not_element_names.contains(split_ns_name(&lower).1)
                });
            }
        }

        let mut ctxs: Vec<SecurityContext> = element_names
            .iter()
            .map(|el_name| registry.security_context(el_name, prop_name, is_attribute))
            .collect();

        if ctxs.is_empty() {
            vec![SecurityContext::None]
        } else {
            ctxs.sort_by_key(|c| *c as u8);
            ctxs.dedup();
            ctxs
        }
    }
}

/// Calculate possible [`SecurityContext`]s for a selector string (possibly `None` or comma-separated).
pub fn calc_possible_security_contexts(
    registry: &dyn ElementSchemaRegistry,
    selector: Option<&str>,
    prop_name: &str,
    is_attribute: bool,
) -> Vec<SecurityContext> {
    if !registry.has_non_none_security_context(prop_name, is_attribute) {
        return vec![SecurityContext::None];
    }
    let (namespace_key, base_selector) = match selector {
        Some(sel) => {
            let (ns, base) = split_ns_name(sel);
            (ns, Some(base))
        }
        None => (None, None),
    };

    let name_to_context = |el_name: &str| -> SecurityContext {
        let (ns_str, name) = split_ns_name(el_name);
        let ns = ns_str.or(namespace_key);
        if let Some(ns) = ns {
            let full_name = format!(":{ns}:{name}");
            registry.security_context(&full_name, prop_name, is_attribute)
        } else {
            registry.security_context(name, prop_name, is_attribute)
        }
    };

    let mut all_known_elements_lazy: Option<Vec<String>> = None;
    let mut ctxs: Vec<SecurityContext> = match base_selector {
        None => registry
            .all_known_element_names()
            .iter()
            .map(|e| name_to_context(e))
            .collect(),
        Some(base) => {
            let mut list = Vec::new();
            if let Ok(selectors) = CssSelector::parse(base) {
                for sel in selectors {
                    let element_names: Vec<String> = match sel.element.as_deref() {
                        Some(el) if !el.is_empty() && el != "*" => {
                            let mut names = vec![el.to_string()];
                            if !registry.has_element(el, &[]) {
                                let svg_el = format!(":{SVG_NAMESPACE}:{el}");
                                let math_el = format!(":{MATH_ML_NAMESPACE}:{el}");
                                if registry.has_element(&svg_el, &[]) {
                                    names = vec![svg_el];
                                } else if registry.has_element(&math_el, &[]) {
                                    names = vec![math_el];
                                }
                            }
                            names
                        }
                        _ => all_known_elements_lazy
                            .get_or_insert_with(|| registry.all_known_element_names())
                            .clone(),
                    };

                    if sel.not_selectors.is_empty() {
                        for el_name in element_names {
                            list.push(name_to_context(&el_name));
                        }
                    } else {
                        let not_element_names: HashSet<String> = sel
                            .not_selectors
                            .iter()
                            .filter(|s| s.is_element_selector())
                            .filter_map(|s| s.element.as_deref().map(str::to_lowercase))
                            .collect();

                        for el_name in element_names {
                            let lower = el_name.to_lowercase();
                            if !not_element_names.contains(&lower)
                                && !not_element_names.contains(split_ns_name(&lower).1)
                            {
                                list.push(name_to_context(&el_name));
                            }
                        }
                    }
                }
            }
            list
        }
    };

    if ctxs.is_empty() {
        vec![SecurityContext::None]
    } else {
        ctxs.sort_by_key(|c| *c as u8);
        ctxs.dedup();
        ctxs
    }
}

fn split_ns_name(element_name: &str) -> (Option<&str>, &str) {
    if let Some(rest) = element_name.strip_prefix(':')
        && let Some(colon_idx) = rest.find(':')
    {
        return (Some(&rest[..colon_idx]), &rest[colon_idx + 1..]);
    }
    (None, element_name)
}

impl fmt::Display for CssSelector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(el) = &self.element
            && !el.is_empty()
        {
            f.write_str(el)?;
        }
        for klass in &self.class_names {
            write!(f, ".{klass}")?;
        }
        let mut i = 0;
        while i + 1 < self.attrs.len() {
            let name = self.escape_attribute(&self.attrs[i]);
            let value = &self.attrs[i + 1];
            if value.is_empty() {
                write!(f, "[{name}]")?;
            } else {
                write!(f, "[{name}={value}]")?;
            }
            i += 2;
        }
        for not_selector in &self.not_selectors {
            write!(f, ":not({not_selector})")?;
        }
        Ok(())
    }
}

#[inline]
fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

#[inline]
fn is_attr_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'*' | b'\\' | b'$')
}

fn match_tag_or_class_or_id(bytes: &[u8], pos: usize) -> Option<(Option<u8>, usize, usize)> {
    let b0 = bytes[pos];
    let (prefix, start) = if b0 == b'.' || b0 == b'#' {
        (Some(b0), pos + 1)
    } else {
        (None, pos)
    };
    if start >= bytes.len() || !is_ident_char(bytes[start]) {
        return None;
    }
    let mut end = start + 1;
    while end < bytes.len() && is_ident_char(bytes[end]) {
        end += 1;
    }
    Some((prefix, start, end))
}

fn match_attribute_selector(selector: &str, pos: usize) -> Option<(&str, &str, usize)> {
    let bytes = selector.as_bytes();
    if bytes[pos] != b'[' {
        return None;
    }
    let attr_start = pos + 1;
    let mut attr_end = attr_start;
    while attr_end < bytes.len() && is_attr_name_char(bytes[attr_end]) {
        attr_end += 1;
    }
    if attr_end == attr_start || attr_end >= bytes.len() {
        return None;
    }
    let attr_raw = &selector[attr_start..attr_end];
    if bytes[attr_end] == b']' {
        return Some((attr_raw, "", attr_end + 1));
    }
    if bytes[attr_end] == b'=' {
        let val_pos = attr_end + 1;
        if val_pos < bytes.len() && (bytes[val_pos] == b'"' || bytes[val_pos] == b'\'') {
            let quote = bytes[val_pos];
            let v_start = val_pos + 1;
            let mut v_end = v_start;
            while v_end < bytes.len() && !matches!(bytes[v_end], b']' | b'"' | b'\'') {
                v_end += 1;
            }
            if v_end + 1 < bytes.len() && bytes[v_end] == quote && bytes[v_end + 1] == b']' {
                return Some((attr_raw, &selector[v_start..v_end], v_end + 2));
            }
        } else {
            let v_start = val_pos;
            let mut v_end = v_start;
            while v_end < bytes.len() && !matches!(bytes[v_end], b']' | b'"' | b'\'') {
                v_end += 1;
            }
            if v_end < bytes.len() && bytes[v_end] == b']' {
                return Some((attr_raw, &selector[v_start..v_end], v_end + 1));
            }
        }
    }
    None
}

fn match_comma_separator(selector: &str, pos: usize) -> Option<usize> {
    let mut i = pos;
    while let Some(ch) = selector[i..].chars().next() {
        if ch.is_whitespace() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    if selector.as_bytes().get(i) != Some(&b',') {
        return None;
    }
    i += 1;
    while let Some(ch) = selector[i..].chars().next() {
        if ch.is_whitespace() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    Some(i)
}

/// Tracks whether any selector in a comma-separated selector list has already matched
/// during a single [`SelectorMatcher::match_selector`] invocation.
#[derive(Debug)]
pub struct SelectorListContext {
    pub selectors: Vec<CssSelector>,
    already_matched: AtomicBool,
}

impl SelectorListContext {
    pub fn new(selectors: Vec<CssSelector>) -> Self {
        Self {
            selectors,
            already_matched: AtomicBool::new(false),
        }
    }

    pub fn already_matched(&self) -> bool {
        self.already_matched.load(Ordering::Relaxed)
    }

    pub fn set_already_matched(&self, val: bool) {
        self.already_matched.store(val, Ordering::Relaxed);
    }
}

/// Stores selector and callback context for a registered selectable in [`SelectorMatcher`].
#[derive(Debug, Clone)]
pub struct SelectorContext<T> {
    pub selector: CssSelector,
    pub cb_context: T,
    pub list_context: Option<Arc<SelectorListContext>>,
    pub not_selectors: Vec<CssSelector>,
}

impl<T> SelectorContext<T> {
    pub fn new(
        selector: CssSelector,
        cb_context: T,
        list_context: Option<Arc<SelectorListContext>>,
    ) -> Self {
        let not_selectors = selector.not_selectors.clone();
        Self {
            selector,
            cb_context,
            list_context,
            not_selectors,
        }
    }

    pub fn finalize<F>(&self, css_selector: &CssSelector, callback: Option<&mut F>) -> bool
    where
        F: FnMut(&CssSelector, &T),
    {
        let mut dyn_cb: Option<&mut dyn FnMut(&CssSelector, &T)> = match callback {
            Some(cb) => Some(cb),
            None => None,
        };
        self.finalize_dyn(css_selector, &mut dyn_cb)
    }

    fn finalize_dyn(
        &self,
        css_selector: &CssSelector,
        callback: &mut Option<&mut dyn FnMut(&CssSelector, &T)>,
    ) -> bool {
        let mut result = true;
        let not_already_matched = self
            .list_context
            .as_ref()
            .is_none_or(|lc| !lc.already_matched());

        if !self.not_selectors.is_empty() && not_already_matched {
            let not_matcher = SelectorMatcher::create_not_matcher(&self.not_selectors);
            result = !not_matcher.matches(css_selector);
        }
        if result
            && not_already_matched
            && let Some(cb) = callback.as_deref_mut()
        {
            if let Some(lc) = &self.list_context {
                lc.set_already_matched(true);
            }
            cb(&self.selector, &self.cb_context);
        }
        result
    }
}

/// Reads a list of [`CssSelector`]s and calculates which ones match a target [`CssSelector`].
#[derive(Debug)]
pub struct SelectorMatcher<T = ()> {
    element_map: HashMap<String, Vec<SelectorContext<T>>>,
    element_partial_map: HashMap<String, SelectorMatcher<T>>,
    class_map: HashMap<String, Vec<SelectorContext<T>>>,
    class_partial_map: HashMap<String, SelectorMatcher<T>>,
    attr_value_map: HashMap<String, HashMap<String, Vec<SelectorContext<T>>>>,
    attr_value_partial_map: HashMap<String, HashMap<String, SelectorMatcher<T>>>,
    list_contexts: Vec<Arc<SelectorListContext>>,
}

impl<T> Default for SelectorMatcher<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl SelectorMatcher<()> {
    pub fn create_not_matcher(not_selectors: &[CssSelector]) -> SelectorMatcher<()> {
        let mut not_matcher = SelectorMatcher::new();
        not_matcher.add_selectables(not_selectors, ());
        not_matcher
    }
}

impl<T> SelectorMatcher<T> {
    pub fn new() -> Self {
        Self {
            element_map: HashMap::new(),
            element_partial_map: HashMap::new(),
            class_map: HashMap::new(),
            class_partial_map: HashMap::new(),
            attr_value_map: HashMap::new(),
            attr_value_partial_map: HashMap::new(),
            list_contexts: Vec::new(),
        }
    }

    pub fn add_selectables(&mut self, css_selectors: &[CssSelector], callback_ctxt: T)
    where
        T: Clone,
    {
        let list_context = if css_selectors.len() > 1 {
            let lc = Arc::new(SelectorListContext::new(css_selectors.to_vec()));
            self.list_contexts.push(Arc::clone(&lc));
            Some(lc)
        } else {
            None
        };
        for sel in css_selectors {
            self.add_selectable(sel.clone(), callback_ctxt.clone(), list_context.clone());
        }
    }

    /// Add an object that can be found later on by calling [`Self::match_selector`].
    pub fn add_selectable(
        &mut self,
        css_selector: CssSelector,
        callback_ctxt: T,
        list_context: Option<Arc<SelectorListContext>>,
    ) {
        let mut matcher: &mut SelectorMatcher<T> = self;
        let element = css_selector.element.clone().unwrap_or_default();
        let class_names = css_selector.class_names.clone();
        let attrs = css_selector.attrs.clone();
        let selectable = SelectorContext::new(css_selector, callback_ctxt, list_context);

        if !element.is_empty() {
            let is_terminal = attrs.is_empty() && class_names.is_empty();
            if is_terminal {
                Self::add_terminal(&mut matcher.element_map, &element, selectable);
                return;
            }
            matcher = Self::add_partial(&mut matcher.element_partial_map, &element);
        }

        for (i, class_name) in class_names.iter().enumerate() {
            let is_terminal = attrs.is_empty() && i == class_names.len() - 1;
            if is_terminal {
                Self::add_terminal(&mut matcher.class_map, class_name, selectable);
                return;
            }
            matcher = Self::add_partial(&mut matcher.class_partial_map, class_name);
        }

        let mut i = 0;
        while i + 1 < attrs.len() {
            let is_terminal = i + 2 == attrs.len();
            let name = &attrs[i];
            let value = &attrs[i + 1];
            if is_terminal {
                let terminal_values_map = matcher
                    .attr_value_map
                    .entry(name.clone())
                    .or_default();
                Self::add_terminal(terminal_values_map, value, selectable);
                return;
            }
            let partial_values_map = matcher
                .attr_value_partial_map
                .entry(name.clone())
                .or_default();
            matcher = Self::add_partial(partial_values_map, value);
            i += 2;
        }
    }

    fn add_terminal(
        map: &mut HashMap<String, Vec<SelectorContext<T>>>,
        name: &str,
        selectable: SelectorContext<T>,
    ) {
        map.entry(name.to_string()).or_default().push(selectable);
    }

    fn add_partial<'a>(
        map: &'a mut HashMap<String, SelectorMatcher<T>>,
        name: &str,
    ) -> &'a mut SelectorMatcher<T> {
        map.entry(name.to_string()).or_default()
    }

    /// Find objects added via `add_selectable`/`add_selectables` whose CSS selector is contained
    /// in `css_selector`, invoking `matched_callback` for each match.
    pub fn match_selector<F>(&self, css_selector: &CssSelector, mut matched_callback: F) -> bool
    where
        F: FnMut(&CssSelector, &T),
    {
        let mut cb: Option<&mut dyn FnMut(&CssSelector, &T)> = Some(&mut matched_callback);
        self.match_internal(css_selector, &mut cb)
    }

    /// Check whether `css_selector` matches any registered selectable without invoking a callback.
    pub fn matches(&self, css_selector: &CssSelector) -> bool {
        let mut cb: Option<&mut dyn FnMut(&CssSelector, &T)> = None;
        self.match_internal(css_selector, &mut cb)
    }

    /// Collect all matched `(CssSelector, T)` pairs for `css_selector`.
    pub fn match_all(&self, css_selector: &CssSelector) -> Vec<(CssSelector, T)>
    where
        T: Clone,
    {
        let mut out = Vec::new();
        self.match_selector(css_selector, |sel, ctx| {
            out.push((sel.clone(), ctx.clone()));
        });
        out
    }

    fn match_internal(
        &self,
        css_selector: &CssSelector,
        matched_callback: &mut Option<&mut dyn FnMut(&CssSelector, &T)>,
    ) -> bool {
        let mut result = false;

        for lc in &self.list_contexts {
            lc.set_already_matched(false);
        }

        if let Some(element) = css_selector.element.as_deref() {
            if self.match_terminal(&self.element_map, element, css_selector, matched_callback) {
                result = true;
            }
            if self.match_partial(
                &self.element_partial_map,
                element,
                css_selector,
                matched_callback,
            ) {
                result = true;
            }
        }

        for class_name in &css_selector.class_names {
            if self.match_terminal(&self.class_map, class_name, css_selector, matched_callback) {
                result = true;
            }
            if self.match_partial(
                &self.class_partial_map,
                class_name,
                css_selector,
                matched_callback,
            ) {
                result = true;
            }
        }

        let mut i = 0;
        while i + 1 < css_selector.attrs.len() {
            let name = &css_selector.attrs[i];
            let value = &css_selector.attrs[i + 1];

            if let Some(terminal_values_map) = self.attr_value_map.get(name) {
                if !value.is_empty()
                    && self.match_terminal(terminal_values_map, "", css_selector, matched_callback)
                {
                    result = true;
                }
                if self.match_terminal(terminal_values_map, value, css_selector, matched_callback) {
                    result = true;
                }
            }

            if let Some(partial_values_map) = self.attr_value_partial_map.get(name) {
                if !value.is_empty()
                    && self.match_partial(partial_values_map, "", css_selector, matched_callback)
                {
                    result = true;
                }
                if self.match_partial(partial_values_map, value, css_selector, matched_callback) {
                    result = true;
                }
            }

            i += 2;
        }

        result
    }

    fn match_terminal(
        &self,
        map: &HashMap<String, Vec<SelectorContext<T>>>,
        name: &str,
        css_selector: &CssSelector,
        matched_callback: &mut Option<&mut dyn FnMut(&CssSelector, &T)>,
    ) -> bool {
        let exact = map.get(name).map_or(&[][..], Vec::as_slice);
        let star = map.get("*").map_or(&[][..], Vec::as_slice);
        if exact.is_empty() && star.is_empty() {
            return false;
        }
        let mut result = false;
        for selectable in exact.iter().chain(star.iter()) {
            if selectable.finalize_dyn(css_selector, matched_callback) {
                result = true;
            }
        }
        result
    }

    fn match_partial(
        &self,
        map: &HashMap<String, SelectorMatcher<T>>,
        name: &str,
        css_selector: &CssSelector,
        matched_callback: &mut Option<&mut dyn FnMut(&CssSelector, &T)>,
    ) -> bool {
        let Some(nested_selector) = map.get(name) else {
            return false;
        };
        nested_selector.match_internal(css_selector, matched_callback)
    }
}

/// Matches template nodes against a registry keyed by tag name (`foreignImports`).
#[derive(Debug, Clone, Default)]
pub struct SelectorlessMatcher<T> {
    registry: HashMap<String, Vec<T>>,
}

impl<T> SelectorlessMatcher<T> {
    pub fn new(registry: HashMap<String, Vec<T>>) -> Self {
        Self { registry }
    }

    pub fn match_name(&self, name: &str) -> &[T] {
        self.registry.get(name).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::DomElementSchemaRegistry;

    fn get_selector_for(tag: &str, attrs: &[(&str, &str)], classes: &str) -> CssSelector {
        let mut selector = CssSelector::new();
        selector.set_element(Some(tag));
        for &(name, val) in attrs {
            selector.add_attribute(name, val);
        }
        for c_name in classes.split_whitespace() {
            selector.add_class_name(c_name);
        }
        if classes.trim().is_empty() {
            selector.add_class_name("");
        }
        selector
    }

    #[test]
    fn parse_element_class_id_and_attrs() {
        let s = &CssSelector::parse("sometag").unwrap()[0];
        assert_eq!(s.element.as_deref(), Some("sometag"));
        assert_eq!(s.to_string(), "sometag");
        assert!(s.is_element_selector());

        let s = &CssSelector::parse(".someClass").unwrap()[0];
        assert_eq!(s.class_names, vec!["someclass"]);
        assert_eq!(s.to_string(), ".someclass");
        assert!(!s.is_element_selector());

        let s = &CssSelector::parse("#some-value").unwrap()[0];
        assert_eq!(s.attrs, vec!["id", "some-value"]);
        assert_eq!(s.to_string(), "[id=some-value]");

        let s = &CssSelector::parse("[attrname]").unwrap()[0];
        assert_eq!(s.attrs, vec!["attrname", ""]);
        assert_eq!(s.to_string(), "[attrname]");

        let s = &CssSelector::parse("[attrname=attrvalue]").unwrap()[0];
        assert_eq!(s.attrs, vec!["attrname", "attrvalue"]);
        assert_eq!(s.to_string(), "[attrname=attrvalue]");

        let s = &CssSelector::parse("[attrname=\"attrvalue\"]").unwrap()[0];
        assert_eq!(s.attrs, vec!["attrname", "attrvalue"]);
        assert_eq!(s.to_string(), "[attrname=attrvalue]");

        let s = &CssSelector::parse("[attrname='attrvalue']").unwrap()[0];
        assert_eq!(s.attrs, vec!["attrname", "attrvalue"]);
        assert_eq!(s.to_string(), "[attrname=attrvalue]");

        let s = &CssSelector::parse("sometag[attrname=attrvalue].someclass").unwrap()[0];
        assert_eq!(s.element.as_deref(), Some("sometag"));
        assert_eq!(s.attrs, vec!["attrname", "attrvalue"]);
        assert_eq!(s.class_names, vec!["someclass"]);
        assert_eq!(s.to_string(), "sometag.someclass[attrname=attrvalue]");
        assert_eq!(
            s.get_attrs(),
            vec!["class", "someclass", "attrname", "attrvalue"]
        );
    }

    #[test]
    fn parse_escaped_and_unescaped_dollar_in_attrs() {
        let s = &CssSelector::parse(r"[attrname\$]").unwrap()[0];
        assert_eq!(s.attrs, vec!["attrname$", ""]);
        assert_eq!(s.to_string(), r"[attrname\$]");

        let s = &CssSelector::parse(r"[\$attrname]").unwrap()[0];
        assert_eq!(s.attrs, vec!["$attrname", ""]);
        assert_eq!(s.to_string(), r"[\$attrname]");

        let s = &CssSelector::parse(r"[foo\$bar]").unwrap()[0];
        assert_eq!(s.attrs, vec!["foo$bar", ""]);
        assert_eq!(s.to_string(), r"[foo\$bar]");

        for bad in ["[attrname$]", "[$attrname]", "[foo$bar]", r"[foo\$bar$]"] {
            let err = CssSelector::parse(bad).unwrap_err();
            assert!(err.contains("Unescaped \"$\" is not supported"), "{err}");
        }
    }

    #[test]
    fn parse_not_and_lists_and_errors() {
        let s = &CssSelector::parse("sometag:not([attrname=attrvalue].someclass)").unwrap()[0];
        assert_eq!(s.element.as_deref(), Some("sometag"));
        assert!(s.attrs.is_empty());
        assert!(s.class_names.is_empty());
        assert_eq!(s.not_selectors[0].element, None);
        assert_eq!(s.not_selectors[0].attrs, vec!["attrname", "attrvalue"]);
        assert_eq!(s.not_selectors[0].class_names, vec!["someclass"]);
        assert_eq!(
            s.to_string(),
            "sometag:not(.someclass[attrname=attrvalue])"
        );

        let s = &CssSelector::parse(":not([attrname=attrvalue].someclass)").unwrap()[0];
        assert_eq!(s.element.as_deref(), Some("*"));
        assert_eq!(s.to_string(), "*:not(.someclass[attrname=attrvalue])");

        assert_eq!(
            CssSelector::parse("sometag:not(:not([attrname=attrvalue].someclass))").unwrap_err(),
            "Nesting :not in a selector is not allowed"
        );
        assert_eq!(
            CssSelector::parse("sometag:not(a,b)").unwrap_err(),
            "Multiple selectors in :not are not supported"
        );

        let list =
            CssSelector::parse("input[type=text], :not(textarea), textbox:not(.special)").unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].element.as_deref(), Some("input"));
        assert_eq!(list[0].attrs, vec!["type", "text"]);
        assert_eq!(list[1].element.as_deref(), Some("*"));
        assert_eq!(list[1].not_selectors[0].element.as_deref(), Some("textarea"));
        assert_eq!(list[2].element.as_deref(), Some("textbox"));
        assert_eq!(list[2].not_selectors[0].class_names, vec!["special"]);
    }

    #[test]
    fn matcher_element_class_and_attributes() {
        let mut matcher = SelectorMatcher::new();
        let s1 = CssSelector::parse("someTag").unwrap();
        matcher.add_selectables(&s1, 1);

        assert!(!matcher.matches(&get_selector_for("SOMEOTHERTAG", &[], "")));
        assert!(!matcher.matches(&get_selector_for("SOMETAG", &[], "")));
        assert_eq!(
            matcher.match_all(&get_selector_for("someTag", &[], "")),
            vec![(s1[0].clone(), 1)]
        );

        let mut matcher = SelectorMatcher::new();
        let s1 = CssSelector::parse(".someClass").unwrap();
        let s2 = CssSelector::parse(".someClass.class2").unwrap();
        matcher.add_selectables(&s1, 1);
        matcher.add_selectables(&s2, 2);

        assert!(!matcher.matches(&get_selector_for("", &[], "SOMEOTHERCLASS")));
        assert_eq!(
            matcher.match_all(&get_selector_for("", &[], "SOMECLASS")),
            vec![(s1[0].clone(), 1)]
        );
        assert_eq!(
            matcher.match_all(&get_selector_for("", &[], "someClass class2")),
            vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]
        );
    }

    #[test]
    fn matcher_attrs_case_dollar_dot_and_order_independence() {
        let mut matcher = SelectorMatcher::new();
        let s1 = CssSelector::parse("[someAttr]").unwrap();
        let s2 = CssSelector::parse("[someAttr][someAttr2]").unwrap();
        matcher.add_selectables(&s1, 1);
        matcher.add_selectables(&s2, 2);

        assert!(!matcher.matches(&get_selector_for("", &[("SOMEATTR", "someValue")], "")));
        assert_eq!(
            matcher.match_all(&get_selector_for(
                "",
                &[("someAttr2", "someValue"), ("someAttr", "")],
                ""
            )),
            vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]
        );

        // Valueless DOM attr matched only once
        let mut matcher = SelectorMatcher::new();
        let s1 = CssSelector::parse("[some-decor]").unwrap();
        matcher.add_selectables(&s1, 1);
        let mut el_sel = CssSelector::new();
        el_sel.add_attribute("some-decor", "");
        assert_eq!(matcher.match_all(&el_sel), vec![(s1[0].clone(), 1)]);

        // Dot and escaped $ in attribute names
        let mut matcher = SelectorMatcher::new();
        let s_dot = CssSelector::parse("[foo.bar]").unwrap();
        let s_dollar1 = CssSelector::parse(r"[some-\$Attr]").unwrap();
        let s_dollar2 = CssSelector::parse(r"[some-\$Attr][some-\$-attr]").unwrap();
        matcher.add_selectables(&s_dot, 10);
        matcher.add_selectables(&s_dollar1, 1);
        matcher.add_selectables(&s_dollar2, 2);

        assert_eq!(
            matcher.match_all(&get_selector_for("", &[("foo.bar", "")], "")),
            vec![(s_dot[0].clone(), 10)]
        );
        assert!(!matcher.matches(&get_selector_for("", &[(r"some\$Attr", "")], "")));
        assert_eq!(
            matcher.match_all(&get_selector_for(
                "",
                &[("some-$-attr", "someValue"), ("some-$Attr", "")],
                ""
            )),
            vec![(s_dollar1[0].clone(), 1), (s_dollar2[0].clone(), 2)]
        );

        // Order independence
        let mut matcher = SelectorMatcher::new();
        let s1 = CssSelector::parse("[someAttr].someClass").unwrap();
        let s2 = CssSelector::parse(".someClass[someAttr]").unwrap();
        matcher.add_selectables(&s1, 1);
        matcher.add_selectables(&s2, 2);
        assert_eq!(
            matcher.match_all(&CssSelector::parse(".someClass[someAttr]").unwrap()[0]),
            vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]
        );
    }

    #[test]
    fn matcher_not_selectors_and_selector_lists() {
        let mut matcher = SelectorMatcher::new();
        matcher.add_selectables(&CssSelector::parse("p:not(.someClass)").unwrap(), 1);
        matcher.add_selectables(&CssSelector::parse("p:not([someAttr])").unwrap(), 2);
        matcher.add_selectables(&CssSelector::parse(":not(.someClass)").unwrap(), 3);
        matcher.add_selectables(&CssSelector::parse(":not(p)").unwrap(), 4);
        matcher.add_selectables(&CssSelector::parse(":not(p[someAttr])").unwrap(), 5);

        assert!(!matcher.matches(&get_selector_for("p", &[("someAttr", "")], "someClass")));

        let mut matcher = SelectorMatcher::new();
        let s1 = CssSelector::parse("p:not(.someClass)").unwrap();
        let s2 = CssSelector::parse("p:not(.someOtherClass[someAttr])").unwrap();
        let s3 = CssSelector::parse(":not(.someClass)").unwrap();
        let s4 = CssSelector::parse(":not(.someOtherClass[someAttr])").unwrap();
        matcher.add_selectables(&s1, 1);
        matcher.add_selectables(&s2, 2);
        matcher.add_selectables(&s3, 3);
        matcher.add_selectables(&s4, 4);

        assert_eq!(
            matcher.match_all(&get_selector_for(
                "p",
                &[("someOtherAttr", "")],
                "someOtherClass"
            )),
            vec![
                (s1[0].clone(), 1),
                (s2[0].clone(), 2),
                (s3[0].clone(), 3),
                (s4[0].clone(), 4),
            ]
        );

        // Multiple :not selectors
        let mut matcher = SelectorMatcher::new();
        matcher.add_selectables(&CssSelector::parse("div:not([a]):not([b])").unwrap(), 1);
        assert!(!matcher.matches(&get_selector_for("div", &[("a", "")], "")));
        assert!(!matcher.matches(&get_selector_for("div", &[("b", "")], "")));
        assert!(matcher.matches(&get_selector_for("div", &[("c", "")], "")));

        // Selector list deduplication via SelectorListContext
        let mut matcher = SelectorMatcher::new();
        let s_list = CssSelector::parse("input, .someClass").unwrap();
        matcher.add_selectables(&s_list, 1);
        let matched = matcher.match_all(&get_selector_for("input", &[], "someclass"));
        assert_eq!(matched, vec![(s_list[0].clone(), 1)]);
    }

    #[test]
    fn security_contexts_calculation() {
        let registry = DomElementSchemaRegistry;
        let a_sel = &CssSelector::parse("a").unwrap()[0];
        assert_eq!(
            a_sel.calc_possible_security_contexts(&registry, "href", false),
            vec![SecurityContext::Url]
        );

        let iframe_sel = &CssSelector::parse("iframe").unwrap()[0];
        assert_eq!(
            iframe_sel.calc_possible_security_contexts(&registry, "src", false),
            vec![SecurityContext::ResourceUrl]
        );

        let all_href = &CssSelector::parse("[href]").unwrap()[0];
        let all_href_ctxs = all_href.calc_possible_security_contexts(&registry, "href", false);
        assert!(all_href_ctxs.contains(&SecurityContext::Url));
        assert!(all_href_ctxs.contains(&SecurityContext::ResourceUrl));

        let safe_href = &CssSelector::parse("[href]:not(link):not(base)").unwrap()[0];
        let safe_href_ctxs = safe_href.calc_possible_security_contexts(&registry, "href", false);
        assert!(safe_href_ctxs.contains(&SecurityContext::Url));
        assert!(!safe_href_ctxs.contains(&SecurityContext::ResourceUrl));

        let fn_ctxs = calc_possible_security_contexts(
            &registry,
            Some("a, iframe"),
            "src",
            false,
        );
        assert_eq!(
            fn_ctxs,
            vec![SecurityContext::None, SecurityContext::ResourceUrl]
        );
    }

    #[test]
    fn selectorless_matcher_lookup() {
        let mut reg = HashMap::new();
        reg.insert("MyComp".to_string(), vec![10, 20]);
        let matcher = SelectorlessMatcher::new(reg);
        assert_eq!(matcher.match_name("MyComp"), &[10, 20]);
        assert_eq!(matcher.match_name("Unknown"), &[] as &[i32]);
    }
}
