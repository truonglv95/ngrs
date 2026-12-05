//! Custom Angular Language Server Protocol extensions & CodeLens (`api.ts` + VS Code commands):
//! - `textDocument/codeLens`: Shows `"Used as templateUrl in <ComponentName>"` at the top of `.html` files
//! - `angular/getTcb`: Returns the generated `.ngtypecheck.ts` TypeCheck Block & highlighted AST
//!   spans corresponding to the cursor position in a template (*"Angular: View Typecheck Block"*)
//! - `angular/getComponentsWithTemplateFile`: Returns `Location[]` of owning `@Component` class(es)
//! - `angular/getTemplateLocationForComponent`: Returns `Location` of external `.html` or inline
//!   `template` for the `@Component` containing the cursor.

use serde_json::{Value, json};
use tsrs_ast::get_source_file_of_node;

use crate::metadata::is_external_resource;
use crate::reflection::ClassDeclaration;
use crate::util::node_start;

use super::overlay_fs::{
    fs_path_to_uri, lsp_position_to_offset, normalize_key, span_to_lsp_range, uri_to_fs_path,
};
use super::session::LspWorkspaceSession;
use super::template_target::get_tcb_nodes_of_template_at_position;
use super::utils::{
    find_tightest_node, get_parent_class_declaration, get_type_check_info_at_position,
    is_typescript_file,
};

/// `textDocument/codeLens` — displays `"Used as templateUrl in AppComponent"` at line 0 of external `.html` templates.
pub fn handle_code_lens(session: &LspWorkspaceSession, params: &Value) -> Value {
    if let Ok(cfg) = session.config.read()
        && !cfg.enable_code_lens
    {
        return json!([]);
    }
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
    if is_typescript_file(&abs_path) {
        return json!([]);
    }

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            let comps = compiler.get_components_with_template_file(&normalize_key(&abs_path));
            let mut lenses = Vec::new();
            for decl in comps {
                let Some(cls) = ClassDeclaration::try_from_node(decl) else {
                    continue;
                };
                let Some(sf) = get_source_file_of_node(cls.node) else {
                    continue;
                };
                let start = node_start(cls.name_node, Some(sf)).unwrap_or(0) as usize;
                let end = cls.name_node.end().source_offset().unwrap_or(start as u32) as usize;
                let target_uri = fs_path_to_uri(sf.file_name());
                let target_range = span_to_lsp_range(sf.text(), start, end);

                lenses.push(json!({
                    "range": {
                        "start": { "line": 0, "character": 0 },
                        "end": { "line": 0, "character": 0 }
                    },
                    "command": {
                        "title": format!("Used as templateUrl in {}", cls.name),
                        "command": "ngrs.goToLocation",
                        "arguments": [target_uri, target_range]
                    }
                }));
            }
            Value::Array(lenses)
        })
        .unwrap_or_else(|| json!([]))
}

/// `angular/getTcb` — 1:1 with `LanguageService.getTcb(fileName, position)`!
pub fn handle_get_tcb(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return Value::Null;
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return Value::Null;
    };
    let offset = lsp_position_to_offset(&doc_text, line, col);

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            let info = get_type_check_info_at_position(compiler, &abs_path, offset)?;
            let tcb_node = compiler
                .get_template_type_checker()
                .get_type_check_block(&info.declaration)?;
            let tcb_sf = get_source_file_of_node(tcb_node)?;
            let tcb_text = tcb_sf.text();

            let matched_nodes =
                get_tcb_nodes_of_template_at_position(&info.nodes, offset, tcb_node)
                    .unwrap_or_default();

            let selections: Vec<Value> = matched_nodes
                .into_iter()
                .filter_map(|n| {
                    let s = node_start(n, Some(tcb_sf))? as usize;
                    let e = n.end().source_offset()? as usize;
                    Some(span_to_lsp_range(tcb_text, s, e))
                })
                .collect();

            Some(json!({
                "uri": fs_path_to_uri(tcb_sf.file_name()),
                "fileName": tcb_sf.file_name(),
                "content": tcb_text,
                "selections": selections
            }))
        })
        .flatten()
        .unwrap_or(Value::Null)
}

/// `angular/getComponentsWithTemplateFile` — returns `Location[]` of all `@Component` classes
/// referencing a `.html` template file.
pub fn handle_get_components_for_template(session: &LspWorkspaceSession, params: &Value) -> Value {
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

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            let comps = compiler.get_components_with_template_file(&normalize_key(&abs_path));
            let mut locs = Vec::new();
            for decl in comps {
                if let Some(cls) = ClassDeclaration::try_from_node(decl)
                    && let Some(sf) = get_source_file_of_node(cls.node)
                {
                    let s = node_start(cls.name_node, Some(sf)).unwrap_or(0) as usize;
                    let e = cls.name_node.end().source_offset().unwrap_or(s as u32) as usize;
                    locs.push(json!({
                        "uri": fs_path_to_uri(sf.file_name()),
                        "range": span_to_lsp_range(sf.text(), s, e)
                    }));
                }
            }
            Value::Array(locs)
        })
        .unwrap_or_else(|| json!([]))
}

/// `angular/getTemplateLocationForComponent` — returns `Location` of the template (`.html` or
/// inline `template` literal) for the `@Component` containing cursor `position`.
pub fn handle_get_template_for_component(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return Value::Null;
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return Value::Null;
    };
    let offset = lsp_position_to_offset(&doc_text, line, col);

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            let norm = normalize_key(&abs_path);
            let prog = compiler.get_current_program();
            let sf = prog
                .get_source_file(&norm)
                .or_else(|| prog.get_source_file(&abs_path))?;
            let tightest = find_tightest_node(sf, offset as u32)?;
            let cls = get_parent_class_declaration(tightest)?;
            let tpl_res = compiler.get_directive_resources(&cls)?.template?;

            if is_external_resource(&tpl_res) {
                let path = tpl_res.path?;
                Some(json!({
                    "uri": fs_path_to_uri(path.as_str()),
                    "range": {
                        "start": { "line": 0, "character": 0 },
                        "end": { "line": 0, "character": 0 }
                    }
                }))
            } else {
                let s = node_start(tpl_res.node, Some(sf)).unwrap_or(0) as usize;
                let e = tpl_res.node.end().source_offset().unwrap_or(s as u32) as usize;
                Some(json!({
                    "uri": fs_path_to_uri(sf.file_name()),
                    "range": span_to_lsp_range(sf.text(), s, e)
                }))
            }
        })
        .flatten()
        .unwrap_or(Value::Null)
}

fn extract_pos(params: &Value) -> Option<(String, u32, u32)> {
    let uri = params.get("textDocument")?.get("uri")?.as_str()?;
    let abs = uri_to_fs_path(uri)?;
    let pos = params.get("position")?;
    let line = pos.get("line")?.as_u64()? as u32;
    let col = pos.get("character")?.as_u64()? as u32;
    Some((abs, line, col))
}
