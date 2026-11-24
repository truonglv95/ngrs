//! `JSDoc` description, tag, and raw comment extraction with Angular `@` decorator and control-flow
//! escaping.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/jsdoc_extractor.ts`.

use tsrs_ast::{
    ExternalModuleIndicatorOptions, Kind, Node, NodeDataTag, NodeList, SourceFile,
    SourceFileParseOptions, get_next_jsdoc_comment_location, get_source_file_of_node,
    is_class_declaration, is_identifier, is_qualified_name, is_variable_declaration,
    is_variable_declaration_list, is_variable_statement,
};
use tsrs_core::{P, ScriptKind, tspath};
use tsrs_parser::parse_source_file_owned;

use super::entities::JsDocTagEntry;
use super::filters::node_text;

const ANGULAR_AT_KEYWORDS: &[&str] = &[
    "Injectable",
    "Component",
    "Directive",
    "Pipe",
    "NgModule",
    "Input",
    "Output",
    "HostBinding",
    "HostListener",
    "Inject",
    "Optional",
    "Self",
    "Host",
    "SkipSelf",
    "ViewChild",
    "ViewChildren",
    "ContentChild",
    "ContentChildren",
    "if",
    "else",
    "for",
    "switch",
    "case",
    "default",
    "empty",
    "defer",
    "placeholder",
    "loading",
    "error",
    "let",
];

/// Extracts all `JSDoc` tags applied to `node`.
pub fn extract_jsdoc_tags(node: P<Node>) -> Vec<JsDocTagEntry> {
    if node.kind() == Kind::Parameter {
        let mut out = Vec::new();
        for &jsdoc in find_jsdoc_nodes(node) {
            if let Some(tags) = jsdoc.as_jsdoc().tags() {
                for &tag in tags.nodes() {
                    out.push(jsdoc_tag_to_entry(tag, None));
                }
            }
        }
        return out;
    }

    let raw = extract_raw_jsdoc(node);
    if raw.is_empty() {
        return Vec::new();
    }

    let Some((escaped_sf, escaped_cls)) = parse_escaped_jsdoc(&raw) else {
        return Vec::new();
    };

    let mut result = Vec::new();
    for &jsdoc in escaped_cls.jsdoc(Some(escaped_sf.get())) {
        if let Some(tags) = jsdoc.as_jsdoc().tags() {
            for &tag in tags.nodes() {
                result.push(jsdoc_tag_to_entry(tag, Some(escaped_sf)));
            }
        }
    }
    result
}

/// Extracts the `JSDoc` description text for `node`, or `""` if none is present.
pub fn extract_jsdoc_description(node: P<Node>) -> String {
    if node.kind() == Kind::Parameter {
        // 1. Direct inline `/** ... */` JSDoc on the parameter node itself.
        let direct_jsdocs = node.jsdoc(None);
        if let Some(&first_jsdoc) = direct_jsdocs.first()
            && let Some(desc) = format_jsdoc_comment_list(Some(first_jsdoc.as_jsdoc().comment()))
            && !desc.is_empty()
        {
            return unescape_angular_decorators(&desc);
        }

        // 2. Look up `@param <name>` on the enclosing function/method/constructor/signature!
        let param_name = node.name().map_or_else(String::new, node_text);
        if !param_name.is_empty()
            && let Some(parent_fn) = node.parent()
        {
            let parent_raw = extract_raw_jsdoc(parent_fn);
            if !parent_raw.is_empty()
                && let Some((escaped_sf, escaped_cls)) = parse_escaped_jsdoc(&parent_raw)
            {
                for &jsdoc in escaped_cls.jsdoc(Some(escaped_sf.get())) {
                    if let Some(tags) = jsdoc.as_jsdoc().tags() {
                        for &tag in tags.nodes() {
                            if tag.kind() == Kind::JSDocParameterTag {
                                let ptag = tag.as_jsdoc_parameter_or_property_tag();
                                if entity_name_str(ptag.name()) == param_name {
                                    let comment = get_jsdoc_tag_comment(tag, Some(escaped_sf))
                                        .unwrap_or_default();
                                    return unescape_angular_decorators(&comment);
                                }
                            }
                        }
                    }
                }
            }
        }

        return String::new();
    }

    let raw = extract_raw_jsdoc(node);
    if raw.is_empty() {
        return String::new();
    }

    let Some((escaped_sf, escaped_cls)) = parse_escaped_jsdoc(&raw) else {
        return String::new();
    };

    let Some(&jsdoc) = escaped_cls.jsdoc(Some(escaped_sf.get())).first() else {
        return String::new();
    };

    let description =
        format_jsdoc_comment_list(Some(jsdoc.as_jsdoc().comment())).unwrap_or_default();
    unescape_angular_decorators(&description)
}

/// Extracts the raw `/** ... */` `JSDoc` comment block attached to `node`, or `""` if none exists.
pub fn extract_raw_jsdoc(node: P<Node>) -> String {
    let jsdocs = find_jsdoc_nodes(node);
    let Some(&jsdoc) = jsdocs.first() else {
        return String::new();
    };

    if let Some(sf) = get_source_file_of_node(jsdoc).or_else(|| get_source_file_of_node(node))
        && let Some(pos) = jsdoc.pos().source_offset()
        && let Some(end) = jsdoc.end().source_offset()
    {
        let text = sf.text();
        let s = (pos as usize).min(text.len());
        let e = (end as usize).min(text.len());
        if s <= e && text.is_char_boundary(s) && text.is_char_boundary(e) {
            return unescape_angular_decorators(text[s..e].trim());
        }
    }

    String::new()
}

/// Escapes `@Decorator` and `@if`/`@for`/`@defer` Angular template control flow tokens inside a
/// raw `JSDoc` comment so the TypeScript `JSDoc` parser does not treat them as `@tag` annotations.
pub fn escape_angular_decorators(comment: &str) -> String {
    if !comment.contains('@') {
        return comment.to_owned();
    }

    let mut out = String::with_capacity(comment.len() + 16);
    let bytes = comment.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'@' {
            let ident_start = i + 1;
            let mut ident_end = ident_start;
            while ident_end < bytes.len()
                && (bytes[ident_end].is_ascii_alphanumeric()
                    || bytes[ident_end] == b'_'
                    || bytes[ident_end] == b'$')
            {
                ident_end += 1;
            }
            let ident = &comment[ident_start..ident_end];
            if !ident.is_empty() && ANGULAR_AT_KEYWORDS.contains(&ident) {
                out.push_str("_NG_AT_");
                i += 1;
                continue;
            }
        }
        let ch = comment[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Reverses [`escape_angular_decorators`].
#[inline]
pub fn unescape_angular_decorators(comment: &str) -> String {
    comment.replace("_NG_AT_", "@")
}

// ============================================================================
// Internal JSDoc AST Helpers
// ============================================================================

fn find_jsdoc_nodes(node: P<Node>) -> &'static [P<Node>] {
    let direct = node.jsdoc(None);
    if !direct.is_empty() {
        return direct;
    }

    // Walk up `VariableDeclaration` -> `VariableDeclarationList` -> `VariableStatement`
    // (including second+ declarations in `export const A = 1, B = 2;`) as well as standard
    // TypeScript `getNextJSDocCommentLocation` hosts.
    if is_variable_declaration(node)
        && let Some(list) = node.parent()
        && is_variable_declaration_list(list)
        && let Some(stmt) = list.parent()
        && is_variable_statement(stmt)
    {
        let stmt_jsdocs = stmt.jsdoc(None);
        if !stmt_jsdocs.is_empty() {
            return stmt_jsdocs;
        }
    }

    let mut current = get_next_jsdoc_comment_location(node);
    while let Some(cur) = current {
        let jsdocs = cur.jsdoc(None);
        if !jsdocs.is_empty() {
            return jsdocs;
        }
        current = get_next_jsdoc_comment_location(cur);
    }

    &[]
}

fn parse_escaped_jsdoc(raw_comment: &str) -> Option<(P<SourceFile>, P<Node>)> {
    let escaped = escape_angular_decorators(raw_comment);
    let source = format!("{escaped}\nclass X {{}}");
    let opts = SourceFileParseOptions {
        file_name: "/x.ts".to_owned(),
        path: tspath::Path::from("/x.ts"),
        external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
    };
    let sf = parse_source_file_owned(opts, source, ScriptKind::TS);
    let cls = sf
        .statements
        .nodes()
        .iter()
        .copied()
        .find(|&s| is_class_declaration(s))?;
    Some((sf, cls))
}

fn jsdoc_tag_to_entry(tag: P<Node>, sf: Option<P<SourceFile>>) -> JsDocTagEntry {
    let name = get_jsdoc_tag_name(tag);
    let comment = get_jsdoc_tag_comment(tag, sf).unwrap_or_default();
    JsDocTagEntry {
        name,
        comment: unescape_angular_decorators(&comment),
    }
}

fn get_jsdoc_tag_name(tag: P<Node>) -> String {
    if tag.data_tag() == NodeDataTag::JSDocUnknownTag {
        return entity_name_str(tag.as_jsdoc_unknown_tag().tag_name());
    }
    let tag_name_node = match tag.kind() {
        Kind::JSDocParameterTag | Kind::JSDocPropertyTag => {
            tag.as_jsdoc_parameter_or_property_tag().tag_name()
        }
        Kind::JSDocReturnTag => tag.as_jsdoc_return_tag().tag_name(),
        Kind::JSDocTypeTag => tag.as_jsdoc_type_tag().tag_name(),
        Kind::JSDocTemplateTag => tag.as_jsdoc_template_tag().tag_name(),
        Kind::JSDocPublicTag => tag.as_jsdoc_public_tag().tag_name(),
        Kind::JSDocPrivateTag => tag.as_jsdoc_private_tag().tag_name(),
        Kind::JSDocProtectedTag => tag.as_jsdoc_protected_tag().tag_name(),
        Kind::JSDocReadonlyTag => tag.as_jsdoc_readonly_tag().tag_name(),
        Kind::JSDocOverrideTag => tag.as_jsdoc_override_tag().tag_name(),
        Kind::JSDocDeprecatedTag => tag.as_jsdoc_deprecated_tag().tag_name(),
        Kind::JSDocSeeTag => tag.as_jsdoc_see_tag().tag_name(),
        Kind::JSDocImplementsTag => tag.as_jsdoc_implements_tag().tag_name(),
        Kind::JSDocAugmentsTag => tag.as_jsdoc_augments_tag().tag_name(),
        Kind::JSDocSatisfiesTag => tag.as_jsdoc_satisfies_tag().tag_name(),
        Kind::JSDocThrowsTag => tag.as_jsdoc_throws_tag().tag_name(),
        Kind::JSDocThisTag => tag.as_jsdoc_this_tag().tag_name(),
        Kind::JSDocImportTag => tag.as_jsdoc_import_tag().tag_name(),
        Kind::JSDocCallbackTag => tag.as_jsdoc_callback_tag().tag_name(),
        Kind::JSDocOverloadTag => tag.as_jsdoc_overload_tag().tag_name(),
        Kind::JSDocTypedefTag => tag.as_jsdoc_typedef_tag().tag_name(),
        _ => return String::new(),
    };
    entity_name_str(tag_name_node)
}

fn get_jsdoc_tag_comment(tag: P<Node>, sf: Option<P<SourceFile>>) -> Option<String> {
    let comment_list = if tag.data_tag() == NodeDataTag::JSDocUnknownTag {
        tag.as_jsdoc_unknown_tag().comment()
    } else {
        match tag.kind() {
            Kind::JSDocParameterTag | Kind::JSDocPropertyTag => {
                tag.as_jsdoc_parameter_or_property_tag().comment()
            }
        Kind::JSDocReturnTag => tag.as_jsdoc_return_tag().comment(),
        Kind::JSDocTypeTag => tag.as_jsdoc_type_tag().comment(),
        Kind::JSDocTemplateTag => tag.as_jsdoc_template_tag().comment(),
        Kind::JSDocPublicTag => tag.as_jsdoc_public_tag().comment(),
        Kind::JSDocPrivateTag => tag.as_jsdoc_private_tag().comment(),
        Kind::JSDocProtectedTag => tag.as_jsdoc_protected_tag().comment(),
        Kind::JSDocReadonlyTag => tag.as_jsdoc_readonly_tag().comment(),
        Kind::JSDocOverrideTag => tag.as_jsdoc_override_tag().comment(),
        Kind::JSDocDeprecatedTag => tag.as_jsdoc_deprecated_tag().comment(),
        Kind::JSDocSeeTag => tag.as_jsdoc_see_tag().comment(),
        Kind::JSDocImplementsTag => tag.as_jsdoc_implements_tag().comment(),
        Kind::JSDocAugmentsTag => tag.as_jsdoc_augments_tag().comment(),
        Kind::JSDocSatisfiesTag => tag.as_jsdoc_satisfies_tag().comment(),
        Kind::JSDocThrowsTag => tag.as_jsdoc_throws_tag().comment(),
        Kind::JSDocThisTag => tag.as_jsdoc_this_tag().comment(),
        Kind::JSDocImportTag => tag.as_jsdoc_import_tag().comment(),
        Kind::JSDocCallbackTag => tag.as_jsdoc_callback_tag().comment(),
        Kind::JSDocOverloadTag => tag.as_jsdoc_overload_tag().comment(),
        Kind::JSDocTypedefTag => tag.as_jsdoc_typedef_tag().comment(),
        _ => None,
    }
    };

    let mut text = format_jsdoc_comment_list(comment_list)?;

    // Recover stripped `http`/`https` if a tag comment ever starts with `://` (TS #59679).
    if text.starts_with("://")
        && let Some(sf) = sf
        && let (Some(pos), Some(end)) = (tag.pos().source_offset(), tag.end().source_offset())
    {
        let src = sf.text();
        let raw_tag = &src[(pos as usize).min(src.len())..(end as usize).min(src.len())];
        let https_candidate = format!("https{text}");
        let http_candidate = format!("http{text}");
        if raw_tag.contains(&https_candidate) {
            text = https_candidate;
        } else if raw_tag.contains(&http_candidate) {
            text = http_candidate;
        }
    }

    // Normalize `{@link entry ()}` -> `{@link entry()}` (TS #63027).
    if let Some(prefix) = text.strip_suffix(" ()}") {
        text = format!("{prefix}())").trim_end_matches(')').to_owned() + "()}";
    }

    Some(text)
}

fn format_jsdoc_comment_list(comment_list: Option<P<NodeList>>) -> Option<String> {
    let list = comment_list?;
    if list.nodes().is_empty() {
        return None;
    }

    let mut out = String::new();
    for &part in list.nodes() {
        match part.kind() {
            Kind::JSDocText => {
                out.push_str(part.text());
            }
            Kind::JSDocLink => {
                let link = part.as_jsdoc_link();
                out.push_str(&format_jsdoc_link("link", link.name(), part.text()));
            }
            Kind::JSDocLinkCode => {
                let link = part.as_jsdoc_link_code();
                out.push_str(&format_jsdoc_link("linkcode", link.name(), part.text()));
            }
            Kind::JSDocLinkPlain => {
                let link = part.as_jsdoc_link_plain();
                out.push_str(&format_jsdoc_link("linkplain", link.name(), part.text()));
            }
            _ => {}
        }
    }
    Some(out)
}

fn format_jsdoc_link(prefix: &str, name: Option<P<Node>>, link_text: &str) -> String {
    let name_str = name.map_or_else(String::new, entity_name_str);
    match (name_str.is_empty(), link_text.is_empty()) {
        (true, true) => format!("{{@{prefix}}}"),
        (false, true) => format!("{{@{prefix} {name_str}}}"),
        (true, false) => {
            let sep = if link_text.starts_with(' ') { "" } else { " " };
            format!("{{@{prefix}{sep}{link_text}}}")
        }
        (false, false) => {
            let sep = if link_text.starts_with(' ')
                || link_text.starts_with(':')
                || link_text.starts_with('(')
                || link_text.starts_with('|')
            {
                ""
            } else {
                " "
            };
            format!("{{@{prefix} {name_str}{sep}{link_text}}}")
        }
    }
}

fn entity_name_str(node: P<Node>) -> String {
    if is_identifier(node) {
        node.text().to_owned()
    } else if is_qualified_name(node) {
        let qn = node.as_qualified_name();
        format!("{}.{}", entity_name_str(qn.left), entity_name_str(qn.right))
    } else if node.kind() == Kind::JSDocNameReference {
        entity_name_str(node.as_jsdoc_name_reference().name())
    } else {
        node_text(node)
    }
}
