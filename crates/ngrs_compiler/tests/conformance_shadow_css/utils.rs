//! Port of `@angular/compiler/test/shadow_css/utils.ts`

use ngrs_compiler::shadow_css::ShadowCss;

pub fn shim(css: &str, content_attr: &str) -> String {
    shim_with_host(css, content_attr, "")
}

pub fn shim_with_host(css: &str, content_attr: &str, host_attr: &str) -> String {
    let shadow_css = ShadowCss::new();
    shadow_css.shim_css_text(css, content_attr, host_attr)
}

/// 1:1 port of `extractCssContent(css)` from `@angular/compiler/test/shadow_css/utils.ts`:
/// ```ts
/// function extractCssContent(css: string): string {
///   return css
///     .replace(/^\n\s+/, '')
///     .replace(/\n\s+$/, '')
///     .replace(/\s+/g, ' ')
///     .replace(/:\s/g, ':')
///     .replace(/ }/g, '}');
/// }
/// ```
pub fn extract_css_content(css: &str) -> String {
    let mut s = css.to_string();

    // .replace(/^\n\s+/, '')
    if let Some(after_nl) = s.strip_prefix('\n') {
        let trimmed = after_nl.trim_start_matches(char::is_whitespace);
        if trimmed.len() < after_nl.len() {
            s = trimmed.to_string();
        }
    }

    // .replace(/\n\s+$/, '')
    let non_ws_end = s.trim_end_matches(char::is_whitespace).len();
    if let Some(rel_nl) = s[non_ws_end..].find('\n') {
        let nl_pos = non_ws_end + rel_nl;
        if nl_pos + 1 < s.len() {
            s.truncate(nl_pos);
        }
    }

    // .replace(/\s+/g, ' ')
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

    // .replace(/:\s/g, ':').replace(/ }/g, '}')
    collapsed.replace(": ", ":").replace(" }", "}")
}

#[track_caller]
pub fn expect_equal_css(actual: &str, expected: &str) {
    let actual_css = extract_css_content(actual);
    let expected_css = extract_css_content(expected);
    assert_eq!(
        actual_css, expected_css,
        "Expected '{actual_css}' to equal '{expected_css}'\n  raw actual:   {actual:?}\n  raw expected: {expected:?}"
    );
}
