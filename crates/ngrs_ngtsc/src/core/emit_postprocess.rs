//! JavaScript & SourceMap post-processing, ES5 downleveling compatibility, and fast syntactic
//! unused-import elision for [`super::compiler::NgCompiler`].

use rustc_hash::FxHashSet;
use tsrs_ast::SourceFile;
use tsrs_core::P;

pub(super) fn is_synthetic_ivy_def_node(node: P<tsrs_ast::Node>) -> bool {
    use tsrs_ast::Kind;
    match node.kind() {
        Kind::PropertyDeclaration => {
            let name = node.as_property_declaration().name();
            if matches!(name.kind(), Kind::Identifier | Kind::StringLiteral) {
                let text = name.text();
                return text.starts_with('ɵ')
                    || text.starts_with("ngAcceptInputType_")
                    || text == "ngSkipHydration";
            }
            false
        }
        Kind::BinaryExpression => {
            let bin = node.as_binary_expression();
            if bin.operator_token().kind() == Kind::EqualsToken
                && bin.left().kind() == Kind::PropertyAccessExpression
            {
                let prop_name = bin.left().as_property_access_expression().name();
                if prop_name.kind() == Kind::Identifier {
                    let text = prop_name.text();
                    return text.starts_with('ɵ') || text.starts_with("ngAcceptInputType_");
                }
            }
            false
        }
        _ => false,
    }
}

/// Computes a boolean mask indexed by 0-based ECMA line number where `true` means the line
/// contains at least one non-whitespace token outside `//` and `/* ... */` comments.
pub(super) fn compute_ts_code_lines(text: &str, line_count: usize) -> Vec<bool> {
    let mut code_lines = vec![false; line_count.max(1)];
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 0usize;
    let mut in_block_comment = false;

    while i < len {
        let b = bytes[i];
        if in_block_comment {
            if b == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                in_block_comment = false;
                i += 2;
                continue;
            }
            if b == b'\r' {
                line += 1;
                if i + 1 < len && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if b == b'\n' {
                line += 1;
            }
            i += 1;
            continue;
        }

        match b {
            b' ' | b'\t' | b'\x0B' | b'\x0C' => {
                i += 1;
            }
            b'\r' => {
                line += 1;
                if i + 1 < len && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                i += 2;
                while i < len && bytes[i] != b'\r' && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                in_block_comment = true;
                i += 2;
            }
            b'\'' | b'"' | b'`' => {
                let quote = b;
                if line < code_lines.len() {
                    code_lines[line] = true;
                }
                i += 1;
                while i < len {
                    let c = bytes[i];
                    if c == b'\\' {
                        i += 2;
                        continue;
                    }
                    if c == b'\r' {
                        line += 1;
                        if i + 1 < len && bytes[i + 1] == b'\n' {
                            i += 2;
                        } else {
                            i += 1;
                        }
                        if quote == b'`' && line < code_lines.len() {
                            code_lines[line] = true;
                        }
                        continue;
                    }
                    if c == b'\n' {
                        line += 1;
                        i += 1;
                        if quote == b'`' && line < code_lines.len() {
                            code_lines[line] = true;
                        }
                        continue;
                    }
                    i += 1;
                    if c == quote {
                        break;
                    }
                }
            }
            _ => {
                if line < code_lines.len() {
                    code_lines[line] = true;
                }
                i += 1;
            }
        }
    }

    code_lines
}

/// Strips spurious `\u{241F}<legacyId>` suffixes from `$localize` metadata blocks when
/// `enableI18nLegacyMessageIdFormat: false`.
pub(super) fn strip_spurious_legacy_i18n_ids(js: &str) -> String {
    const SEP: char = '\u{241F}';
    let mut out = String::with_capacity(js.len());
    let mut rest = js;
    while let Some(sep_idx) = rest.find(SEP) {
        let before = &rest[..sep_idx];
        let after_sep = &rest[sep_idx + SEP.len_utf8()..];
        if let Some(colon_end_rel) = after_sep.find(':') {
            let legacy_tail = &after_sep[..colon_end_rel];
            let valid_legacy = !legacy_tail.is_empty()
                && legacy_tail
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || c == SEP);
            if valid_legacy {
                if let Some(stripped_before) = before
                    .strip_suffix("$localize `:")
                    .or_else(|| before.strip_suffix("$localize`:"))
                {
                    let prefix_backtick = if before.ends_with("$localize `:") {
                        "$localize `"
                    } else {
                        "$localize`"
                    };
                    out.push_str(stripped_before);
                    out.push_str(prefix_backtick);
                    rest = &after_sep[colon_end_rel + 1..];
                    continue;
                }
                out.push_str(before);
                rest = &after_sep[colon_end_rel..];
                continue;
            }
        }
        out.push_str(before);
        out.push(SEP);
        rest = after_sep;
    }
    out.push_str(rest);
    out
}

/// Escapes `U+FFFD` (`\uFFFD`, used in Angular i18n placeholder values) and supplementary-plane
/// astral characters (`c > U+FFFF`, encoded as UTF-16 surrogate pairs `\uXXXX\uYYYY`) to match
/// TypeScript's JS string literal emitter while keeping BMP identifiers like `ɵ` unescaped.
pub(super) fn escape_replacement_and_astral_chars(js: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(js.len() + 32);
    for ch in js.chars() {
        if ch == '\u{FFFD}' {
            out.push_str("\\uFFFD");
        } else if ch > '\u{FFFF}' {
            let mut buf = [0u16; 2];
            for code_unit in ch.encode_utf16(&mut buf) {
                let _ = write!(out, "\\u{code_unit:04X}");
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// TypeScript 5.x does not substitute synthetic `Identifier`s (`pos < 0`, e.g. `static ɵfac` /
/// `static ɵprov` / `static ɵcmp`) to `<Class>_1` when lowering a legacy-decorated class under
/// `target >= ES2022`, whereas `tsrs` (`TypeScript 7`) aliases lexical self-references to
/// `static { <Class>_1 = this; }`. When `<Class>_1` was introduced solely for synthetic `static ɵ*`
/// fields, restore `<Class>` to match TypeScript 5.x emit 1:1.
pub(super) fn unalias_synthetic_ivy_class_self_refs(mut js: String) -> String {
    if !js.contains("_1 = ") {
        return js;
    }
    const MARKER: &str = "static { ";
    const SUFFIX: &str = "_1 = this; }";
    let mut search_from = 0;
    let mut aliases_to_unwrap = Vec::new();
    while let Some(rel) = js[search_from..].find(MARKER) {
        let start = search_from + rel + MARKER.len();
        if let Some(end_rel) = js[start..].find(SUFFIX) {
            let class_name = &js[start..start + end_rel];
            if !class_name.is_empty()
                && class_name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            {
                let alias = format!("{class_name}_1");
                let assign_decor = format!("{class_name} = {alias} = __decorate(");
                let static_init = format!("static {{ {alias} = this; }}");
                if let Some(decor_pos) = js.find(&assign_decor) {
                    let before_decor = &js[..start.saturating_sub(MARKER.len())];
                    let class_start = before_decor
                        .rfind(&format!("class {class_name} "))
                        .or_else(|| before_decor.rfind(&format!("class {class_name}{{")))
                        .unwrap_or(0);
                    let class_slice = &js[class_start..decor_pos];
                    let before_ivy = class_slice
                        .find("static ɵ")
                        .map_or(class_slice, |idx| &class_slice[..idx]);
                    let used_in_user_members =
                        before_ivy.replace(&static_init, "").contains(&alias);
                    let after_assign = &js[decor_pos + assign_decor.len()..];
                    let decor_call_tail = after_assign
                        .find(");")
                        .map_or(after_assign, |idx| &after_assign[..idx]);
                    let used_in_decorators = decor_call_tail.contains(&alias);
                    if class_slice.contains("static ɵ")
                        && !used_in_user_members
                        && !used_in_decorators
                    {
                        aliases_to_unwrap.push(class_name.to_owned());
                    }
                }
            }
            search_from = start + end_rel + SUFFIX.len();
        } else {
            break;
        }
    }

    for line in js.lines() {
        if let Some(after_let) = line.trim().strip_prefix("let ")
            && let Some((class_name, rest)) = after_let.split_once(" = ")
            && !class_name.is_empty()
            && class_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        {
            let alias = format!("{class_name}_1");
            let expected_rhs = format!("{alias} = class {class_name}");
            let assign_decor = format!("{class_name} = {alias} = __decorate(");
            if rest.starts_with(&expected_rhs)
                && !aliases_to_unwrap.iter().any(|c| c == class_name)
                && let Some(let_pos) = js.find(&format!("let {class_name} = {expected_rhs}"))
                && let Some(decor_pos) = js[let_pos..].find(&assign_decor).map(|p| let_pos + p)
            {
                let class_slice =
                    &js[let_pos + format!("let {class_name} = {expected_rhs}").len()..decor_pos];
                let ivy_marker = format!("{class_name}.ɵ");
                let before_ivy = class_slice
                    .find(&ivy_marker)
                    .map_or(class_slice, |idx| &class_slice[..idx]);
                let used_in_user_members = before_ivy.contains(&alias);
                let after_assign = &js[decor_pos + assign_decor.len()..];
                let decor_call_tail = after_assign
                    .find(");")
                    .map_or(after_assign, |idx| &after_assign[..idx]);
                let used_in_decorators = decor_call_tail.contains(&alias);
                if class_slice.contains(&ivy_marker) && !used_in_user_members && !used_in_decorators
                {
                    aliases_to_unwrap.push(class_name.to_owned());
                }
            }
        }
    }

    if aliases_to_unwrap.is_empty() {
        return js;
    }

    let alias_set: FxHashSet<String> = aliases_to_unwrap
        .iter()
        .map(|c| format!("{c}_1"))
        .collect();

    let mut rewritten_lines = Vec::new();
    for line in js.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some(inner) = trimmed.strip_prefix("var ").and_then(|s| s.strip_suffix(';'))
            && !inner.contains('=')
        {
            let kept: Vec<&str> = inner
                .split(',')
                .map(str::trim)
                .filter(|&d| !alias_set.contains(d))
                .collect();
            if kept.is_empty() {
                continue;
            }
            if kept.len() != inner.split(',').count() {
                rewritten_lines.push(format!("var {};\n", kept.join(", ")));
                continue;
            }
        }
        rewritten_lines.push(line.to_owned());
    }
    js = rewritten_lines.concat();

    for class_name in aliases_to_unwrap {
        let alias = format!("{class_name}_1");
        js = js.replace(&format!("    static {{ {alias} = this; }}\n"), "");
        js = js.replace(
            &format!("let {class_name} = {alias} = class {class_name}"),
            &format!("let {class_name} = class {class_name}"),
        );
        js = js.replace(
            &format!("{class_name} = {alias} = __decorate("),
            &format!("{class_name} = __decorate("),
        );
        js = js.replace(&alias, &class_name);
    }
    js
}

/// Provides ES5 downleveling compatibility (`var` declarations, `(function () { ... })()` IIFEs,
/// and ES5 `/** @class */` IIFE lowering for decorated classes) when `target: ES5` is requested
/// with `ignoreDeprecations: "6.0"` (since `tsrs` / TypeScript 7 removed built-in ES5 lowering).
pub(super) fn downlevel_es5_compat(mut js: String) -> String {
    js = js.replace("(() => {", "(function () {");
    js = js.replace("consts: () => {", "consts: function () {");
    js = js.replace("{ let ", "{ var ");
    js = js.replace("} let ", "} var ");

    let mut template_obj_decls = Vec::new();
    let mut tpl_idx = 0usize;
    while let Some(loc_pos) = js.find("$localize `") {
        let content_start = loc_pos + "$localize `".len();
        if let Some(end_rel) = js[content_start..].find('`') {
            tpl_idx += 1;
            let raw_str = &js[content_start..content_start + end_rel];
            let cooked_str = raw_str.replace("\\:", ":");
            let raw_escaped = raw_str.replace('\\', "\\\\").replace('"', "\\\"");
            let cooked_escaped = cooked_str.replace('\\', "\\\\").replace('"', "\\\"");
            let var_name = format!("templateObject_{tpl_idx}");
            template_obj_decls.push(format!("var {var_name};"));
            let replacement = format!(
                "$localize({var_name} || ({var_name} = __makeTemplateObject([\"{cooked_escaped}\"], [\"{raw_escaped}\"])))"
            );
            js.replace_range(loc_pos..=(content_start + end_rel), &replacement);
        } else {
            break;
        }
    }

    let mut lines: Vec<String> = js.lines().map(str::to_owned).collect();
    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len() + 16);
    if !template_obj_decls.is_empty() {
        out_lines.push(
            "var __makeTemplateObject = (this && this.__makeTemplateObject) || function (cooked, raw) {"
                .to_owned(),
        );
        out_lines.push(
            "    if (Object.defineProperty) { Object.defineProperty(cooked, \"raw\", { value: raw }); } else { cooked.raw = raw; }"
                .to_owned(),
        );
        out_lines.push("    return cooked;".to_owned());
        out_lines.push("};".to_owned());
    }
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        let trimmed_start = line.trim_start();
        let indent_len = line.len() - trimmed_start.len();
        let indent = &line[..indent_len];
        if let Some(rest) = trimmed_start.strip_prefix("const ") {
            out_lines.push(format!("{indent}var {rest}"));
            i += 1;
            continue;
        }
        if indent_len > 0
            && let Some(rest) = trimmed_start.strip_prefix("let ")
        {
            out_lines.push(format!("{indent}var {rest}"));
            i += 1;
            continue;
        }
        if let Some(after_exp) = line.strip_prefix("export class ")
            && let Some(cls_name) = after_exp.trim().strip_suffix('{').map(str::trim)
            && !cls_name.contains(' ')
        {
            let mut body_lines = Vec::new();
            let mut j = i + 1;
            let mut depth = 1usize;
            let mut has_ctor = false;
            while j < lines.len() {
                let bl = &lines[j];
                for ch in bl.chars() {
                    if ch == '{' {
                        depth += 1;
                    } else if ch == '}' {
                        depth = depth.saturating_sub(1);
                    }
                }
                if depth == 0 && bl.trim() == "}" {
                    break;
                }
                let bt = bl.trim();
                if let Some(stat_rest) = bt.strip_prefix("static ") {
                    body_lines.push(format!("    {cls_name}.{stat_rest}"));
                } else if let Some(ctor_rest) = bt.strip_prefix("constructor(") {
                    has_ctor = true;
                    body_lines.push(format!("    function {cls_name}({ctor_rest}"));
                } else {
                    body_lines.push(bl.clone());
                }
                j += 1;
            }
            if j < lines.len() {
                let mut k = j + 1;
                let ivy_prop_prefix = format!("{cls_name}.ɵ");
                while k < lines.len() && lines[k].trim().starts_with(&ivy_prop_prefix) {
                    let mut prop_depth = 0isize;
                    while k < lines.len() {
                        let pl = &lines[k];
                        for ch in pl.chars() {
                            if ch == '{' || ch == '(' || ch == '[' {
                                prop_depth += 1;
                            } else if ch == '}' || ch == ')' || ch == ']' {
                                prop_depth -= 1;
                            }
                        }
                        let rewritten_pl =
                            if let Some(rest) = pl.trim_start().strip_prefix("const ") {
                                let pl_indent = &pl[..pl.len() - pl.trim_start().len()];
                                format!("{pl_indent}var {rest}")
                            } else if pl.len() > pl.trim_start().len()
                                && let Some(rest) = pl.trim_start().strip_prefix("let ")
                            {
                                let pl_indent = &pl[..pl.len() - pl.trim_start().len()];
                                format!("{pl_indent}var {rest}")
                            } else {
                                pl.clone()
                            };
                        body_lines.push(format!("    {}", rewritten_pl.trim_end()));
                        k += 1;
                        if prop_depth <= 0 && pl.trim_end().ends_with(';') {
                            break;
                        }
                    }
                }
                out_lines.push(format!("var {cls_name} = /** @class */ (function () {{"));
                if !has_ctor {
                    out_lines.push(format!("    function {cls_name}() {{}}"));
                }
                out_lines.extend(body_lines);
                out_lines.push(format!("    return {cls_name};"));
                out_lines.push("})();".to_owned());
                out_lines.push(format!("export {{ {cls_name} }};"));
                i = k;
                continue;
            }
        }
        if let Some(after_let) = line.strip_prefix("let ")
            && let Some((cls_name, after_eq)) = after_let.split_once(" = class ")
            && after_eq.trim() == format!("{cls_name} {{")
        {
            let mut body_lines = Vec::new();
            let mut j = i + 1;
            let mut has_ctor = false;
            while j < lines.len() && lines[j].trim() != "};" {
                let bl = lines[j].trim();
                if let Some(stat_rest) = bl.strip_prefix("static ") {
                    body_lines.push(format!("    {cls_name}.{stat_rest}"));
                } else if let Some(ctor_rest) = bl.strip_prefix("constructor(") {
                    has_ctor = true;
                    body_lines.push(format!("    function {cls_name}({ctor_rest}"));
                } else {
                    body_lines.push(lines[j].clone());
                }
                j += 1;
            }
            if j + 1 < lines.len() {
                let mut k = j + 1;
                let ivy_prop_prefix = format!("{cls_name}.ɵ");
                while k < lines.len() && lines[k].trim().starts_with(&ivy_prop_prefix) {
                    body_lines.push(format!("    {}", lines[k].trim()));
                    k += 1;
                }
                let decor_prefix = format!("{cls_name} = __decorate([");
                if k < lines.len() && lines[k].trim().starts_with(&decor_prefix) {
                    let mut decor_lines = Vec::new();
                    while k < lines.len() {
                        decor_lines.push(format!("    {}", lines[k].trim()));
                        if lines[k].trim().ends_with(");") {
                            break;
                        }
                        k += 1;
                    }
                    out_lines.push(format!("var {cls_name} = /** @class */ (function () {{"));
                    if !has_ctor {
                        out_lines.push(format!("    function {cls_name}() {{}}"));
                    }
                    out_lines.extend(body_lines);
                    out_lines.extend(decor_lines);
                    out_lines.push(format!("    return {cls_name};"));
                    out_lines.push("})();".to_owned());
                    i = k + 1;
                    continue;
                }
            }
        }
        out_lines.push(std::mem::take(&mut lines[i]));
        i += 1;
    }
    out_lines.extend(template_obj_decls);
    let mut res = out_lines.join("\n");
    res.push('\n');
    res
}

pub(super) fn elide_unused_imports_syntactic(
    sf: P<SourceFile>,
    ctx: P<tsrs_printer::EmitContext>,
) -> P<SourceFile> {
    elide_unused_imports_syntactic_with_known_ivy_idents(sf, ctx, None)
}

pub(super) fn elide_unused_imports_syntactic_with_known_ivy_idents(
    sf: P<SourceFile>,
    ctx: P<tsrs_printer::EmitContext>,
    known_ivy_wrapped_idents: Option<&FxHashSet<String>>,
) -> P<SourceFile> {
    use tsrs_ast::{Kind, Node, is_import_declaration};

    let mut candidate_names: FxHashSet<&str> = FxHashSet::default();
    let mut has_type_only_imports = false;

    for &stmt in sf.statements().nodes() {
        if !is_import_declaration(stmt) || stmt.pos() < 0.into() {
            continue;
        }
        let Some(clause) = stmt.as_import_declaration().import_clause() else {
            continue;
        };
        let ic = clause.as_import_clause();
        if ic.phase_modifier() == Kind::TypeKeyword {
            has_type_only_imports = true;
            continue;
        }
        if let Some(def) = ic.name() {
            candidate_names.insert(def.text());
        }
        if let Some(bindings) = ic.named_bindings() {
            if tsrs_ast::is_named_imports(bindings) {
                for &spec in bindings.as_named_imports().elements().nodes() {
                    let es = spec.as_import_specifier();
                    if es.is_type_only() {
                        has_type_only_imports = true;
                    } else {
                        candidate_names.insert(es.name().text());
                    }
                }
            } else if tsrs_ast::is_namespace_import(bindings) {
                candidate_names.insert(bindings.as_namespace_import().name().text());
            }
        }
    }

    if candidate_names.is_empty() && !has_type_only_imports {
        return sf;
    }

    fn collect_candidate_idents<'a>(
        node: P<Node>,
        parent: Option<P<Node>>,
        candidates: &FxHashSet<&'a str>,
        out: &mut FxHashSet<&'a str>,
    ) -> bool {
        if tsrs_ast::is_not_emitted_statement(node) {
            return false;
        }
        if tsrs_ast::is_identifier(node) {
            let text: &'a str = unsafe { std::mem::transmute::<&str, &'a str>(node.text()) };
            if candidates.contains(text) && !out.contains(text) {
                let is_non_lexical_name = parent.is_some_and(|p| {
                    (p.kind() == Kind::PropertyAccessExpression
                        && p.as_property_access_expression().name() == node)
                        || (p.kind() == Kind::PropertyAssignment
                            && p.as_property_assignment().name() == node)
                        || (matches!(
                            p.kind(),
                            Kind::PropertyDeclaration
                                | Kind::MethodDeclaration
                                | Kind::GetAccessor
                                | Kind::SetAccessor
                                | Kind::ClassDeclaration
                                | Kind::ClassExpression
                                | Kind::FunctionDeclaration
                                | Kind::FunctionExpression
                        ) && p.name() == Some(node))
                });
                if !is_non_lexical_name {
                    out.insert(text);
                    if out.len() == candidates.len() {
                        return true;
                    }
                }
            }
        }
        let mut done = false;
        node.for_each_child(&mut |child| {
            if collect_candidate_idents(child, Some(node), candidates, out) {
                done = true;
                return true;
            }
            false
        });
        done
    }

    let mut used_identifiers: FxHashSet<&str> =
        FxHashSet::with_capacity_and_hasher(candidate_names.len(), rustc_hash::FxBuildHasher);

    if !candidate_names.is_empty() {
        if let Some(known_ivy) = known_ivy_wrapped_idents {
            for &cand in &candidate_names {
                if known_ivy.contains(cand) {
                    used_identifiers.insert(cand);
                }
            }
        }
        let mut all_found = used_identifiers.len() == candidate_names.len();
        if !all_found {
            for &stmt in sf.statements().nodes() {
                if is_import_declaration(stmt) || tsrs_ast::is_not_emitted_statement(stmt) {
                    continue;
                }
                if stmt.pos() < 0.into()
                    && (stmt.kind() == Kind::VariableStatement || known_ivy_wrapped_idents.is_some())
                {
                    continue;
                }
                if tsrs_ast::is_class_declaration(stmt) {
                    let cd = stmt.as_class_declaration();
                    if let Some(mods) = stmt.modifiers() {
                        for &m in mods.nodes() {
                            if collect_candidate_idents(
                                m,
                                Some(stmt),
                                &candidate_names,
                                &mut used_identifiers,
                            ) {
                                all_found = true;
                                break;
                            }
                        }
                    }
                    if !all_found && let Some(hc_list) = cd.heritage_clauses() {
                        for &hc in hc_list.nodes() {
                            if collect_candidate_idents(
                                hc,
                                Some(stmt),
                                &candidate_names,
                                &mut used_identifiers,
                            ) {
                                all_found = true;
                                break;
                            }
                        }
                    }
                    if !all_found {
                        for &member in stmt.members() {
                            if member.pos() < 0.into() {
                                continue;
                            }
                            if collect_candidate_idents(
                                member,
                                Some(stmt),
                                &candidate_names,
                                &mut used_identifiers,
                            ) {
                                all_found = true;
                                break;
                            }
                        }
                    }
                    if all_found {
                        break;
                    }
                    continue;
                }
                if collect_candidate_idents(stmt, None, &candidate_names, &mut used_identifiers) {
                    all_found = true;
                    break;
                }
            }
        }

        if !all_found && known_ivy_wrapped_idents.is_none() {
            'outer: for &stmt in sf.statements().nodes() {
                if stmt.pos() < 0.into() && stmt.kind() == Kind::VariableStatement {
                    if collect_candidate_idents(
                        stmt,
                        None,
                        &candidate_names,
                        &mut used_identifiers,
                    ) {
                        break;
                    }
                } else if tsrs_ast::is_class_declaration(stmt) {
                    for &member in stmt.members() {
                        if member.pos() < 0.into()
                            && collect_candidate_idents(
                                member,
                                Some(stmt),
                                &candidate_names,
                                &mut used_identifiers,
                            )
                        {
                            break 'outer;
                        }
                    }
                }
            }
        }
    }

    if used_identifiers.len() == candidate_names.len() && !has_type_only_imports {
        return sf;
    }

    let factory = ctx.factory.as_node_factory();
    let mut changed = false;
    let mut new_stmts = Vec::with_capacity(sf.statements().nodes().len());

    for &stmt in sf.statements().nodes() {
        if !is_import_declaration(stmt) || stmt.pos() < 0.into() {
            new_stmts.push(stmt);
            continue;
        }
        let id = stmt.as_import_declaration();
        let Some(clause) = id.import_clause() else {
            new_stmts.push(stmt);
            continue;
        };
        let ic = clause.as_import_clause();
        if ic.phase_modifier() == Kind::TypeKeyword {
            changed = true;
            continue;
        }
        let default_name = ic.name().filter(|&n| used_identifiers.contains(n.text()));
        if ic.name().is_some() && default_name.is_none() {
            changed = true;
        }

        let mut new_named_bindings = ic.named_bindings();
        if let Some(bindings) = ic.named_bindings() {
            if tsrs_ast::is_named_imports(bindings) {
                let elems = bindings.as_named_imports().elements().nodes();
                let kept: Vec<P<Node>> = elems
                    .iter()
                    .copied()
                    .filter(|&spec| {
                        let es = spec.as_import_specifier();
                        !es.is_type_only() && used_identifiers.contains(es.name().text())
                    })
                    .collect();
                if kept.len() != elems.len() {
                    changed = true;
                    new_named_bindings = (!kept.is_empty())
                        .then(|| factory.new_named_imports(factory.new_node_list(kept)));
                }
            } else if tsrs_ast::is_namespace_import(bindings) {
                let ns_name = bindings.as_namespace_import().name().text();
                if !used_identifiers.contains(ns_name) {
                    changed = true;
                    new_named_bindings = None;
                }
            }
        }

        if default_name.is_none() && new_named_bindings.is_none() {
            changed = true;
            continue;
        }

        if default_name != ic.name() || new_named_bindings != ic.named_bindings() {
            let updated_clause = factory.update_import_clause(
                clause,
                Kind::Unknown,
                default_name,
                new_named_bindings,
            );
            new_stmts.push(factory.update_import_declaration(
                stmt,
                id.modifiers(),
                Some(updated_clause),
                id.module_specifier(),
                id.attributes(),
            ));
        } else {
            new_stmts.push(stmt);
        }
    }

    if !changed {
        return sf;
    }

    factory
        .update_source_file(
            sf.as_node(),
            factory.new_node_list(new_stmts),
            sf.end_of_file_token,
        )
        .as_source_file_p()
}
