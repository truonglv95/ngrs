//! Port of `@angular/compiler/src/ml_parser/tags.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/tags.ts`

/// The content type of an HTML tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TagContentType {
    RawText,
    EscapableRawText,
    ParsableData,
}

/// Definition of an HTML/XML tag's behavior.
pub trait TagDefinition {
    fn closed_by_parent(&self) -> bool;
    fn implicit_namespace_prefix(&self) -> Option<&str>;
    fn is_void(&self) -> bool;
    fn ignore_first_lf(&self) -> bool;
    fn can_self_close(&self) -> bool;
    fn prevent_namespace_inheritance(&self) -> bool;
    fn is_closed_by_child(&self, name: &str) -> bool;
    fn get_content_type(&self, prefix: Option<&str>) -> TagContentType;
}

/// Splits an element name of the form `:namespace:name` into `(namespace, local_name)`.
///
/// If the element name does not start with `:`, returns `(None, element_name)`.
/// If `fatal` is true (the default), panics on malformed names.
pub fn split_ns_name(element_name: &str, fatal: bool) -> (Option<&str>, &str) {
    let bytes = element_name.as_bytes();
    if bytes.first() != Some(&b':') {
        return (None, element_name);
    }

    let rest = &element_name[1..];
    match rest.find(':') {
        Some(0) | None => {
            if fatal {
                panic!(
                    "Unsupported format \"{}\" expecting \":namespace:name\"",
                    element_name
                );
            }
            (None, element_name)
        }
        Some(colon_idx) => {
            let ns = &element_name[1..1 + colon_idx];
            let name = &element_name[2 + colon_idx..];
            (Some(ns), name)
        }
    }
}

/// Returns `true` if the tag name is `ng-container` (regardless of namespace prefix).
pub fn is_ng_container(tag_name: &str) -> bool {
    split_ns_name(tag_name, false).1 == "ng-container"
}

/// Returns `true` if the tag name is `ng-content` (regardless of namespace prefix).
pub fn is_ng_content(tag_name: &str) -> bool {
    split_ns_name(tag_name, false).1 == "ng-content"
}

/// Returns `true` if the tag name is `ng-template` (regardless of namespace prefix).
pub fn is_ng_template(tag_name: &str) -> bool {
    split_ns_name(tag_name, false).1 == "ng-template"
}

/// Extracts the namespace prefix from a full element name, or `None` if there is no prefix.
pub fn get_ns_prefix(full_name: &str) -> Option<&str> {
    split_ns_name(full_name, false).0
}

/// Merges a namespace prefix and a local name into a full element name.
///
/// If `prefix` is empty, returns just `local_name`.
pub fn merge_ns_and_name(prefix: &str, local_name: &str) -> String {
    if prefix.is_empty() {
        local_name.to_string()
    } else {
        format!(":{prefix}:{local_name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_ns_name_no_prefix() {
        assert_eq!(split_ns_name("div", true), (None, "div"));
    }

    #[test]
    fn split_ns_name_with_prefix() {
        assert_eq!(split_ns_name(":svg:circle", true), (Some("svg"), "circle"));
    }

    #[test]
    fn test_is_ng_container() {
        assert!(is_ng_container("ng-container"));
        assert!(is_ng_container(":svg:ng-container"));
        assert!(!is_ng_container("div"));
    }

    #[test]
    fn test_merge_ns_and_name() {
        assert_eq!(merge_ns_and_name("svg", "circle"), ":svg:circle");
        assert_eq!(merge_ns_and_name("", "div"), "div");
    }

    #[test]
    fn test_get_ns_prefix() {
        assert_eq!(get_ns_prefix(":svg:circle"), Some("svg"));
        assert_eq!(get_ns_prefix("div"), None);
    }
}
