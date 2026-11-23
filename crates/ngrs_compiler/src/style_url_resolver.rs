//! Port of `@angular/compiler/src/style_url_resolver.ts`
//!
//! Some of the original logic comes from `WebComponents.JS`
//! (`https://github.com/webcomponents/webcomponentsjs/blob/master/src/HTMLImports/path.js`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/style_url_resolver.ts`

/// Determines whether a stylesheet URL is resolvable by the Angular compiler.
///
/// Returns `false` if `url` is `None`, empty, starts with `'/'`, or specifies a URL scheme
/// other than `package:` or `asset:`.
pub fn is_style_url_resolvable(url: Option<&str>) -> bool {
    let Some(url) = url else {
        return false;
    };
    if url.is_empty() || url.starts_with('/') {
        return false;
    }

    // Equivalent to `const URL_WITH_SCHEMA_REGEXP = /^([^:/?#]+):/;`
    match extract_url_scheme(url) {
        None => true,
        Some(scheme) => scheme == "package" || scheme == "asset",
    }
}

fn extract_url_scheme(url: &str) -> Option<&str> {
    let idx = url.find([':', '/', '?', '#'])?;
    if idx > 0 && url.as_bytes()[idx] == b':' {
        Some(&url[..idx])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::is_style_url_resolvable;

    #[test]
    fn should_resolve_relative_urls() {
        assert!(is_style_url_resolvable(Some("someUrl.css")));
        assert!(is_style_url_resolvable(Some("./someUrl.css")));
        assert!(is_style_url_resolvable(Some("../dir/someUrl.css")));
        assert!(is_style_url_resolvable(Some("dir/sub:name.css")));
        assert!(is_style_url_resolvable(Some("someUrl.css?query=a:b")));
        assert!(is_style_url_resolvable(Some("someUrl.css#hash:val")));
    }

    #[test]
    fn should_resolve_package_and_asset_urls() {
        assert!(is_style_url_resolvable(Some("package:someUrl.css")));
        assert!(is_style_url_resolvable(Some("asset:someUrl.css")));
    }

    #[test]
    fn should_not_resolve_empty_urls() {
        assert!(!is_style_url_resolvable(None));
        assert!(!is_style_url_resolvable(Some("")));
    }

    #[test]
    fn should_not_resolve_urls_with_other_schema() {
        assert!(!is_style_url_resolvable(Some("http://otherurl")));
        assert!(!is_style_url_resolvable(Some("https://otherurl/a.css")));
        assert!(!is_style_url_resolvable(Some("data:text/css,body{}")));
    }

    #[test]
    fn should_not_resolve_urls_with_absolute_paths() {
        assert!(!is_style_url_resolvable(Some("/otherurl")));
        assert!(!is_style_url_resolvable(Some("//otherurl")));
    }
}
