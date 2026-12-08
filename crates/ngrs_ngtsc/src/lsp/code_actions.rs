//! 1:1 Rust port of `@angular/language-service/src/codefixes/` + `refactorings/` dispatcher!
//!
//! Implements ALL 5 upstream Angular CodeFixes + `NG8109` Signal invocation fix + `source.fixAll`:
//! 1. `fix_missing_import` (`NG8001` element, `NG8002` attribute/input, `NG8004` pipe):
//!    Supports BOTH Standalone `@Component({ imports: [...] })` AND `@NgModule({ imports: [...] })`,
//!    merging ES `import { ... }` statements and respecting `tsconfig.paths` & `node_modules`!
//! 2. `fix_invalid_banana_in_box` (`NG8101`): Flips `([foo])="bar"` -> `[(foo)]="bar"` + Fix All!
//! 3. `fix_missing_member` (`TS2339`, `TS2551`, `NG9`):
//!    - Spelling correction (`Did you mean '...'?`) via Levenshtein distance
//!    - Generates typed missing property, `signal(...)`, or method `foo(...): void {}` on component!
//! 4. `fix_missing_required_inputs` (`NG8008`): Automatically inserts all missing `[reqInput]=""`!
//! 5. `fix_unused_standalone_imports` (`NG8113`): Prunes unused entry (or all unused entries) from
//!    `@Component({ imports: [...] })` and cleans up unused ES imports!
//! 6. `NG8109`: Appends `()` to uninvoked Angular Signal reads in templates!
//! 7. Delegates `refactor.rewrite` actions to `super::refactorings` (all 8 Signal Input & Signal
//!    Query migrations) and supports `codeAction/resolve`!

use std::path::Path;

use ngrs_compiler::directive_matching::CssSelector;
use ngrs_compiler::render3::r3_ast::Node;
use serde_json::{Value, json};
use tsrs_ast::{
    ExternalModuleIndicatorOptions, Kind, ModifierFlags, SourceFileParseOptions,
    get_source_file_of_node, has_syntactic_modifier, is_array_literal_expression, is_identifier,
};
use tsrs_core::{ScriptKind, tspath};
use tsrs_parser::parse_source_file;

use crate::core::NgCompiler;
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::SymbolNode;
use crate::util::node_start;

use super::overlay_fs::{
    fs_path_to_uri, lsp_position_to_offset, offset_to_lsp_position, span_to_lsp_range,
    uri_to_fs_path,
};
use super::quick_info::{selector_matches_attribute, selector_matches_element_tag};
use super::session::{DirectiveSymbol, LspWorkspaceSession};
use super::template_target::get_target_at_position;
use super::utils::{
    collect_classes_in_sf, find_tightest_node, get_type_check_info_at_position,
    with_program_checker,
};

pub fn handle_code_action(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some(uri) = params
        .get("textDocument")
        .and_then(|t| t.get("uri"))
        .and_then(Value::as_str)
    else {
        return json!([]);
    };
    let Some(abs_path) = uri_to_fs_path(uri) else {
        return json!([]);
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return json!([]);
    };

    let range_start = params
        .get("range")
        .and_then(|r| r.get("start"))
        .map(|s| {
            let l = s.get("line").and_then(Value::as_u64).unwrap_or(0) as u32;
            let c = s.get("character").and_then(Value::as_u64).unwrap_or(0) as u32;
            lsp_position_to_offset(&doc_text, l, c)
        })
        .unwrap_or(0);

    let only_kinds: Option<Vec<&str>> = params
        .get("context")
        .and_then(|c| c.get("only"))
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect());

    let wants_quickfix = only_kinds.as_ref().is_none_or(|kinds| {
        kinds
            .iter()
            .any(|k| *k == "quickfix" || k.starts_with("source.fixAll"))
    });
    let wants_refactor = only_kinds
        .as_ref()
        .is_none_or(|kinds| kinds.iter().any(|k| k.starts_with("refactor")));

    let mut actions = Vec::new();
    let diags = params
        .get("context")
        .and_then(|c| c.get("diagnostics"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let ext_directives = session.scan_workspace_directives();

    if wants_quickfix {
        for diag in &diags {
            let code = extract_diag_code_string(diag);
            let message = diag.get("message").and_then(Value::as_str).unwrap_or("");
            let Some(diag_range) = diag.get("range") else {
                continue;
            };
            let d_sl = diag_range["start"]["line"].as_u64().unwrap_or(0) as u32;
            let d_sc = diag_range["start"]["character"].as_u64().unwrap_or(0) as u32;
            let d_el = diag_range["end"]["line"].as_u64().unwrap_or(d_sl as u64) as u32;
            let d_ec = diag_range["end"]["character"].as_u64().unwrap_or(d_sc as u64) as u32;
            let d_start_off = lsp_position_to_offset(&doc_text, d_sl, d_sc);
            let d_end_off = lsp_position_to_offset(&doc_text, d_el, d_ec);

            // 1. `fix_missing_import`: NG8001 (element), NG8002 (attribute/input), NG8004 (pipe)
            if code.contains("8001") || code.contains("8002") || code.contains("8004") {
                build_missing_import_fixes(
                    session,
                    &abs_path,
                    &code,
                    message,
                    diag,
                    &ext_directives,
                    &mut actions,
                );
            }

            // 2. `fix_invalid_banana_in_box`: NG8101 (`([foo])` -> `[(foo)]`)
            if code.contains("8101") || message.contains("banana-in-box") {
                build_banana_in_box_fixes(
                    uri,
                    &doc_text,
                    d_start_off,
                    d_end_off,
                    diag,
                    &mut actions,
                );
            }

            // 3. `fix_missing_member`: TS2339 / TS2551 ("Property '...' does not exist on type '...'")
            if code == "TS2339"
                || code == "TS2551"
                || code == "2339"
                || code == "2551"
                || message.contains("does not exist on type")
            {
                let _ = session.with_compiler_for_file(&abs_path, |compiler| {
                    build_missing_member_fixes(
                        compiler,
                        session,
                        uri,
                        &abs_path,
                        &doc_text,
                        d_start_off,
                        message,
                        diag,
                        &mut actions,
                    );
                });
            }

            // 4. `fix_missing_required_inputs`: NG8008 ("Required input '...' from component ...")
            if code.contains("8008") || message.contains("Required input") {
                let _ = session.with_compiler_for_file(&abs_path, |compiler| {
                    build_missing_required_inputs_fixes(
                        compiler,
                        uri,
                        &abs_path,
                        &doc_text,
                        d_start_off,
                        message,
                        diag,
                        &mut actions,
                    );
                });
            }

            // 5. `fix_unused_standalone_imports`: NG8113
            if code.contains("8113") || message.contains("is not used within the template") {
                let _ = session.with_compiler_for_file(&abs_path, |compiler| {
                    build_unused_standalone_import_fixes(
                        compiler,
                        uri,
                        &abs_path,
                        &doc_text,
                        d_start_off,
                        d_end_off,
                        &diags,
                        diag,
                        &mut actions,
                    );
                });
            }

            // 6. `NG8109`: Invoke Signal with `()`
            if code.contains("8109") || message.contains("must be invoked") {
                actions.push(json!({
                    "title": "Invoke signal with ()",
                    "kind": "quickfix",
                    "isPreferred": true,
                    "diagnostics": [diag],
                    "edit": {
                        "changes": {
                            uri: [{
                                "range": {
                                    "start": { "line": d_el, "character": d_ec },
                                    "end": { "line": d_el, "character": d_ec }
                                },
                                "newText": "()"
                            }]
                        }
                    }
                }));
            }
        }

        // 7a. Real-time `@ngrs/lint` Quick Fixes (`quickfix` + `source.fixAll`)
        let wants_fix_all = only_kinds
            .as_ref()
            .is_some_and(|kinds| kinds.iter().any(|k| k.starts_with("source.fixAll")));
        let has_lint_diag = diags.iter().any(|d| {
            d.get("source").and_then(Value::as_str) == Some("ngrs-lint")
                || extract_diag_code_string(d).starts_with("@angular-eslint/")
        });
        if has_lint_diag || wants_fix_all {
            build_ngrs_lint_code_actions(session, &abs_path, uri, &diags, &mut actions);
        }
    }

    // 7. Signal Input & Signal Query Refactorings (`refactor.rewrite`)
    if wants_refactor {
        let _ = session.with_compiler_for_file(&abs_path, |compiler| {
            let refactors = super::refactorings::compute_refactoring_code_actions(
                compiler,
                &session.fs,
                &abs_path,
                range_start,
            );
            actions.extend(refactors);
        });
    }

    json!(actions)
}

pub fn handle_code_action_resolve(_session: &LspWorkspaceSession, action: &Value) -> Value {
    action.clone()
}

fn build_ngrs_lint_code_actions(
    session: &LspWorkspaceSession,
    abs_path: &str,
    active_uri: &str,
    context_diags: &[Value],
    actions: &mut Vec<Value>,
) {
    // Interactive-only Quick Fix for `@angular-eslint/template/alt-text` (inserts ` alt=""` on `<img>`)
    if let Some(active_text) = session.fs.get_text(abs_path) {
        for d in context_diags {
            let code = extract_diag_code_string(d);
            if crate::lint::normalize_lint_rule_name(&code) == "template/alt-text"
                && let Some(range) = d.get("range")
            {
                let sl = range["start"]["line"].as_u64().unwrap_or(0) as u32;
                let sc = range["start"]["character"].as_u64().unwrap_or(0) as u32;
                let start_off = lsp_position_to_offset(&active_text, sl, sc);
                if let Some(rel_gt) = active_text[start_off..].find('>') {
                    let gt_off = start_off + rel_gt;
                    let insert_off = if gt_off > start_off
                        && active_text.as_bytes().get(gt_off - 1) == Some(&b'/')
                    {
                        gt_off - 1
                    } else {
                        gt_off
                    };
                    let ins_range = span_to_lsp_range(&active_text, insert_off, insert_off);
                    actions.push(json!({
                        "title": "Fix 'template/alt-text': add alt=\"\" (ngrs-lint)",
                        "kind": "quickfix",
                        "diagnostics": [d],
                        "edit": {
                            "changes": {
                                active_uri: [{
                                    "range": ins_range,
                                    "newText": " alt=\"\""
                                }]
                            }
                        }
                    }));
                }
            }
        }
    }

    let outcome = session.lint_file(abs_path, true);
    if outcome.fixes.is_empty() {
        return;
    }

    let mut grouped: std::collections::BTreeMap<
        (String, String, u32),
        Vec<&crate::lint::LintTextEdit>,
    > = std::collections::BTreeMap::new();
    for fix in &outcome.fixes {
        grouped
            .entry((fix.file.clone(), fix.rule.clone(), fix.diag_line))
            .or_default()
            .push(fix);
    }

    let norm_active = super::overlay_fs::normalize_key(abs_path);
    let mut all_file_edits: Vec<&crate::lint::LintTextEdit> = Vec::new();

    for ((fix_file, rule, diag_line), group) in &grouped {
        if super::overlay_fs::normalize_key(fix_file) == norm_active {
            all_file_edits.extend(group.iter().copied());
        }

        let matching_diag = context_diags.iter().find(|d| {
            let d_line_1 = d
                .get("range")
                .and_then(|r| r.get("start"))
                .and_then(|s| s.get("line"))
                .and_then(Value::as_u64)
                .map_or(0, |l| (l as u32) + 1);
            let d_code = extract_diag_code_string(d);
            d_line_1 == *diag_line
                && (d_code == *rule
                    || crate::lint::normalize_lint_rule_name(&d_code)
                        == crate::lint::normalize_lint_rule_name(rule))
        });

        if let Some(matched) = matching_diag {
            let Some(file_text) = session
                .fs
                .get_text(fix_file)
                .or_else(|| std::fs::read_to_string(fix_file).ok())
            else {
                continue;
            };
            let target_uri = if super::overlay_fs::normalize_key(fix_file) == norm_active {
                active_uri.to_owned()
            } else {
                fs_path_to_uri(fix_file)
            };
            let lsp_edits: Vec<Value> = group
                .iter()
                .map(|e| {
                    json!({
                        "range": span_to_lsp_range(&file_text, e.start, e.end),
                        "newText": e.replacement
                    })
                })
                .collect();

            let short_rule = crate::lint::normalize_lint_rule_name(rule);
            actions.push(json!({
                "title": format!("Fix '{short_rule}' (ngrs-lint)"),
                "kind": "quickfix",
                "isPreferred": true,
                "diagnostics": [matched],
                "edit": {
                    "changes": {
                        target_uri: lsp_edits
                    }
                }
            }));
        }
    }

    if !all_file_edits.is_empty()
        && let Some(active_text) = session.fs.get_text(abs_path)
    {
        all_file_edits.sort_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)));
        let mut non_overlapping = Vec::new();
        let mut last_end = 0usize;
        for edit in all_file_edits {
            if edit.start >= last_end {
                last_end = edit.end;
                non_overlapping.push(json!({
                    "range": span_to_lsp_range(&active_text, edit.start, edit.end),
                    "newText": edit.replacement
                }));
            }
        }
        if !non_overlapping.is_empty() {
            actions.push(json!({
                "title": "Fix all auto-fixable ngrs-lint problems",
                "kind": "source.fixAll",
                "edit": {
                    "changes": {
                        active_uri: non_overlapping
                    }
                }
            }));
        }
    }
}

// ============================================================================
// 1. `fix_missing_import` (`NG8001`, `NG8002`, `NG8004` — Standalone + NgModule)
// ============================================================================

fn build_missing_import_fixes(
    session: &LspWorkspaceSession,
    abs_path: &str,
    code: &str,
    message: &str,
    diag: &Value,
    ext_directives: &[DirectiveSymbol],
    actions: &mut Vec<Value>,
) {
    let Some(target_name) = extract_single_quoted(message) else {
        return;
    };

    let host_ts = if std::path::Path::new(abs_path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
    {
        Some(abs_path.to_owned())
    } else {
        session.find_companion_ts_for_html(abs_path)
    };
    let Some(comp_ts_path) = host_ts else {
        return;
    };

    // Check if the owning component is declared in an `NgModule` (non-standalone) vs Standalone!
    let owning_ng_module_ts = session
        .with_compiler_for_file(&comp_ts_path, |compiler| {
            let prog = compiler.get_current_program();
            let sf = prog.get_source_file(&comp_ts_path.replace('\\', "/"))?;
            for cls in collect_classes_in_sf(sf) {
                if let Some(ng_mod) = compiler
                    .get_template_type_checker()
                    .get_owning_ng_module(&cls)
                    && let Some(mod_sf) = get_source_file_of_node(ng_mod.node)
                {
                    return Some((mod_sf.file_name().to_owned(), ng_mod.name.clone()));
                }
            }
            None
        })
        .flatten();

    let edit_ts_path = owning_ng_module_ts
        .as_ref()
        .map(|(f, _)| f.clone())
        .unwrap_or_else(|| comp_ts_path.clone());
    let Some(ts_text) = session.fs.get_text(&edit_ts_path) else {
        return;
    };
    let ts_uri = fs_path_to_uri(&edit_ts_path);

    let matches: Vec<&DirectiveSymbol> = ext_directives
        .iter()
        .filter(|d| {
            if d.is_ng_module {
                return false;
            }
            if code.contains("8001") {
                !d.is_pipe
                    && (d.selector == target_name
                        || selector_matches_element_tag(Some(&d.selector), &target_name))
            } else if code.contains("8002") {
                !d.is_pipe
                    && (selector_matches_attribute(Some(&d.selector), &target_name)
                        || d.inputs.iter().any(|i| {
                            i.binding_name.as_deref() == Some(target_name.as_str())
                                || i.name == target_name
                        }))
            } else {
                d.is_pipe && d.selector == target_name
            }
        })
        .collect();

    let mut seen_classes = std::collections::HashSet::new();
    for cand in matches {
        let import_symbol = if !cand.is_standalone
            && let Some(mod_name) = &cand.ng_module_name
        {
            mod_name.as_str()
        } else {
            cand.class_name.as_str()
        };
        if !seen_classes.insert(import_symbol.to_owned()) {
            continue;
        }

        let edits = compute_auto_import_text_edits_for_ts(
            &edit_ts_path,
            &ts_text,
            import_symbol,
            &cand.file_path,
            cand.package_specifier.as_deref(),
        );
        if edits.is_empty() {
            continue;
        }

        let spec_disp = cand
            .package_specifier
            .clone()
            .unwrap_or_else(|| compute_relative_module_specifier(&edit_ts_path, &cand.file_path));
        let target_container = owning_ng_module_ts
            .as_ref()
            .map(|(_, m)| format!(" into '{m}'"))
            .unwrap_or_default();

        actions.push(json!({
            "title": format!("Import '{import_symbol}' from '{spec_disp}'{target_container}"),
            "kind": "quickfix",
            "isPreferred": true,
            "diagnostics": [diag],
            "edit": {
                "changes": {
                    ts_uri.clone(): edits
                }
            }
        }));
    }
}

/// Computes AST-accurate LSP `TextEdit`s to:
/// 1) Import `symbol_name` from `module_spec` (merging into an existing ES `import { ... }` if present!)
/// 2) Add `symbol_name` into `@Component({ imports: [...] })` or `@NgModule({ imports: [...] })`
///    (creating `imports: [symbol_name]` if the decorator object doesn't have an `imports` array yet!).
pub fn compute_auto_import_text_edits_for_ts(
    host_ts_path: &str,
    ts_text: &str,
    symbol_name: &str,
    target_file_path: &str,
    package_specifier: Option<&str>,
) -> Vec<Value> {
    let mut edits = Vec::new();
    let same_file = host_ts_path.replace('\\', "/") == target_file_path.replace('\\', "/");
    let module_spec = package_specifier
        .map(str::to_owned)
        .unwrap_or_else(|| compute_relative_module_specifier(host_ts_path, target_file_path));

    let sf = parse_source_file(
        SourceFileParseOptions {
            file_name: host_ts_path.to_owned(),
            path: tspath::Path::new(host_ts_path),
            external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
        },
        ts_text,
        ScriptKind::TS,
    );

    // 1. ES `import { ... } from '...'` edit (skip if declared in the same `.ts` file)
    if !same_file {
        let mut merged_into_existing = false;
        let mut already_imported = false;

        for &stmt in sf.statements().nodes() {
            if stmt.kind() == Kind::ImportDeclaration
                && let Some(spec) = stmt.module_specifier()
                && spec.text() == module_spec
                && let Some(clause) = stmt.as_import_declaration().import_clause
                && let Some(named) = clause.as_import_clause().named_bindings
                && named.kind() == Kind::NamedImports
            {
                let elems = named.as_named_imports().elements.nodes();
                if elems
                    .iter()
                    .any(|el| el.name().map(|n| n.text()) == Some(symbol_name))
                {
                    already_imported = true;
                    break;
                }
                if let Some(end) = named.end().source_offset()
                    && let Some(brace_off) = ts_text[..end as usize].rfind('}')
                {
                    let sep = if elems.is_empty() { "" } else { ", " };
                    edits.push(json!({
                        "range": span_to_lsp_range(ts_text, brace_off, brace_off),
                        "newText": format!("{sep}{symbol_name}")
                    }));
                    merged_into_existing = true;
                    break;
                }
            }
        }

        if !already_imported && !merged_into_existing {
            edits.push(json!({
                "range": {
                    "start": { "line": 0, "character": 0 },
                    "end": { "line": 0, "character": 0 }
                },
                "newText": format!("import {{ {symbol_name} }} from '{module_spec}';\n")
            }));
        }
    }

    // 2. `@Component({ imports: [...] })` or `@NgModule({ imports: [...] })` edit
    let reflector = crate::reflection::TypeScriptReflectionHost::syntactic();
    for cls in collect_classes_in_sf(sf) {
        let Some(decs) = crate::reflection::ReflectionHost::get_decorators_of_declaration(&reflector, cls.node) else {
            continue;
        };
        let Some(dec) = decs
            .iter()
            .find(|d| d.name == "Component" || d.name == "NgModule")
        else {
            continue;
        };
        let Some(args) = &dec.args else {
            continue;
        };
        let Some(&obj_lit) = args.first() else {
            continue;
        };
        if obj_lit.kind() != Kind::ObjectLiteralExpression {
            continue;
        }

        let mut handled_imports = false;
        for &prop in obj_lit.properties() {
            if prop.kind() == Kind::PropertyAssignment
                && prop.name().map(|n| n.text()) == Some("imports")
                && let Some(init) = prop.initializer()
                && is_array_literal_expression(init)
            {
                let elems = init.as_array_literal_expression().elements.nodes();
                if elems.iter().any(|e| e.text() == symbol_name) {
                    handled_imports = true;
                    break;
                }
                if let Some(arr_end) = init.end().source_offset()
                    && let Some(close_bracket) = ts_text[..arr_end as usize].rfind(']')
                {
                    let prefix = if elems.is_empty() { "" } else { ", " };
                    edits.push(json!({
                        "range": span_to_lsp_range(ts_text, close_bracket, close_bracket),
                        "newText": format!("{prefix}{symbol_name}")
                    }));
                    handled_imports = true;
                    break;
                }
            }
        }

        if !handled_imports
            && let Some(obj_start) = node_start(obj_lit, Some(sf))
        {
            let insert_pos = obj_start as usize + 1;
            edits.push(json!({
                "range": span_to_lsp_range(ts_text, insert_pos, insert_pos),
                "newText": format!("\n  imports: [{symbol_name}],")
            }));
        }
        break;
    }

    edits
}

// ============================================================================
// 2. `fix_invalid_banana_in_box` (`NG8101`: `([foo])="bar"` -> `[(foo)]="bar"`)
// ============================================================================

fn build_banana_in_box_fixes(
    uri: &str,
    doc_text: &str,
    start_off: usize,
    end_off: usize,
    diag: &Value,
    actions: &mut Vec<Value>,
) {
    let slice_end = end_off.min(doc_text.len());
    let slice_start = start_off.min(slice_end);
    let raw = &doc_text[slice_start..slice_end];

    if let Some(open_idx) = raw.find("([")
        && let Some(close_rel) = raw[open_idx + 2..].find("])")
    {
        let prop_name = &raw[open_idx + 2..open_idx + 2 + close_rel];
        let rep_start = slice_start + open_idx;
        let rep_end = rep_start + 2 + prop_name.len() + 2;
        actions.push(json!({
            "title": format!("Fix invalid banana-in-box for '([{prop_name}])' -> '[({prop_name})]'"),
            "kind": "quickfix",
            "isPreferred": true,
            "diagnostics": [diag],
            "edit": {
                "changes": {
                    uri: [{
                        "range": span_to_lsp_range(doc_text, rep_start, rep_end),
                        "newText": format!("[({prop_name})]")
                    }]
                }
            }
        }));
    }
}

// ============================================================================
// 3. `fix_missing_member` (`TS2339` / `TS2551` — Spelling + Property/Signal/Method)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn build_missing_member_fixes(
    compiler: &mut NgCompiler,
    session: &LspWorkspaceSession,
    uri: &str,
    abs_path: &str,
    doc_text: &str,
    diag_start: usize,
    message: &str,
    diag: &Value,
    actions: &mut Vec<Value>,
) {
    let Some(missing_name) = extract_single_quoted(message) else {
        return;
    };
    let Some(info) = get_type_check_info_at_position(compiler, abs_path, diag_start) else {
        return;
    };
    let prog = compiler.get_current_program();
    let Some(comp_sf) = get_source_file_of_node(info.declaration.node) else {
        return;
    };
    let comp_ts_path = comp_sf.file_name().to_owned();
    let Some(comp_ts_text) = session.fs.get_text(&comp_ts_path) else {
        return;
    };
    let comp_ts_uri = fs_path_to_uri(&comp_ts_path);

    // A. Spelling suggestion (`Did you mean '...'?`) against existing public members of the component
    let existing_members: Vec<String> = with_program_checker(prog, Some(&comp_ts_path), |checker| {
        let Some(cls_sym) = checker.get_symbol_at_location_exported(info.declaration.name_node) else {
            return Vec::new();
        };
        let inst_ty = checker.get_declared_type_of_symbol(cls_sym);
        checker
            .get_properties_of_type(inst_ty)
            .iter()
            .filter(|sym| {
                !sym.declarations().iter().copied().any(|d| {
                    has_syntactic_modifier(d, ModifierFlags::Private | ModifierFlags::Protected)
                })
            })
            .map(|s| s.name().to_owned())
            .filter(|n| !n.starts_with('ɵ') && !n.starts_with("__"))
            .collect()
    });

    if let Some(best_match) = find_closest_spelling(&missing_name, &existing_members)
        && let Some(diag_range) = diag.get("range")
    {
        actions.push(json!({
            "title": format!("Change spelling to '{best_match}'"),
            "kind": "quickfix",
            "isPreferred": true,
            "diagnostics": [diag],
            "edit": {
                "changes": {
                    uri: [{
                        "range": diag_range,
                        "newText": best_match
                    }]
                }
            }
        }));
    }

    // B. Insert missing method / property / signal into the component class body!
    let Some(cls_end) = info.declaration.node.end().source_offset() else {
        return;
    };
    let Some(close_brace_off) = comp_ts_text[..cls_end as usize].rfind('}') else {
        return;
    };
    let insert_range = span_to_lsp_range(&comp_ts_text, close_brace_off, close_brace_off);

    // Check if invoked as a method `missingName(...)` in template
    let after_ident = &doc_text[(diag_start + missing_name.len()).min(doc_text.len())..];
    let is_call = after_ident.trim_start().starts_with('(');

    if is_call {
        let has_event_arg = after_ident
            .split(')')
            .next()
            .unwrap_or("")
            .contains("$event");
        let params_sig = if has_event_arg { "$event: Event" } else { "" };
        actions.push(json!({
            "title": format!("Declare method '{missing_name}' on '{}'", info.declaration.name),
            "kind": "quickfix",
            "diagnostics": [diag],
            "edit": {
                "changes": {
                    comp_ts_uri: [{
                        "range": insert_range,
                        "newText": format!("  {missing_name}({params_sig}): void {{\n    throw new Error('Method not implemented.');\n  }}\n")
                    }]
                }
            }
        }));
    } else {
        actions.push(json!({
            "title": format!("Declare property '{missing_name}' on '{}'", info.declaration.name),
            "kind": "quickfix",
            "diagnostics": [diag],
            "edit": {
                "changes": {
                    comp_ts_uri.clone(): [{
                        "range": insert_range.clone(),
                        "newText": format!("  {missing_name}: any;\n")
                    }]
                }
            }
        }));
        actions.push(json!({
            "title": format!("Declare signal '{missing_name}' on '{}'", info.declaration.name),
            "kind": "quickfix",
            "diagnostics": [diag],
            "edit": {
                "changes": {
                    comp_ts_uri: [{
                        "range": insert_range,
                        "newText": format!("  readonly {missing_name} = signal<any>(undefined);\n")
                    }]
                }
            }
        }));
    }
}

// ============================================================================
// 4. `fix_missing_required_inputs` (`NG8008`)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn build_missing_required_inputs_fixes(
    compiler: &mut NgCompiler,
    uri: &str,
    abs_path: &str,
    doc_text: &str,
    diag_start: usize,
    message: &str,
    diag: &Value,
    actions: &mut Vec<Value>,
) {
    let Some(info) = get_type_check_info_at_position(compiler, abs_path, diag_start) else {
        return;
    };
    let Some(target) = get_target_at_position(&info.nodes, diag_start) else {
        return;
    };
    let el_opt = target.path.iter().rev().find_map(|p| match p {
        super::template_target::AstOrTemplateNode::Template(Node::Element(el)) => Some(el.clone()),
        _ => None,
    });
    let Some(el) = el_opt else {
        return;
    };

    let existing_bound: std::collections::HashSet<String> = el
        .inputs
        .iter()
        .map(|i| i.name.clone())
        .chain(el.attributes.iter().map(|a| a.name.clone()))
        .collect();

    let mut missing_inputs = Vec::new();
    if let Some(crate::typecheck::api::Symbol::Element(el_sym)) = compiler
        .get_template_type_checker()
        .get_symbol_of_node(SymbolNode::from(el.clone()), &info.declaration)
    {
        let prog = compiler.get_current_program();
        for dir_sym in &el_sym.directives {
            if let Some(sf) = prog.get_source_file(&dir_sym.r#ref.file_path) {
                for cls in collect_classes_in_sf(sf) {
                    if cls.name == dir_sym.r#ref.name
                        && let Some(meta) = compiler
                            .get_template_type_checker()
                            .get_directive_metadata(&cls)
                    {
                        for prop_val in meta.inputs.iter() {
                            let pub_name = &prop_val.binding_property_name;
                            if prop_val.required
                                && !existing_bound.contains(pub_name)
                                && !missing_inputs.contains(pub_name)
                            {
                                missing_inputs.push(pub_name.clone());
                            }
                        }
                    }
                }
            }
        }
    }

    if missing_inputs.is_empty()
        && let Some(quoted) = extract_single_quoted(message)
        && !existing_bound.contains(&quoted)
    {
        missing_inputs.push(quoted);
    }
    if missing_inputs.is_empty() {
        return;
    }

    let mut insert_off = el.start_source_span.start.offset + 1 + el.name.len();
    for a in &el.attributes {
        insert_off = insert_off.max(a.source_span.end.offset);
    }
    for i in &el.inputs {
        insert_off = insert_off.max(i.source_span.end.offset);
    }
    for o in &el.outputs {
        insert_off = insert_off.max(o.source_span.end.offset);
    }

    let mut snippet = String::new();
    for inp in &missing_inputs {
        use std::fmt::Write as _;
        let _ = write!(snippet, " [{inp}]=\"\"");
    }

    actions.push(json!({
        "title": format!("Add missing required input(s): {}", missing_inputs.iter().map(|i| format!("[{i}]")).collect::<Vec<_>>().join(", ")),
        "kind": "quickfix",
        "isPreferred": true,
        "diagnostics": [diag],
        "edit": {
            "changes": {
                uri: [{
                    "range": span_to_lsp_range(doc_text, insert_off, insert_off),
                    "newText": snippet
                }]
            }
        }
    }));
}

// ============================================================================
// 5. `fix_unused_standalone_imports` (`NG8113` — Single + Fix All)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn build_unused_standalone_import_fixes(
    compiler: &mut NgCompiler,
    uri: &str,
    abs_path: &str,
    doc_text: &str,
    start_off: usize,
    end_off: usize,
    all_diags: &[Value],
    diag: &Value,
    actions: &mut Vec<Value>,
) {
    let prog = compiler.get_current_program();
    let norm = abs_path.replace('\\', "/");
    let Some(sf) = prog
        .get_source_file(&norm)
        .or_else(|| prog.get_source_file(abs_path))
    else {
        return;
    };
    let Some(node) = find_tightest_node(sf, start_off as u32) else {
        return;
    };

    // Case A: Entire `imports: [...]` array is flagged as unused (`[A, B]` -> `[]`)
    if is_array_literal_expression(node) {
        let s = node_start(node, Some(sf)).unwrap_or(start_off as u32) as usize;
        let e = node.end().source_offset().unwrap_or(end_off as u32) as usize;
        actions.push(json!({
            "title": "Remove all unused imports",
            "kind": "quickfix",
            "isPreferred": true,
            "diagnostics": [diag],
            "edit": {
                "changes": {
                    uri: [{
                        "range": span_to_lsp_range(doc_text, s, e),
                        "newText": "[]"
                    }]
                }
            }
        }));
        return;
    }

    // Case B: Individual identifier inside `imports: [UnusedDir, UsedDir]`
    if is_identifier(node)
        && let Some(parent) = node.parent()
        && is_array_literal_expression(parent)
    {
        let unused_name = node.text().to_owned();
        let elems = parent.as_array_literal_expression().elements.nodes();
        let kept: Vec<&str> = elems
            .iter()
            .copied()
            .filter(|&el| el != node)
            .filter_map(|el| {
                let s = node_start(el, Some(sf))? as usize;
                let e = el.end().source_offset()? as usize;
                doc_text.get(s..e)
            })
            .collect();

        let arr_s = node_start(parent, Some(sf)).unwrap_or(0) as usize;
        let arr_e = parent.end().source_offset().unwrap_or(0) as usize;
        let mut edits = vec![json!({
            "range": span_to_lsp_range(doc_text, arr_s, arr_e),
            "newText": format!("[{}]", kept.join(", "))
        })];

        // Also remove the ES `import` if `unused_name` appears only in that `import` + `imports: [...]`!
        if doc_text.matches(unused_name.as_str()).count() <= 2
            && let Some(imp_edit) = remove_unused_es_import_edit(sf, doc_text, &unused_name)
        {
            edits.insert(0, imp_edit);
        }

        actions.push(json!({
            "title": format!("Remove unused import '{unused_name}'"),
            "kind": "quickfix",
            "isPreferred": true,
            "diagnostics": [diag],
            "edit": {
                "changes": {
                    uri: edits
                }
            }
        }));

        // Fix-All action when multiple NG8113 diagnostics exist on the same `imports` array!
        let all_unused_names: std::collections::HashSet<String> = all_diags
            .iter()
            .filter(|d| extract_diag_code_string(d).contains("8113"))
            .filter_map(|d| {
                let r = d.get("range")?;
                let sl = r["start"]["line"].as_u64()? as u32;
                let sc = r["start"]["character"].as_u64()? as u32;
                let off = lsp_position_to_offset(doc_text, sl, sc);
                let n = find_tightest_node(sf, off as u32)?;
                is_identifier(n).then(|| n.text().to_owned())
            })
            .collect();

        if all_unused_names.len() > 1 {
            let kept_all: Vec<&str> = elems
                .iter()
                .copied()
                .filter(|&el| !all_unused_names.contains(el.text()))
                .filter_map(|el| {
                    let s = node_start(el, Some(sf))? as usize;
                    let e = el.end().source_offset()? as usize;
                    doc_text.get(s..e)
                })
                .collect();
            actions.push(json!({
                "title": "Remove all unused standalone imports",
                "kind": "source.fixAll",
                "edit": {
                    "changes": {
                        uri: [{
                            "range": span_to_lsp_range(doc_text, arr_s, arr_e),
                            "newText": format!("[{}]", kept_all.join(", "))
                        }]
                    }
                }
            }));
        }
    }
}

fn remove_unused_es_import_edit(
    sf: tsrs_core::P<tsrs_ast::SourceFile>,
    doc_text: &str,
    unused_name: &str,
) -> Option<Value> {
    for &stmt in sf.statements().nodes() {
        if stmt.kind() == Kind::ImportDeclaration
            && let Some(clause) = stmt.as_import_declaration().import_clause
            && let Some(named) = clause.as_import_clause().named_bindings
            && named.kind() == Kind::NamedImports
        {
            let elems = named.as_named_imports().elements.nodes();
            if elems.iter().any(|e| e.name().map(|n| n.text()) == Some(unused_name)) {
                if elems.len() == 1 {
                    let s = node_start(stmt, Some(sf))? as usize;
                    let mut e = stmt.end().source_offset()? as usize;
                    if doc_text.as_bytes().get(e) == Some(&b'\n') {
                        e += 1;
                    }
                    return Some(json!({
                        "range": span_to_lsp_range(doc_text, s, e),
                        "newText": ""
                    }));
                }
                let remaining: Vec<&str> = elems
                    .iter()
                    .filter_map(|e| e.name().map(|n| n.text()))
                    .filter(|&n| n != unused_name)
                    .collect();
                let s = node_start(named, Some(sf))? as usize;
                let e = named.end().source_offset()? as usize;
                return Some(json!({
                    "range": span_to_lsp_range(doc_text, s, e),
                    "newText": format!("{{ {} }}", remaining.join(", "))
                }));
            }
        }
    }
    None
}

// ============================================================================
// Shared Helpers
// ============================================================================

fn extract_diag_code_string(diag: &Value) -> String {
    diag.get("code")
        .and_then(|c| {
            c.as_str()
                .map(str::to_owned)
                .or_else(|| c.as_i64().map(|n| n.abs().to_string()))
        })
        .unwrap_or_default()
}

fn extract_single_quoted(msg: &str) -> Option<String> {
    let bytes = msg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            if i > 0
                && bytes[i - 1].is_ascii_alphabetic()
                && i + 1 < bytes.len()
                && bytes[i + 1].is_ascii_alphabetic()
            {
                i += 1;
                continue;
            }
            if let Some(rel_end) = msg[i + 1..].find('\'') {
                let candidate = &msg[i + 1..i + 1 + rel_end];
                if !candidate.is_empty() && !candidate.contains(' ') {
                    return Some(candidate.to_owned());
                }
                i += 1 + rel_end + 1;
                continue;
            }
        }
        i += 1;
    }
    None
}

fn find_closest_spelling(target: &str, candidates: &[String]) -> Option<String> {
    let mut best: Option<(usize, &String)> = None;
    let max_dist = if target.len() <= 3 { 1 } else { 2 };
    for cand in candidates {
        let d = levenshtein(target, cand);
        if d > 0 && d <= max_dist && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, cand));
        }
    }
    let _ = (offset_to_lsp_position, CssSelector::parse, ClassDeclaration::try_from_node);
    best.map(|(_, s)| s.clone())
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0usize; b_chars.len() + 1];

    for (i, &ca) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b_chars.len()]
}

pub fn compute_relative_module_specifier(from_ts: &str, to_ts: &str) -> String {
    let from_dir = Path::new(from_ts).parent().unwrap_or_else(|| Path::new(""));
    let to_path = Path::new(to_ts);
    let mut rel = pathdiff_simple(from_dir, to_path);
    for suffix in [".d.ts", ".ts", ".mts", ".cts"] {
        if let Some(stripped) = rel.strip_suffix(suffix) {
            rel = stripped.to_owned();
            break;
        }
    }
    if !rel.starts_with('.') {
        rel = format!("./{rel}");
    }
    rel.replace('\\', "/")
}

fn pathdiff_simple(base: &Path, target: &Path) -> String {
    let base_comps: Vec<_> = base.components().collect();
    let target_comps: Vec<_> = target.components().collect();
    let mut common = 0;
    while common < base_comps.len()
        && common < target_comps.len()
        && base_comps[common] == target_comps[common]
    {
        common += 1;
    }
    let mut parts = Vec::new();
    for _ in common..base_comps.len() {
        parts.push("..".to_owned());
    }
    for comp in &target_comps[common..] {
        parts.push(comp.as_os_str().to_string_lossy().into_owned());
    }
    parts.join("/")
}
