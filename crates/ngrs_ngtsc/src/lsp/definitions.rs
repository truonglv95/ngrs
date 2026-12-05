//! 1:1 Rust port of `@angular/language-service/src/definitions.ts` (including both
//! `textDocument/definition` AND `textDocument/typeDefinition`).
//!
//! Supports:
//! - Jumping from `templateUrl`, `styleUrl`, and `styleUrls` in `.ts` directly to `.html`/`.scss`
//! - Jumping from `<app-comp>`, `[input]`, `(output)`, `[(twoWay)]`, `| pipe`, `{{ expr }}`,
//!   `#ref`, `let-var`, `@let`, `@for` variables to their exact TypeScript or template declarations
//! - Jumping to the underlying TypeScript interface/class/type alias via `textDocument/typeDefinition`
//! - Out-of-scope component/directive fallback when `NG8001` is active.

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::Node;
use serde_json::{Value, json};
use tsrs_ast::get_source_file_of_node;

use crate::core::NgCompiler;
use crate::file_system::AbsoluteFsPath;
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{
    GetPotentialAngularMetaOptions, Symbol, SymbolNode, TcbLocation, TemplateSourceMapping,
};
use crate::util::node_start;

use super::overlay_fs::{
    OverlayFileSystem, fs_path_to_uri, lsp_position_to_offset, span_to_lsp_range, uri_to_fs_path,
};
use super::quick_info::{selector_matches_attribute, selector_matches_element_tag};
use super::session::LspWorkspaceSession;
use super::template_target::{AstOrTemplateNode, TargetContext, get_target_at_position};
use super::utils::{
    get_all_declaration_spans, get_resource_url_target_at_position,
    get_type_check_info_at_position, with_program_checker,
};

pub fn handle_definition(session: &LspWorkspaceSession, params: &Value) -> Value {
    handle_definition_impl(session, params, false)
}

pub fn handle_type_definition(session: &LspWorkspaceSession, params: &Value) -> Value {
    handle_definition_impl(session, params, true)
}

fn handle_definition_impl(
    session: &LspWorkspaceSession,
    params: &Value,
    is_type_def: bool,
) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return Value::Null;
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return Value::Null;
    };
    let offset = lsp_position_to_offset(&doc_text, line, col);

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            // 1. In `.ts` files: check `templateUrl`, `styleUrl`, and `styleUrls`!
            if !is_type_def
                && let Some(res_url) = get_resource_url_target_at_position(compiler, &abs_path, offset)
                && let Some(target_file) = res_url.resolved_path
                && session.fs.get_text(&target_file).is_some()
            {
                return Some(json!({
                    "uri": fs_path_to_uri(&target_file),
                    "range": {
                        "start": { "line": 0, "character": 0 },
                        "end": { "line": 0, "character": 0 }
                    }
                }));
            }

            // 2. Resolve template / host-binding target
            let info = get_type_check_info_at_position(compiler, &abs_path, offset)?;
            let target = get_target_at_position(&info.nodes, offset)?;

            let mut nodes_to_query: Vec<AstOrTemplateNode> = Vec::new();
            match &target.context {
                TargetContext::TwoWayBindingContext { attr, event } => {
                    nodes_to_query.push(AstOrTemplateNode::Template(Node::BoundAttribute(
                        attr.clone(),
                    )));
                    nodes_to_query.push(AstOrTemplateNode::Template(Node::BoundEvent(
                        event.clone(),
                    )));
                }
                other => nodes_to_query.push(other.primary_node()),
            }

            let mut locations = Vec::new();
            for node in &nodes_to_query {
                // Skip `$event` for regular Go-to-Definition (only meaningful for Type Definition,
                // matching `definitions.ts` lines 92-98!)
                if !is_type_def && is_dollar_event(node) {
                    continue;
                }
                let locs = if is_type_def {
                    resolve_type_definitions_for_node(compiler, &info.declaration, node, &session.fs)
                } else {
                    resolve_definitions_for_node(compiler, &info.declaration, node, &session.fs)
                };
                for loc in locs {
                    if !locations.contains(&loc) {
                        locations.push(loc);
                    }
                }
            }

            if locations.is_empty() {
                None
            } else if locations.len() == 1 {
                Some(locations.remove(0))
            } else {
                Some(Value::Array(locations))
            }
        })
        .flatten()
        .unwrap_or(Value::Null)
}

fn resolve_definitions_for_node(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    target_node: &AstOrTemplateNode,
    fs: &OverlayFileSystem,
) -> Vec<Value> {
    let sym_node = match target_node {
        AstOrTemplateNode::Template(n) => SymbolNode::from(n.clone()),
        AstOrTemplateNode::Expression(e) => SymbolNode::from(e.clone()),
    };

    let symbol_opt = compiler
        .get_template_type_checker()
        .get_symbol_of_node(sym_node, component);

    let mut out = Vec::new();
    if let Some(symbol) = symbol_opt {
        match &symbol {
            Symbol::Directive(dir) => {
                push_symbol_ref_location(&dir.r#ref, fs, &mut out);
            }
            Symbol::Element(el_sym) => {
                let mut matched = false;
                for dir in &el_sym.directives {
                    if selector_matches_element_tag(dir.selector.as_deref(), &el_sym.template_node.name)
                    {
                        push_symbol_ref_location(&dir.r#ref, fs, &mut out);
                        matched = true;
                    }
                }
                if !matched {
                    push_out_of_scope_element_defs(
                        compiler,
                        component,
                        &el_sym.template_node.name,
                        fs,
                        &mut out,
                    );
                }
            }
            Symbol::DomBinding(dom_sym) => {
                let attr_name = match target_node {
                    AstOrTemplateNode::Template(Node::BoundAttribute(a)) => Some(a.name.as_str()),
                    AstOrTemplateNode::Template(Node::TextAttribute(a)) => Some(a.name.as_str()),
                    _ => None,
                };
                if let Some(name) = attr_name {
                    let host_dirs = match &dom_sym.host {
                        crate::typecheck::api::DomBindingHostSymbol::Element(e) => &e.directives,
                        crate::typecheck::api::DomBindingHostSymbol::Template(t) => &t.directives,
                    };
                    for dir in host_dirs {
                        if selector_matches_attribute(dir.selector.as_deref(), name) {
                            push_symbol_ref_location(&dir.r#ref, fs, &mut out);
                        }
                    }
                    if out.is_empty()
                        && let crate::typecheck::api::DomBindingHostSymbol::Element(host_el) =
                            &dom_sym.host
                    {
                        push_out_of_scope_binding_defs(
                            compiler,
                            component,
                            Some(&host_el.template_node.name),
                            name,
                            true,
                            fs,
                            &mut out,
                        );
                    }
                }
            }
            Symbol::InputBinding(inp) => {
                for b in &inp.bindings {
                    if let Some(ts_sym) = compiler
                        .get_template_type_checker()
                        .get_ts_symbol_of_binding(b)
                    {
                        push_ts_symbol_locations(compiler, ts_sym, fs, &mut out);
                    }
                }
            }
            Symbol::OutputBinding(ev) => {
                for b in &ev.bindings {
                    if let Some(ts_sym) = compiler
                        .get_template_type_checker()
                        .get_ts_symbol_of_binding(b)
                    {
                        push_ts_symbol_locations(compiler, ts_sym, fs, &mut out);
                    }
                }
            }
            Symbol::Pipe(pipe_sym) => {
                if let Some(ts_sym) = compiler
                    .get_template_type_checker()
                    .get_ts_symbol_of_symbol(&symbol)
                {
                    push_ts_symbol_locations(compiler, ts_sym, fs, &mut out);
                } else if let Some(cls_sym) = compiler
                    .get_template_type_checker()
                    .get_ts_symbol_of_class_symbol(&pipe_sym.class_symbol)
                {
                    push_ts_symbol_locations(compiler, cls_sym, fs, &mut out);
                }
            }
            Symbol::Variable(var_sym) => {
                push_template_local_location(
                    compiler,
                    &var_sym.local_var_location,
                    (
                        var_sym.declaration.key_span.start.offset,
                        var_sym.declaration.key_span.end.offset,
                    ),
                    fs,
                    &mut out,
                );
            }
            Symbol::LetDeclaration(let_sym) => {
                push_template_local_location(
                    compiler,
                    &let_sym.local_var_location,
                    (
                        let_sym.declaration.name_span.start.offset,
                        let_sym.declaration.name_span.end.offset,
                    ),
                    fs,
                    &mut out,
                );
            }
            Symbol::Reference(ref_sym) => {
                push_template_local_location(
                    compiler,
                    &ref_sym.reference_var_location,
                    (
                        ref_sym.declaration.key_span.start.offset,
                        ref_sym.declaration.key_span.end.offset,
                    ),
                    fs,
                    &mut out,
                );
            }
            Symbol::Expression(_) => {
                if let Some(ts_sym) = compiler
                    .get_template_type_checker()
                    .get_ts_symbol_of_symbol(&symbol)
                {
                    push_ts_symbol_locations(compiler, ts_sym, fs, &mut out);
                }
            }
            Symbol::SelectorlessComponent(sc) => {
                push_symbol_ref_location(&sc.r#ref, fs, &mut out);
            }
            Symbol::SelectorlessDirective(sd) => {
                push_symbol_ref_location(&sd.r#ref, fs, &mut out);
            }
            Symbol::Template(_) => {}
        }
    } else if let AstOrTemplateNode::Template(Node::BoundEvent(ev)) = target_node {
        push_out_of_scope_binding_defs(compiler, component, None, &ev.name, false, fs, &mut out);
    }

    out
}

fn resolve_type_definitions_for_node(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    target_node: &AstOrTemplateNode,
    fs: &OverlayFileSystem,
) -> Vec<Value> {
    let sym_node = match target_node {
        AstOrTemplateNode::Template(n) => SymbolNode::from(n.clone()),
        AstOrTemplateNode::Expression(e) => SymbolNode::from(e.clone()),
    };
    let Some(symbol) = compiler
        .get_template_type_checker()
        .get_symbol_of_node(sym_node, component)
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    match &symbol {
        Symbol::Element(_) | Symbol::Directive(_) | Symbol::DomBinding(_) => {
            return resolve_definitions_for_node(compiler, component, target_node, fs);
        }
        Symbol::Pipe(pipe_sym) => {
            if let Some(cls_sym) = compiler
                .get_template_type_checker()
                .get_ts_symbol_of_class_symbol(&pipe_sym.class_symbol)
            {
                push_ts_symbol_locations(compiler, cls_sym, fs, &mut out);
            }
        }
        _ => {
            if let Some(ts_type) = compiler.get_template_type_checker().get_type_of_symbol(&symbol)
            {
                let tc_prog = compiler.get_current_program();
                let type_syms = with_program_checker(tc_prog, None, |checker| {
                    let non_null = checker.get_non_nullable_type(ts_type);
                    let apparent = checker.get_apparent_type(non_null);
                    let mut syms = Vec::new();
                    if let Some(alias) = non_null.alias().and_then(|a| a.symbol()) {
                        syms.push(alias);
                    }
                    if let Some(s) = non_null.symbol()
                        && !syms.contains(&s)
                    {
                        syms.push(s);
                    }
                    if let Some(s) = apparent.symbol()
                        && !syms.contains(&s)
                    {
                        syms.push(s);
                    }
                    syms
                });
                for sym in type_syms {
                    push_ts_symbol_locations(compiler, sym, fs, &mut out);
                }
            }
        }
    }
    out
}

fn push_ts_symbol_locations(
    compiler: &mut NgCompiler,
    sym: tsrs_core::P<tsrs_ast::Symbol>,
    fs: &OverlayFileSystem,
    out: &mut Vec<Value>,
) {
    let tc_prog = compiler.get_current_program();
    // Unwrap import alias if needed so Go-to-Definition lands on the real declaration
    let resolved_sym = with_program_checker(tc_prog, None, |checker| {
        if sym.flags().intersects(tsrs_ast::SymbolFlags::Alias) {
            checker.get_aliased_symbol(sym)
        } else {
            sym
        }
    });

    for (file_path, start, end) in get_all_declaration_spans(resolved_sym) {
        if let Some(text) = fs.get_text(&file_path) {
            out.push(json!({
                "uri": fs_path_to_uri(&file_path),
                "range": span_to_lsp_range(&text, start, end)
            }));
        }
    }

    // Check if declaration was inside a tracked `.ngtypecheck.ts` shim (e.g. template variable reference!)
    if out.is_empty() {
        for &decl in resolved_sym.declarations() {
            let Some(sf) = get_source_file_of_node(decl) else {
                continue;
            };
            let abs = AbsoluteFsPath::new_unchecked(sf.file_name());
            if compiler
                .get_template_type_checker()
                .is_tracked_type_check_file(&abs)
                && let Some(pos) = node_start(decl, Some(sf))
            {
                let tcb_loc = TcbLocation::new(abs, true, pos);
                if let Some(mapping) = compiler
                    .get_template_type_checker()
                    .get_source_mapping_at_tcb_location(&tcb_loc)
                {
                    let tpl_file = template_file_from_mapping(&mapping.source_mapping);
                    if let Some(tpl_path) = tpl_file
                        && let Some(text) = fs.get_text(&tpl_path)
                    {
                        out.push(json!({
                            "uri": fs_path_to_uri(&tpl_path),
                            "range": span_to_lsp_range(
                                &text,
                                mapping.span.start.offset,
                                mapping.span.end.offset
                            )
                        }));
                    }
                }
            }
        }
    }
}

fn push_template_local_location(
    compiler: &mut NgCompiler,
    tcb_loc: &TcbLocation,
    decl_span: (usize, usize),
    fs: &OverlayFileSystem,
    out: &mut Vec<Value>,
) {
    if let Some(mapping) = compiler
        .get_template_type_checker()
        .get_source_mapping_at_tcb_location(tcb_loc)
        && let Some(tpl_path) = template_file_from_mapping(&mapping.source_mapping)
        && let Some(text) = fs.get_text(&tpl_path)
    {
        out.push(json!({
            "uri": fs_path_to_uri(&tpl_path),
            "range": span_to_lsp_range(&text, decl_span.0, decl_span.1)
        }));
    }
}

fn template_file_from_mapping(mapping: &TemplateSourceMapping) -> Option<String> {
    match mapping {
        TemplateSourceMapping::Direct { node } => {
            get_source_file_of_node(*node).map(|sf| sf.file_name().to_owned())
        }
        TemplateSourceMapping::External { template_url, .. } => Some(template_url.clone()),
        TemplateSourceMapping::Indirect { component_class, .. } => {
            get_source_file_of_node(component_class.node).map(|sf| sf.file_name().to_owned())
        }
    }
}

fn push_symbol_ref_location(
    sym_ref: &crate::typecheck::api::SymbolReference,
    fs: &OverlayFileSystem,
    out: &mut Vec<Value>,
) {
    if let Some(text) = fs.get_text(&sym_ref.file_path) {
        let start = sym_ref.position as usize;
        let end = start + sym_ref.name.len();
        out.push(json!({
            "uri": fs_path_to_uri(&sym_ref.file_path),
            "range": span_to_lsp_range(&text, start, end)
        }));
    }
}

fn push_out_of_scope_element_defs(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    tag_name: &str,
    fs: &OverlayFileSystem,
    out: &mut Vec<Value>,
) {
    let pot_dirs = compiler
        .get_template_type_checker()
        .get_potential_template_directives(
            component,
            GetPotentialAngularMetaOptions {
                include_external_module: true,
            },
        );
    for pd in pot_dirs {
        if selector_matches_element_tag(pd.selector.as_deref(), tag_name) {
            push_symbol_ref_location(&pd.r#ref, fs, out);
        }
    }
}

fn push_out_of_scope_binding_defs(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    tag_name: Option<&str>,
    binding_name: &str,
    is_input: bool,
    fs: &OverlayFileSystem,
    out: &mut Vec<Value>,
) {
    let pot_dirs = compiler
        .get_template_type_checker()
        .get_potential_template_directives(
            component,
            GetPotentialAngularMetaOptions {
                include_external_module: true,
            },
        );
    let prog = compiler.get_current_program();
    for pd in pot_dirs {
        if let Some(tn) = tag_name
            && !selector_matches_element_tag(pd.selector.as_deref(), tn)
            && !selector_matches_attribute(pd.selector.as_deref(), binding_name)
        {
            continue;
        }
        if let Some(sf) = prog.get_source_file(&pd.r#ref.file_path) {
            for cls in super::utils::collect_classes_in_sf(sf) {
                if cls.name == pd.r#ref.name
                    && let Some(meta) = compiler
                        .get_template_type_checker()
                        .get_directive_metadata(&cls)
                {
                    let cls_prop_name = if is_input {
                        meta.inputs
                            .get_by_binding_property_name(binding_name)
                            .and_then(|p| p.first())
                            .map(|p| p.class_property_name.as_str())
                    } else {
                        meta.outputs
                            .get_by_binding_property_name(binding_name)
                            .and_then(|p| p.first())
                            .map(|p| p.class_property_name.as_str())
                    };
                    if let Some(prop_name_str) = cls_prop_name {
                        let prop_sym_opt = with_program_checker(prog, Some(sf.file_name()), |checker| {
                            let cls_sym = checker.get_symbol_at_location_exported(cls.name_node)?;
                            let inst_ty = checker.get_declared_type_of_symbol(cls_sym);
                            checker.get_property_of_type_exported(inst_ty, prop_name_str)
                        });
                        if let Some(prop_sym) = prop_sym_opt {
                            push_ts_symbol_locations(compiler, prop_sym, fs, out);
                        }
                    }
                }
            }
        }
    }
}

fn is_dollar_event(node: &AstOrTemplateNode) -> bool {
    matches!(
        node,
        AstOrTemplateNode::Expression(AST::PropertyRead(p))
            if p.name == "$event" && matches!(p.receiver.as_ref(), AST::ImplicitReceiver(_))
    )
}

fn extract_pos(params: &Value) -> Option<(String, u32, u32)> {
    let uri = params.get("textDocument")?.get("uri")?.as_str()?;
    let abs = uri_to_fs_path(uri)?;
    let pos = params.get("position")?;
    let line = pos.get("line")?.as_u64()? as u32;
    let col = pos.get("character")?.as_u64()? as u32;
    Some((abs, line, col))
}
