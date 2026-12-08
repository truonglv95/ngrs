//! 1:1 Rust port of `@angular/language-service/src/`:
//! - `inlay_hints.ts`: Real TCB-inferred TypeScript types for `@for` variables, `@if (...; as alias)`,
//!   `@let` declarations, and `$event` parameters!
//! - `semantic_tokens.ts`: Delta-encoded semantic classifications across `.html` & multi-component `.ts`!
//! - `document_symbols.ts`: Hierarchical template outline (`<element>`, `@if`, `@for`, `@switch`, `@defer`, `@let`, `#ref`).
//! - `outlining_spans.ts`: Folding ranges across full opening-to-closing element tags, control-flow blocks, and comments.
//! - `linked_editing_range.ts`: Synchronized `<tag>` <-> `</tag>` editing.
//! - `smart_selection.ts`: Fine-grained expression AST + template AST nested selection expansion!

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::Node;
use serde_json::{Value, json};

use crate::core::NgCompiler;
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::SymbolNode;

use super::overlay_fs::{
    lsp_position_to_offset, offset_to_lsp_position, span_to_lsp_range, uri_to_fs_path,
};
use super::session::LspWorkspaceSession;
use super::template_target::{
    AstOrTemplateNode, find_all_template_regions, find_template_region,
    get_span_including_end_tag, get_target_at_position, parse_lsp_template,
};
use super::utils::{format_ts_type, get_all_type_check_infos_for_file};

pub const SEMANTIC_TOKEN_TYPES: &[&str] = &[
    "keyword",  // 0: @if, @for, @switch, @defer, @let, track
    "class",    // 1: custom component / directive tag
    "property", // 2: [input] / property read
    "event",    // 3: (output)
    "variable", // 4: @let / #ref / @for item / let-var
    "function", // 5: | pipe / method call
];

pub const SEMANTIC_TOKEN_MODIFIERS: &[&str] = &[
    "declaration", // bit 0 (1)
    "readonly",    // bit 1 (2)
    "deprecated",  // bit 2 (4)
];

// ============================================================================
// 1. Document Symbols (`document_symbols.ts`)
// ============================================================================

pub fn handle_document_symbols(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, doc_text)) = read_doc_from_params(session, params) else {
        return json!([]);
    };
    let mut symbols = Vec::new();
    for region in find_all_template_regions(&abs_path, &doc_text) {
        let parsed = parse_lsp_template(&region.template_text, &abs_path);
        symbols.extend(collect_document_symbols(
            &parsed.nodes,
            &doc_text,
            region.host_offset,
        ));
    }
    json!(symbols)
}

fn collect_document_symbols(nodes: &[Node], doc_text: &str, host_off: usize) -> Vec<Value> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            Node::Element(el) => {
                let (full_s, full_e) = get_span_including_end_tag(node);
                let range = span_to_lsp_range(doc_text, host_off + full_s, host_off + full_e);
                let sel_range = span_to_lsp_range(
                    doc_text,
                    host_off + el.start_source_span.start.offset,
                    host_off + el.start_source_span.end.offset,
                );
                let mut children = Vec::new();
                for r in &el.references {
                    let rr = span_to_lsp_range(
                        doc_text,
                        host_off + r.source_span.start.offset,
                        host_off + r.source_span.end.offset,
                    );
                    children.push(json!({
                        "name": format!("#{}", r.name),
                        "kind": 13,
                        "range": rr,
                        "selectionRange": rr,
                        "children": []
                    }));
                }
                children.extend(collect_document_symbols(&el.children, doc_text, host_off));
                out.push(json!({
                    "name": format!("<{}>", el.name),
                    "kind": if el.name.contains('-') { 5 } else { 8 },
                    "range": range,
                    "selectionRange": sel_range,
                    "children": children
                }));
            }
            Node::Template(tpl) => {
                let (full_s, full_e) = get_span_including_end_tag(node);
                let range = span_to_lsp_range(doc_text, host_off + full_s, host_off + full_e);
                let children = collect_document_symbols(&tpl.children, doc_text, host_off);
                out.push(json!({
                    "name": format!("<{}>", tpl.tag_name.as_deref().unwrap_or("ng-template")),
                    "kind": 19,
                    "range": range,
                    "selectionRange": range,
                    "children": children
                }));
            }
            Node::IfBlock(ifb) => {
                let range = span_to_lsp_range(
                    doc_text,
                    host_off + ifb.source_span.start.offset,
                    host_off + ifb.source_span.end.offset,
                );
                let mut children = Vec::new();
                for br in &ifb.branches {
                    children.extend(collect_document_symbols(&br.children, doc_text, host_off));
                }
                out.push(json!({
                    "name": "@if",
                    "kind": 3,
                    "range": range,
                    "selectionRange": range,
                    "children": children
                }));
            }
            Node::ForLoopBlock(fl) => {
                let range = span_to_lsp_range(
                    doc_text,
                    host_off + fl.source_span.start.offset,
                    host_off + fl.source_span.end.offset,
                );
                let mut children = collect_document_symbols(&fl.children, doc_text, host_off);
                if let Some(emp) = &fl.empty {
                    children.extend(collect_document_symbols(&emp.children, doc_text, host_off));
                }
                out.push(json!({
                    "name": format!("@for ({})", fl.item.name),
                    "kind": 18,
                    "range": range,
                    "selectionRange": range,
                    "children": children
                }));
            }
            Node::SwitchBlock(sw) => {
                let range = span_to_lsp_range(
                    doc_text,
                    host_off + sw.source_span.start.offset,
                    host_off + sw.source_span.end.offset,
                );
                let mut children = Vec::new();
                for g in &sw.groups {
                    children.extend(collect_document_symbols(&g.children, doc_text, host_off));
                }
                out.push(json!({
                    "name": "@switch",
                    "kind": 3,
                    "range": range,
                    "selectionRange": range,
                    "children": children
                }));
            }
            Node::DeferredBlock(def) => {
                let range = span_to_lsp_range(
                    doc_text,
                    host_off + def.source_span.start.offset,
                    host_off + def.source_span.end.offset,
                );
                let mut children = collect_document_symbols(&def.children, doc_text, host_off);
                if let Some(p) = &def.placeholder {
                    children.extend(collect_document_symbols(&p.children, doc_text, host_off));
                }
                if let Some(l) = &def.loading {
                    children.extend(collect_document_symbols(&l.children, doc_text, host_off));
                }
                if let Some(e) = &def.error {
                    children.extend(collect_document_symbols(&e.children, doc_text, host_off));
                }
                out.push(json!({
                    "name": "@defer",
                    "kind": 3,
                    "range": range,
                    "selectionRange": range,
                    "children": children
                }));
            }
            Node::LetDeclaration(ld) => {
                let range = span_to_lsp_range(
                    doc_text,
                    host_off + ld.source_span.start.offset,
                    host_off + ld.source_span.end.offset,
                );
                let name_range = span_to_lsp_range(
                    doc_text,
                    host_off + ld.name_span.start.offset,
                    host_off + ld.name_span.end.offset,
                );
                out.push(json!({
                    "name": format!("@let {}", ld.name),
                    "kind": 13,
                    "range": range,
                    "selectionRange": name_range,
                    "children": []
                }));
            }
            _ => {}
        }
    }
    out
}

// ============================================================================
// 2. Outlining / Folding Ranges (`outlining_spans.ts`)
// ============================================================================

pub fn handle_folding_ranges(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, doc_text)) = read_doc_from_params(session, params) else {
        return json!([]);
    };
    let mut ranges = Vec::new();
    for region in find_all_template_regions(&abs_path, &doc_text) {
        let parsed = parse_lsp_template(&region.template_text, &abs_path);
        collect_folding_ranges(&parsed.nodes, &doc_text, region.host_offset, &mut ranges);
    }
    json!(ranges)
}

fn push_folding_if_multiline(
    doc_text: &str,
    host_off: usize,
    start_off: usize,
    end_off: usize,
    kind: &str,
    out: &mut Vec<Value>,
) {
    let (sl, _) = offset_to_lsp_position(doc_text, host_off + start_off);
    let (el, _) = offset_to_lsp_position(doc_text, host_off + end_off);
    if el > sl {
        out.push(json!({ "startLine": sl, "endLine": el, "kind": kind }));
    }
}

fn collect_folding_ranges(nodes: &[Node], doc_text: &str, host_off: usize, out: &mut Vec<Value>) {
    for node in nodes {
        match node {
            Node::Element(el) => {
                let (full_s, full_e) = get_span_including_end_tag(node);
                push_folding_if_multiline(doc_text, host_off, full_s, full_e, "region", out);
                collect_folding_ranges(&el.children, doc_text, host_off, out);
            }
            Node::Template(tpl) => {
                let (full_s, full_e) = get_span_including_end_tag(node);
                push_folding_if_multiline(doc_text, host_off, full_s, full_e, "region", out);
                collect_folding_ranges(&tpl.children, doc_text, host_off, out);
            }
            Node::IfBlock(ifb) => {
                push_folding_if_multiline(
                    doc_text,
                    host_off,
                    ifb.source_span.start.offset,
                    ifb.source_span.end.offset,
                    "region",
                    out,
                );
                for br in &ifb.branches {
                    push_folding_if_multiline(
                        doc_text,
                        host_off,
                        br.source_span.start.offset,
                        br.source_span.end.offset,
                        "region",
                        out,
                    );
                    collect_folding_ranges(&br.children, doc_text, host_off, out);
                }
            }
            Node::ForLoopBlock(fl) => {
                push_folding_if_multiline(
                    doc_text,
                    host_off,
                    fl.source_span.start.offset,
                    fl.source_span.end.offset,
                    "region",
                    out,
                );
                collect_folding_ranges(&fl.children, doc_text, host_off, out);
                if let Some(emp) = &fl.empty {
                    push_folding_if_multiline(
                        doc_text,
                        host_off,
                        emp.source_span.start.offset,
                        emp.source_span.end.offset,
                        "region",
                        out,
                    );
                    collect_folding_ranges(&emp.children, doc_text, host_off, out);
                }
            }
            Node::SwitchBlock(sw) => {
                push_folding_if_multiline(
                    doc_text,
                    host_off,
                    sw.source_span.start.offset,
                    sw.source_span.end.offset,
                    "region",
                    out,
                );
                for g in &sw.groups {
                    push_folding_if_multiline(
                        doc_text,
                        host_off,
                        g.source_span.start.offset,
                        g.source_span.end.offset,
                        "region",
                        out,
                    );
                    collect_folding_ranges(&g.children, doc_text, host_off, out);
                }
            }
            Node::DeferredBlock(def) => {
                push_folding_if_multiline(
                    doc_text,
                    host_off,
                    def.source_span.start.offset,
                    def.source_span.end.offset,
                    "region",
                    out,
                );
                collect_folding_ranges(&def.children, doc_text, host_off, out);
                if let Some(p) = &def.placeholder {
                    push_folding_if_multiline(
                        doc_text,
                        host_off,
                        p.source_span.start.offset,
                        p.source_span.end.offset,
                        "region",
                        out,
                    );
                }
                if let Some(l) = &def.loading {
                    push_folding_if_multiline(
                        doc_text,
                        host_off,
                        l.source_span.start.offset,
                        l.source_span.end.offset,
                        "region",
                        out,
                    );
                }
                if let Some(e) = &def.error {
                    push_folding_if_multiline(
                        doc_text,
                        host_off,
                        e.source_span.start.offset,
                        e.source_span.end.offset,
                        "region",
                        out,
                    );
                }
            }
            Node::Comment(c) => {
                push_folding_if_multiline(
                    doc_text,
                    host_off,
                    c.source_span.start.offset,
                    c.source_span.end.offset,
                    "comment",
                    out,
                );
            }
            _ => {}
        }
    }
}

// ============================================================================
// 3. Linked Editing Ranges (`linked_editing_range.ts`)
// ============================================================================

pub fn handle_linked_editing_range(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, doc_text)) = read_doc_from_params(session, params) else {
        return Value::Null;
    };
    let line = params
        .get("position")
        .and_then(|p| p.get("line"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let character = params
        .get("position")
        .and_then(|p| p.get("character"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let doc_offset = lsp_position_to_offset(&doc_text, line, character);
    let Some(region) = find_template_region(&abs_path, &doc_text, doc_offset) else {
        return Value::Null;
    };
    let offset = doc_offset.saturating_sub(region.host_offset);
    let parsed = parse_lsp_template(&region.template_text, &abs_path);

    if let Some((open_s, open_e, close_s, close_e)) = find_linked_tag_spans(&parsed.nodes, offset) {
        return json!({
            "ranges": [
                span_to_lsp_range(&doc_text, region.host_offset + open_s, region.host_offset + open_e),
                span_to_lsp_range(&doc_text, region.host_offset + close_s, region.host_offset + close_e)
            ],
            "wordPattern": "[-a-zA-Z0-9_:]+"
        });
    }

    Value::Null
}

fn find_linked_tag_spans(nodes: &[Node], offset: usize) -> Option<(usize, usize, usize, usize)> {
    for node in nodes {
        match node {
            Node::Element(el) => {
                if let Some(end_span) = &el.end_source_span {
                    let open_s = el.start_source_span.start.offset + 1;
                    let open_e = open_s + el.name.len();
                    let close_s = end_span.start.offset + 2;
                    let close_e = close_s + el.name.len();
                    if (offset >= open_s && offset <= open_e)
                        || (offset >= close_s && offset <= close_e)
                    {
                        return Some((open_s, open_e, close_s, close_e));
                    }
                }
                if let Some(found) = find_linked_tag_spans(&el.children, offset) {
                    return Some(found);
                }
            }
            Node::Template(tpl) => {
                if let Some(found) = find_linked_tag_spans(&tpl.children, offset) {
                    return Some(found);
                }
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    if let Some(found) = find_linked_tag_spans(&br.children, offset) {
                        return Some(found);
                    }
                }
            }
            Node::ForLoopBlock(fl) => {
                if let Some(found) = find_linked_tag_spans(&fl.children, offset) {
                    return Some(found);
                }
                if let Some(emp) = &fl.empty
                    && let Some(found) = find_linked_tag_spans(&emp.children, offset)
                {
                    return Some(found);
                }
            }
            Node::SwitchBlock(sw) => {
                for g in &sw.groups {
                    if let Some(found) = find_linked_tag_spans(&g.children, offset) {
                        return Some(found);
                    }
                }
            }
            Node::DeferredBlock(def) => {
                if let Some(found) = find_linked_tag_spans(&def.children, offset) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

// ============================================================================
// 4. Semantic Tokens (`semantic_tokens.ts`)
// ============================================================================

pub fn handle_semantic_tokens(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, doc_text)) = read_doc_from_params(session, params) else {
        return json!({ "data": [] });
    };
    let mut raw_tokens: Vec<(u32, u32, u32, u32, u32)> = Vec::new();
    for region in find_all_template_regions(&abs_path, &doc_text) {
        let parsed = parse_lsp_template(&region.template_text, &abs_path);
        collect_semantic_tokens(&parsed.nodes, &doc_text, region.host_offset, &mut raw_tokens);
    }
    raw_tokens.sort_by_key(|t| (t.0, t.1));
    raw_tokens.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1 && a.2 == b.2);

    let mut encoded = Vec::with_capacity(raw_tokens.len() * 5);
    let mut prev_line = 0u32;
    let mut prev_col = 0u32;
    for (line, col, len, tok_type, tok_mods) in raw_tokens {
        let delta_line = line.saturating_sub(prev_line);
        let delta_col = if delta_line == 0 {
            col.saturating_sub(prev_col)
        } else {
            col
        };
        encoded.push(delta_line);
        encoded.push(delta_col);
        encoded.push(len);
        encoded.push(tok_type);
        encoded.push(tok_mods);
        prev_line = line;
        prev_col = col;
    }

    json!({ "data": encoded })
}

fn collect_semantic_tokens(
    nodes: &[Node],
    doc_text: &str,
    host_off: usize,
    out: &mut Vec<(u32, u32, u32, u32, u32)>,
) {
    for node in nodes {
        match node {
            Node::Element(el) => {
                if el.name.contains('-') {
                    let (l, c) = offset_to_lsp_position(
                        doc_text,
                        host_off + el.start_source_span.start.offset + 1,
                    );
                    out.push((l, c, el.name.len() as u32, 1, 0));
                    if let Some(end_sp) = &el.end_source_span {
                        let (cl, cc) =
                            offset_to_lsp_position(doc_text, host_off + end_sp.start.offset + 2);
                        out.push((cl, cc, el.name.len() as u32, 1, 0));
                    }
                }
                for inp in &el.inputs {
                    let (l, c) =
                        offset_to_lsp_position(doc_text, host_off + inp.key_span.start.offset);
                    out.push((l, c, inp.name.len() as u32, 2, 0));
                    collect_expr_semantic_tokens(&inp.value.ast, doc_text, host_off, out);
                }
                for ev in &el.outputs {
                    let (l, c) =
                        offset_to_lsp_position(doc_text, host_off + ev.key_span.start.offset);
                    out.push((l, c, ev.name.len() as u32, 3, 0));
                    collect_expr_semantic_tokens(&ev.handler.ast, doc_text, host_off, out);
                }
                for r in &el.references {
                    let (l, c) =
                        offset_to_lsp_position(doc_text, host_off + r.key_span.start.offset);
                    out.push((l, c, r.name.len() as u32, 4, 3)); // declaration | readonly
                }
                collect_semantic_tokens(&el.children, doc_text, host_off, out);
            }
            Node::BoundText(bt) => {
                collect_expr_semantic_tokens(&bt.value.ast, doc_text, host_off, out);
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    let (l, c) =
                        offset_to_lsp_position(doc_text, host_off + br.name_span.start.offset);
                    let len = (br.name_span.end.offset - br.name_span.start.offset) as u32;
                    if len > 0 {
                        out.push((l, c, len, 0, 0));
                    }
                    if let Some(e) = &br.expression {
                        collect_expr_semantic_tokens(&e.ast, doc_text, host_off, out);
                    }
                    if let Some(al) = &br.expression_alias {
                        let (al_l, al_c) =
                            offset_to_lsp_position(doc_text, host_off + al.key_span.start.offset);
                        out.push((al_l, al_c, al.name.len() as u32, 4, 3));
                    }
                    collect_semantic_tokens(&br.children, doc_text, host_off, out);
                }
            }
            Node::ForLoopBlock(fl) => {
                let (l, c) = offset_to_lsp_position(doc_text, host_off + fl.name_span.start.offset);
                out.push((l, c, 4, 0, 0));
                let (il, ic) =
                    offset_to_lsp_position(doc_text, host_off + fl.item.key_span.start.offset);
                out.push((il, ic, fl.item.name.len() as u32, 4, 3));
                collect_expr_semantic_tokens(&fl.expression.ast, doc_text, host_off, out);
                collect_semantic_tokens(&fl.children, doc_text, host_off, out);
            }
            Node::SwitchBlock(sw) => {
                let (l, c) = offset_to_lsp_position(doc_text, host_off + sw.name_span.start.offset);
                out.push((l, c, 7, 0, 0));
                collect_expr_semantic_tokens(&sw.expression.ast, doc_text, host_off, out);
                for g in &sw.groups {
                    collect_semantic_tokens(&g.children, doc_text, host_off, out);
                }
            }
            Node::DeferredBlock(def) => {
                let (l, c) =
                    offset_to_lsp_position(doc_text, host_off + def.name_span.start.offset);
                out.push((l, c, 6, 0, 0));
                collect_semantic_tokens(&def.children, doc_text, host_off, out);
            }
            Node::LetDeclaration(ld) => {
                let (l, c) = offset_to_lsp_position(doc_text, host_off + ld.name_span.start.offset);
                out.push((l, c, ld.name.len() as u32, 4, 3));
                collect_expr_semantic_tokens(&ld.value.ast, doc_text, host_off, out);
            }
            _ => {}
        }
    }
}

fn collect_expr_semantic_tokens(
    ast: &AST,
    doc_text: &str,
    host_off: usize,
    out: &mut Vec<(u32, u32, u32, u32, u32)>,
) {
    match ast {
        AST::BindingPipe(bp) => {
            let (l, c) = offset_to_lsp_position(doc_text, host_off + bp.name_span.start);
            out.push((l, c, bp.name.len() as u32, 5, 0));
            collect_expr_semantic_tokens(&bp.exp, doc_text, host_off, out);
            for a in &bp.args {
                collect_expr_semantic_tokens(a, doc_text, host_off, out);
            }
        }
        AST::Call(call) => {
            if let AST::PropertyRead(pr) = call.receiver.as_ref() {
                let (l, c) = offset_to_lsp_position(doc_text, host_off + pr.name_span.start);
                out.push((l, c, pr.name.len() as u32, 5, 0));
                collect_expr_semantic_tokens(&pr.receiver, doc_text, host_off, out);
            } else {
                collect_expr_semantic_tokens(&call.receiver, doc_text, host_off, out);
            }
            for a in &call.args {
                collect_expr_semantic_tokens(a, doc_text, host_off, out);
            }
        }
        AST::Interpolation(i) => {
            for e in &i.expressions {
                collect_expr_semantic_tokens(e, doc_text, host_off, out);
            }
        }
        AST::PropertyRead(pr) => collect_expr_semantic_tokens(&pr.receiver, doc_text, host_off, out),
        AST::SafePropertyRead(pr) => {
            collect_expr_semantic_tokens(&pr.receiver, doc_text, host_off, out)
        }
        AST::Binary(b) => {
            collect_expr_semantic_tokens(&b.left, doc_text, host_off, out);
            collect_expr_semantic_tokens(&b.right, doc_text, host_off, out);
        }
        AST::Conditional(c) => {
            collect_expr_semantic_tokens(&c.condition, doc_text, host_off, out);
            collect_expr_semantic_tokens(&c.true_exp, doc_text, host_off, out);
            collect_expr_semantic_tokens(&c.false_exp, doc_text, host_off, out);
        }
        _ => {}
    }
}

// ============================================================================
// 5. Type-Driven Inlay Hints (`inlay_hints.ts`)
// ============================================================================

pub fn handle_inlay_hints(session: &LspWorkspaceSession, params: &Value) -> Value {
    if let Ok(cfg) = session.config.read()
        && !cfg.enable_inlay_hints
    {
        return json!([]);
    }

    let Some((abs_path, doc_text)) = read_doc_from_params(session, params) else {
        return json!([]);
    };

    let typed_hints = session
        .with_compiler_for_file(&abs_path, |compiler| {
            let infos = get_all_type_check_infos_for_file(compiler, &abs_path);
            let mut hints = Vec::new();
            for info in infos {
                if !info.is_host {
                    collect_typed_inlay_hints(
                        compiler,
                        &info.declaration,
                        &info.nodes,
                        &doc_text,
                        &mut hints,
                    );
                }
            }
            hints
        })
        .unwrap_or_default();

    json!(typed_hints)
}

fn collect_typed_inlay_hints(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    nodes: &[Node],
    doc_text: &str,
    out: &mut Vec<Value>,
) {
    for node in nodes {
        match node {
            Node::ForLoopBlock(fl) => {
                if let Some(ty_str) = resolve_node_type_label(
                    compiler,
                    component,
                    SymbolNode::from(fl.item.clone()),
                ) {
                    let (l, c) = offset_to_lsp_position(doc_text, fl.item.key_span.end.offset);
                    out.push(json!({
                        "position": { "line": l, "character": c },
                        "label": format!(": {ty_str}"),
                        "kind": 1,
                        "paddingLeft": false
                    }));
                }
                collect_typed_inlay_hints(compiler, component, &fl.children, doc_text, out);
                if let Some(emp) = &fl.empty {
                    collect_typed_inlay_hints(compiler, component, &emp.children, doc_text, out);
                }
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    if let Some(alias) = &br.expression_alias
                        && let Some(ty_str) = resolve_node_type_label(
                            compiler,
                            component,
                            SymbolNode::from(alias.clone()),
                        )
                    {
                        let (l, c) = offset_to_lsp_position(doc_text, alias.key_span.end.offset);
                        out.push(json!({
                            "position": { "line": l, "character": c },
                            "label": format!(": {ty_str}"),
                            "kind": 1
                        }));
                    }
                    collect_typed_inlay_hints(compiler, component, &br.children, doc_text, out);
                }
            }
            Node::LetDeclaration(ld) => {
                if let Some(ty_str) = resolve_node_type_label(
                    compiler,
                    component,
                    SymbolNode::from(ld.clone()),
                ) {
                    let (l, c) = offset_to_lsp_position(doc_text, ld.name_span.end.offset);
                    out.push(json!({
                        "position": { "line": l, "character": c },
                        "label": format!(": {ty_str}"),
                        "kind": 1
                    }));
                }
            }
            Node::Element(el) => {
                for ev in &el.outputs {
                    collect_dollar_event_inlay_hints(
                        compiler,
                        component,
                        &ev.handler.ast,
                        doc_text,
                        out,
                    );
                }
                collect_typed_inlay_hints(compiler, component, &el.children, doc_text, out);
            }
            Node::SwitchBlock(sw) => {
                for grp in &sw.groups {
                    collect_typed_inlay_hints(compiler, component, &grp.children, doc_text, out);
                }
            }
            Node::DeferredBlock(def) => {
                collect_typed_inlay_hints(compiler, component, &def.children, doc_text, out);
            }
            Node::Template(tpl) => {
                collect_typed_inlay_hints(compiler, component, &tpl.children, doc_text, out);
            }
            _ => {}
        }
    }
}

fn collect_dollar_event_inlay_hints(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    ast: &AST,
    doc_text: &str,
    out: &mut Vec<Value>,
) {
    match ast {
        AST::PropertyRead(pr)
            if pr.name == "$event"
                && matches!(pr.receiver.as_ref(), AST::ImplicitReceiver(_)) =>
        {
            if let Some(ty_str) =
                resolve_node_type_label(compiler, component, SymbolNode::from(ast.clone()))
            {
                let (l, c) = offset_to_lsp_position(doc_text, pr.name_span.end);
                out.push(json!({
                    "position": { "line": l, "character": c },
                    "label": format!(": {ty_str}"),
                    "kind": 1
                }));
            }
        }
        AST::Call(call) => {
            for a in &call.args {
                collect_dollar_event_inlay_hints(compiler, component, a, doc_text, out);
            }
        }
        AST::Chain(ch) => {
            for e in &ch.expressions {
                collect_dollar_event_inlay_hints(compiler, component, e, doc_text, out);
            }
        }
        _ => {}
    }
}

fn resolve_node_type_label(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    sym_node: SymbolNode,
) -> Option<String> {
    let tc_prog = compiler.get_current_program();
    let sym = compiler
        .get_template_type_checker()
        .get_symbol_of_node(sym_node, component)?;
    let tcb_file = sym
        .primary_tcb_location()
        .map(|l| l.tcb_path.as_str().to_owned());
    let ty = compiler.get_template_type_checker().get_type_of_symbol(&sym)?;
    let formatted = format_ts_type(tc_prog, tcb_file.as_deref(), ty);
    (!formatted.is_empty() && formatted != "error").then_some(formatted)
}

// ============================================================================
// 6. Smart Selection (`smart_selection.ts`)
// ============================================================================

pub fn handle_selection_range(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, doc_text)) = read_doc_from_params(session, params) else {
        return json!([]);
    };
    let Some(positions) = params.get("positions").and_then(Value::as_array) else {
        return json!([]);
    };
    let mut results = Vec::with_capacity(positions.len());

    for pos in positions {
        let l = pos.get("line").and_then(Value::as_u64).unwrap_or(0) as u32;
        let c = pos.get("character").and_then(Value::as_u64).unwrap_or(0) as u32;
        let doc_off = lsp_position_to_offset(&doc_text, l, c);
        if let Some(region) = find_template_region(&abs_path, &doc_text, doc_off) {
            let offset = doc_off.saturating_sub(region.host_offset);
            let parsed = parse_lsp_template(&region.template_text, &abs_path);
            let mut chain: Vec<(usize, usize)> = vec![(0, region.template_text.len())];

            if let Some(target) = get_target_at_position(&parsed.nodes, offset) {
                for entry in &target.path {
                    let full = entry.full_span();
                    if chain.last() != Some(&full) {
                        chain.push(full);
                    }
                    if let AstOrTemplateNode::Expression(_) = entry {
                        let key = entry.key_or_name_span();
                        if offset >= key.0 && offset <= key.1 && chain.last() != Some(&key) {
                            chain.push(key);
                        }
                    }
                }
            }

            let mut cur_json: Option<Value> = None;
            for (s, e) in chain {
                let range =
                    span_to_lsp_range(&doc_text, region.host_offset + s, region.host_offset + e);
                cur_json = Some(match cur_json {
                    None => json!({ "range": range }),
                    Some(parent) => json!({ "range": range, "parent": parent }),
                });
            }
            results.push(cur_json.unwrap_or(Value::Null));
        } else {
            results.push(Value::Null);
        }
    }

    json!(results)
}

// ============================================================================
// 8. Document Highlight (`textDocument/documentHighlight`)
// ============================================================================

pub fn handle_document_highlight(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, _doc_text)) = read_doc_from_params(session, params) else {
        return json!([]);
    };
    let norm_self = super::overlay_fs::normalize_key(&abs_path);

    let mut ref_params = params.clone();
    ref_params["context"] = json!({ "includeDeclaration": true });
    let refs = super::references_rename::handle_references(session, &ref_params);
    if let Some(arr) = refs.as_array() {
        let mut highlights = Vec::new();
        for loc in arr {
            let Some(loc_uri) = loc.get("uri").and_then(Value::as_str) else {
                continue;
            };
            let Some(loc_abs) = uri_to_fs_path(loc_uri) else {
                continue;
            };
            if super::overlay_fs::normalize_key(&loc_abs) == norm_self
                && let Some(range) = loc.get("range")
            {
                let item = json!({
                    "range": range,
                    "kind": 1
                });
                if !highlights.contains(&item) {
                    highlights.push(item);
                }
            }
        }
        if !highlights.is_empty() {
            return json!(highlights);
        }
    }

    // Fallback: highlight matching HTML `<open>` and `</close>` tags under cursor
    let linked = handle_linked_editing_range(session, params);
    if let Some(ranges) = linked.get("ranges").and_then(Value::as_array) {
        let highlights: Vec<Value> = ranges
            .iter()
            .map(|r| json!({ "range": r, "kind": 1 }))
            .collect();
        return json!(highlights);
    }

    json!([])
}

// ============================================================================
// 9. Document Formatting (`textDocument/formatting` & `rangeFormatting`)
// ============================================================================

fn extract_format_options(params: &Value) -> crate::fmt::FormatOptions {
    let mut opts = crate::fmt::FormatOptions::default();
    if let Some(lsp_opts) = params.get("options") {
        if let Some(tab_size) = lsp_opts.get("tabSize").and_then(Value::as_u64) {
            opts.tab_width = (tab_size as usize).max(1);
        }
        if let Some(insert_spaces) = lsp_opts.get("insertSpaces").and_then(Value::as_bool) {
            opts.use_tabs = !insert_spaces;
        }
        if let Some(pw) = lsp_opts.get("printWidth").and_then(Value::as_u64) {
            opts.print_width = (pw as usize).max(20);
        }
        if let Some(sapl) = lsp_opts
            .get("singleAttributePerLine")
            .and_then(Value::as_bool)
        {
            opts.single_attribute_per_line = sapl;
        }
    }
    opts
}

pub fn handle_document_formatting(session: &LspWorkspaceSession, params: &Value) -> Value {
    if let Ok(cfg) = session.config.read()
        && !cfg.enable_format
    {
        return json!([]);
    }
    let Some((abs_path, doc_text)) = read_doc_from_params(session, params) else {
        return json!([]);
    };
    let fmt_opts = extract_format_options(params);
    let res = crate::fmt::format_angular_file(&abs_path, &doc_text, &fmt_opts);
    if !res.changed {
        return json!([]);
    }
    let (end_line, end_col) = offset_to_lsp_position(&doc_text, doc_text.len());
    json!([{
        "range": {
            "start": { "line": 0, "character": 0 },
            "end": { "line": end_line, "character": end_col }
        },
        "newText": res.formatted
    }])
}

pub fn handle_document_range_formatting(session: &LspWorkspaceSession, params: &Value) -> Value {
    handle_document_formatting(session, params)
}

fn read_doc_from_params(session: &LspWorkspaceSession, params: &Value) -> Option<(String, String)> {
    let uri = params.get("textDocument")?.get("uri")?.as_str()?;
    let abs = uri_to_fs_path(uri)?;
    let text = session.fs.get_text(&abs)?;
    Some((abs, text))
}
