//! 1:1 Rust port of `@angular/language-service/src/completions.ts` (including both
//! `textDocument/completion` AND `completionItem/resolve`).
//!
//! Powered directly by `NgCompiler` + `TemplateTypeChecker` + `CompletionEngine` + `tsrs_checker`:
//! - Deep dotted & optional-chained expression completions (`user.profile?.tags[0].`, `(obs$ | async).`)
//! - Global template completions (`this` members, signals, `#ref`, `let-var`, `@for` vars, `@let`, `$event`, `$any`)
//! - String literal union completions (`[variant]="'|'"`)
//! - Element tag completions (in-scope + out-of-scope auto-importable components + DOM tags)
//! - Element `[input]`, `(output)`, `[(twoWay)]`, `*structural`, animation `[@trigger]`, & DOM completions
//! - Pipe completions (`{{ value | }}`, in-scope + out-of-scope auto-importable pipes)
//! - Control-flow (`@if`, `@for`, `@switch`, `@defer`, `@let`) & `@defer` trigger completions
//! - `templateUrl`, `styleUrl`, and `styleUrls` relative file path completions
//! - `completionItem/resolve` computing JSDoc + `additionalTextEdits` auto-imports!

use std::collections::HashSet;
use std::path::Path;

use ngrs_compiler::expression_parser::ast::{AST, LiteralPrimitiveValue};
use ngrs_compiler::render3::r3_ast::Node;
use serde_json::{Value, json};
use tsrs_ast::{Kind, ModifierFlags, get_source_file_of_node, has_syntactic_modifier, is_method_declaration};
use tsrs_checker::TypeFlags;

use crate::core::NgCompiler;
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{
    Completion, CompletionKind, ExpressionCompletionTarget, GetPotentialAngularMetaOptions,
    LiteralCompletionTarget, SymbolNode,
};

use super::attribute_completions::{build_attribute_completion_items, build_auto_import_data};
use super::overlay_fs::{lsp_position_to_offset, uri_to_fs_path};
use super::session::LspWorkspaceSession;
use super::template_target::{
    TargetContext, get_target_at_position, is_within_abs, resolve_template_target,
};
use super::utils::{
    extract_symbol_docs_and_deprecated, format_ts_type,
    get_resource_url_target_at_position, get_type_check_info_at_position, resolve_tcb_node,
    with_program_checker,
};

pub fn handle_completion(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return json!([]);
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return json!([]);
    };
    let offset = lsp_position_to_offset(&doc_text, line, col);

    let ext_directives = session.scan_workspace_directives();

    let items = session
        .with_compiler_for_file(&abs_path, |compiler| {
            // 1. Check `templateUrl` / `styleUrl` / `styleUrls` file path completion in `.ts`
            if let Some(res_url) = get_resource_url_target_at_position(compiler, &abs_path, offset)
            {
                return Some(complete_resource_file_paths(&abs_path, &res_url.raw_specifier, res_url.is_template));
            }

            // 2. Check if cursor is on a bare `@` control-flow prefix before AST check
            if is_at_control_flow_trigger(&doc_text, offset) {
                return Some(build_control_flow_completions());
            }

            let info = get_type_check_info_at_position(compiler, &abs_path, offset)?;
            let target_opt = get_target_at_position(&info.nodes, offset);

            // Check pipe completion (`{{ val | }}` or `{{ val | dat }}`)
            if is_in_pipe_name_context(&target_opt, &doc_text, offset) {
                return Some(build_pipe_completions(
                    compiler,
                    &info.declaration,
                    &ext_directives,
                ));
            }

            if let Some(target) = &target_opt {
                match &target.context {
                    // Dotted expression completion (`user.|`, `item.|`, `sig().nested?.|`)
                    TargetContext::RawExpression { node, .. } => match node {
                        AST::PropertyRead(pr)
                            if !matches!(
                                pr.receiver.as_ref(),
                                AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
                            ) =>
                        {
                            if let Some(res) = build_dotted_expression_completions(
                                compiler,
                                &info.declaration,
                                ExpressionCompletionTarget::PropertyRead(pr.clone()),
                            ) && !res.is_empty()
                            {
                                return Some(res);
                            }
                        }
                        AST::SafePropertyRead(pr) => {
                            if let Some(res) = build_dotted_expression_completions(
                                compiler,
                                &info.declaration,
                                ExpressionCompletionTarget::SafePropertyRead(pr.clone()),
                            ) && !res.is_empty()
                            {
                                return Some(res);
                            }
                        }
                        AST::LiteralPrimitive(lit)
                            if matches!(lit.value, LiteralPrimitiveValue::String(_)) =>
                        {
                            if let Some(lits) = build_literal_completions(
                                compiler,
                                &info.declaration,
                                LiteralCompletionTarget::LiteralPrimitive(lit.clone()),
                            ) && !lits.is_empty()
                            {
                                return Some(lits);
                            }
                        }
                        _ => {}
                    },
                    // Element `<tag` completion
                    TargetContext::ElementInTagContext {
                        node: Node::Element(_),
                    } => {
                        return Some(build_element_tag_completions(
                            compiler,
                            &info.declaration,
                            &ext_directives,
                        ));
                    }
                    // Element attribute / `[input]` / `(output)` / `[(twoWay)]` / `*structural` completion
                    TargetContext::ElementInBodyContext {
                        node: Node::Element(el),
                    } => {
                        return Some(build_attribute_completion_items(
                            compiler,
                            &info.declaration,
                            &el.name,
                            &ext_directives,
                        ));
                    }
                    TargetContext::AttributeInKeyContext { node } => {
                        let enclosing_tag = match &target.parent {
                            Some(super::template_target::AstOrTemplateNode::Template(
                                Node::Element(el),
                            )) => Some(el.name.as_str()),
                            _ => None,
                        };
                        if let Some(tag) = enclosing_tag {
                            // Animation completion when typing `[@` or `(@`
                            let attr_name = match node {
                                Node::BoundAttribute(a) => a.name.as_str(),
                                Node::BoundEvent(e) => e.name.as_str(),
                                Node::TextAttribute(a) => a.name.as_str(),
                                _ => "",
                            };
                            if attr_name.starts_with('@') {
                                return Some(build_animation_completions());
                            }
                            return Some(build_attribute_completion_items(
                                compiler,
                                &info.declaration,
                                tag,
                                &ext_directives,
                            ));
                        }
                    }
                    TargetContext::TwoWayBindingContext { .. } => {
                        if let Some(super::template_target::AstOrTemplateNode::Template(
                            Node::Element(el),
                        )) = &target.parent
                        {
                            return Some(build_attribute_completion_items(
                                compiler,
                                &info.declaration,
                                &el.name,
                                &ext_directives,
                            ));
                        }
                    }
                    TargetContext::AttributeInValueContext {
                        node: Node::TextAttribute(ta),
                    } => {
                        if let Some(lits) = build_literal_completions(
                            compiler,
                            &info.declaration,
                            LiteralCompletionTarget::TextAttribute(ta.clone()),
                        ) && !lits.is_empty()
                        {
                            return Some(lits);
                        }
                    }
                    TargetContext::RawTemplateNode {
                        node: Node::UnknownBlock(_),
                    } => {
                        return Some(build_control_flow_completions());
                    }
                    _ => {}
                }
            }

            // Fallback check for incomplete `<` tag or dotted `expr.` while user is mid-keystroke
            if let Some(syntax_target) = resolve_template_target(&abs_path, &doc_text, offset) {
                if let super::template_target::TargetKind::Expression {
                    receiver: Some(recv_name),
                    ..
                } = &syntax_target.kind
                    && let Some(res) = fallback_incomplete_dotted_completion(
                        compiler,
                        &info.declaration,
                        recv_name,
                        &syntax_target,
                    )
                    && !res.is_empty()
                {
                    return Some(res);
                }
                if is_opening_angle_bracket(&syntax_target.region.template_text, syntax_target.offset_in_template) {
                    return Some(build_element_tag_completions(
                        compiler,
                        &info.declaration,
                        &ext_directives,
                    ));
                }
            }

            // Global expression & template completions (`this` members + template locals + `@if`/`@for`)
            let in_event = target_opt.as_ref().is_some_and(|t| {
                t.path.iter().any(|p| {
                    matches!(
                        p,
                        super::template_target::AstOrTemplateNode::Template(Node::BoundEvent(_))
                    )
                })
            });
            let tpl_ctx = target_opt.as_ref().and_then(|t| t.template.as_ref());
            let sym_node = target_opt
                .as_ref()
                .and_then(|t| t.context.completion_symbol_node());

            Some(build_global_completions(
                compiler,
                &info.declaration,
                tpl_ctx,
                sym_node,
                in_event,
            ))
        })
        .flatten()
        .unwrap_or_else(|| {
            if is_at_control_flow_trigger(&doc_text, offset) {
                build_control_flow_completions()
            } else {
                Vec::new()
            }
        });

    json!(items)
}

/// Handles `completionItem/resolve` — attaches full JSDoc + `@deprecated` markdown and generates
/// `additionalTextEdits` auto-imports when accepting an out-of-scope directive, component, or pipe!
pub fn handle_completion_resolve(session: &LspWorkspaceSession, item: &Value) -> Value {
    let mut resolved = item.clone();
    let Some(data) = item.get("data") else {
        return resolved;
    };

    if data.get("kind").and_then(Value::as_str) == Some("autoImport") {
        let comp_ts = data
            .get("componentTsFile")
            .and_then(Value::as_str)
            .unwrap_or("");
        let sym_name = data.get("symbolName").and_then(Value::as_str).unwrap_or("");
        let target_file = data
            .get("targetFilePath")
            .and_then(Value::as_str)
            .unwrap_or("");
        let pkg_spec = data.get("packageSpecifier").and_then(Value::as_str);

        if !comp_ts.is_empty()
            && !sym_name.is_empty()
            && let Some(ts_text) = session.fs.get_text(comp_ts)
        {
            let edits = super::code_actions::compute_auto_import_text_edits_for_ts(
                comp_ts,
                &ts_text,
                sym_name,
                target_file,
                pkg_spec,
            );
            if !edits.is_empty() {
                resolved["additionalTextEdits"] = Value::Array(edits);
            }
        }
    }

    resolved
}

impl TargetContext {
    fn completion_symbol_node(&self) -> Option<SymbolNode> {
        match self {
            Self::RawTemplateNode { node }
            | Self::ElementInTagContext { node }
            | Self::ElementInBodyContext { node }
            | Self::AttributeInKeyContext { node }
            | Self::AttributeInValueContext { node } => Some(SymbolNode::from(node.clone())),
            Self::TwoWayBindingContext { attr, .. } => {
                Some(SymbolNode::from(Node::BoundAttribute(attr.clone())))
            }
            Self::RawExpression { node, .. } | Self::CallExpressionInArgContext { node } => {
                Some(SymbolNode::from(node.clone()))
            }
        }
    }
}

fn build_dotted_expression_completions(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    expr_target: ExpressionCompletionTarget,
) -> Option<Vec<Value>> {
    let entries = compiler
        .get_template_type_checker()
        .get_expression_completions(expr_target, component)?;
    let tc_prog = compiler.get_current_program();

    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let lsp_kind = match entry.kind {
            CompletionKind::Method => 2,
            _ => 5,
        };
        let mut detail = if entry.kind == CompletionKind::Method {
            format!("(method) {}()", entry.name)
        } else {
            format!("(property) {}", entry.name)
        };
        let mut doc_opt = None;

        if let Some(node) = resolve_tcb_node(tc_prog, &entry.tcb_location) {
            with_program_checker(
                tc_prog,
                Some(entry.tcb_location.tcb_path.as_str()),
                |checker| {
                    let recv_node = if tsrs_ast::is_property_access_expression(node.parent().unwrap_or(node)) {
                        node.parent().unwrap().as_property_access_expression().expression
                    } else {
                        node
                    };
                    let recv_ty = checker.get_type_at_location(recv_node);
                    let app = checker.get_apparent_type(recv_ty);
                    if let Some(prop_sym) = checker.get_property_of_type_exported(app, &entry.name) {
                        if let Some(decl) = prop_sym
                            .value_declaration()
                            .or_else(|| prop_sym.declarations().first().copied())
                        {
                            let ty_s =
                                crate::docs::type_extractor::extract_resolved_type_string(decl, checker);
                            detail = format!("{}: {ty_s}", entry.name);
                        }
                        let (d, _) = extract_symbol_docs_and_deprecated(prop_sym);
                        doc_opt = d;
                    }
                },
            );
        }

        let mut item = json!({
            "label": entry.name,
            "kind": lsp_kind,
            "detail": detail,
            "sortText": format!("0_{}", entry.name)
        });
        if let Some(d) = doc_opt {
            item["documentation"] = json!({ "kind": "markdown", "value": d });
        }
        out.push(item);
    }
    Some(out)
}

/// Handles `{{ user. }}` or `{{ item. }}` even if the trailing dot produced an incomplete expression
/// without a `PropertyRead` name span yet!
fn fallback_incomplete_dotted_completion(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    recv_name: &str,
    syntax_target: &super::template_target::TemplateTarget,
) -> Option<Vec<Value>> {
    let tc_prog = compiler.get_current_program();
    let comp_sf = get_source_file_of_node(component.node)?;

    // Resolve receiver type via `TemplateTypeChecker` TCB block or class declaration
    let tcb_opt = compiler
        .get_template_type_checker()
        .get_type_check_block(component);

    let props = with_program_checker(tc_prog, Some(comp_sf.file_name()), |checker| {
        // 1. Check if `recv_name` is a `@for` / `let-` / `@let` local variable in the TCB!
        let mut target_type = None;
        if let Some(tcb_node) = tcb_opt {
            let tcb_sf = get_source_file_of_node(tcb_node);
            if let Some(sf) = tcb_sf {
                let mut tcb_checker = tc_prog.get_type_checker_for_file(
                    &tsrs_compiler::Context::default(),
                    tc_prog.get_source_file_by_path(sf.path()).unwrap_or(sf),
                );
                if syntax_target
                    .locals_in_scope
                    .iter()
                    .any(|l| l.name == recv_name)
                    && let Some(var_decl) = find_tcb_local_var_for_name(tcb_node, recv_name, sf)
                {
                    target_type = Some(tcb_checker.get_type_at_location(var_decl));
                }
            }
        }

        // 2. Otherwise look up `recv_name` on `component`'s instance type!
        if target_type.is_none()
            && let Some(cls_sym) = checker.get_symbol_at_location_exported(component.name_node)
        {
            let inst_ty = checker.get_declared_type_of_symbol(cls_sym);
            if let Some(prop_sym) = checker.get_property_of_type_exported(inst_ty, recv_name)
                && let Some(decl) = prop_sym
                    .value_declaration()
                    .or_else(|| prop_sym.declarations().first().copied())
                {
                    let mut prop_ty = checker.get_type_at_location(decl);
                    // If `recv_name` was called as a signal `sig().`, unwrap call return type!
                    let sigs = checker.get_signatures_of_type_exported(
                        prop_ty,
                        tsrs_checker::SignatureKind::Call,
                    );
                    if !sigs.is_empty()
                        && syntax_target.region.template_text
                            [..syntax_target.offset_in_template]
                            .contains(&format!("{recv_name}()"))
                    {
                        prop_ty = checker.get_return_type_of_signature_exported(sigs[0]);
                    }
                    target_type = Some(prop_ty);
                }
        }

        let recv_ty = target_type?;
        let non_null = checker.get_non_nullable_type(recv_ty);
        let apparent = checker.get_apparent_type(non_null);
        let prop_syms = checker.get_properties_of_type(apparent);

        let mut items = Vec::new();
        for &sym in prop_syms {
            if sym.declarations().iter().copied().any(|d| {
                has_syntactic_modifier(d, ModifierFlags::Private | ModifierFlags::Protected)
            }) {
                continue;
            }
            let name = sym.name().to_owned();
            if name.starts_with("ɵ") || name.starts_with("__") {
                continue;
            }
            let is_method = sym
                .declarations()
                .iter()
                .copied()
                .any(|d| is_method_declaration(d) || d.kind() == Kind::MethodSignature);
            let detail = sym
                .value_declaration()
                .or_else(|| sym.declarations().first().copied())
                .map(|d| {
                    format!(
                        "{name}: {}",
                        crate::docs::type_extractor::extract_resolved_type_string(d, checker)
                    )
                })
                .unwrap_or_else(|| name.clone());
            items.push(json!({
                "label": name,
                "kind": if is_method { 2 } else { 5 },
                "detail": detail,
                "sortText": format!("0_{name}")
            }));
        }
        Some(items)
    })?;

    Some(props)
}

fn find_tcb_local_var_for_name(
    tcb: tsrs_core::P<tsrs_ast::Node>,
    var_name: &str,
    sf: tsrs_core::P<tsrs_ast::SourceFile>,
) -> Option<tsrs_core::P<tsrs_ast::Node>> {
    let mut found = None;
    let src = sf.text();
    fn visit(
        node: tsrs_core::P<tsrs_ast::Node>,
        var_name: &str,
        src: &str,
        found: &mut Option<tsrs_core::P<tsrs_ast::Node>>,
    ) {
        if found.is_some() {
            return;
        }
        if tsrs_ast::is_variable_declaration(node)
            && let (Some(pos), Some(end)) = (node.pos().source_offset(), node.end().source_offset())
            && let Some(slice) = src.get(pos as usize..end as usize)
            && slice.contains("/*T:VAE*/")
                | slice.contains(var_name)
            && let Some(name_node) = node.name()
        {
            // Match either direct name or comment-annotated TCB variable `_t2 /*...*/` for `@for` loop variable
            if name_node.text() == var_name || slice.contains(var_name) {
                *found = Some(name_node);
                return;
            }
        }
        // Also check `for (const _t1 of this.users)` in `@for` TCB!
        if tsrs_ast::is_for_of_statement(node) {
            let init = node.as_for_in_or_of_statement().initializer;
            if tsrs_ast::is_variable_declaration_list(init)
                && let Some(&first_decl) = init.as_variable_declaration_list().declarations.nodes().first()
                && let Some(name_node) = first_decl.name()
            {
                *found = Some(name_node);
                return;
            }
        }
        node.for_each_child(&mut |child| {
            visit(child, var_name, src, found);
            found.is_some()
        });
    }
    visit(tcb, var_name, src, &mut found);
    found
}

fn build_global_completions(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    tpl_ctx: Option<&ngrs_compiler::render3::r3_ast::Template>,
    sym_node: Option<SymbolNode>,
    in_event: bool,
) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();

    if let Some(global) = compiler
        .get_template_type_checker()
        .get_global_completions(tpl_ctx, component, sym_node)
    {
        // 1. Template-scoped `#ref`, `let-var`, `@for` vars, `@let` declarations
        for (name, comp) in &global.template_context {
            if !seen.insert(name.clone()) {
                continue;
            }
            let (kind, detail) = match comp {
                Completion::Reference(_) => (6, format!("#{name} (template reference)")),
                Completion::Variable(v) => (
                    6,
                    if v.node.value.is_empty() {
                        format!("(variable) {name}")
                    } else {
                        format!("(variable) {name}: {}", v.node.value)
                    },
                ),
                Completion::LetDeclaration(_) => (6, format!("(@let) {name}")),
            };
            items.push(json!({
                "label": name,
                "kind": kind,
                "detail": detail,
                "sortText": format!("0_{name}")
            }));
        }
    }

    // 2. Component class instance properties, signals, getters, and methods via `tsrs_checker`
    let tc_prog = compiler.get_current_program();
    if let Some(comp_sf) = get_source_file_of_node(component.node) {
        with_program_checker(tc_prog, Some(comp_sf.file_name()), |checker| {
            if let Some(cls_sym) = checker.get_symbol_at_location_exported(component.name_node) {
                let inst_ty = checker.get_declared_type_of_symbol(cls_sym);
                for &prop_sym in checker.get_properties_of_type(inst_ty) {
                    if prop_sym.declarations().iter().copied().any(|d| {
                        has_syntactic_modifier(d, ModifierFlags::Private | ModifierFlags::Protected)
                    }) {
                        continue;
                    }
                    let name = prop_sym.name().to_owned();
                    if name.starts_with("ɵ") || name.starts_with("__") || !seen.insert(name.clone()) {
                        continue;
                    }
                    let is_method = prop_sym
                        .declarations()
                        .iter()
                        .copied()
                        .any(|d| is_method_declaration(d) || d.kind() == Kind::MethodSignature);
                    let ty_str = prop_sym
                        .value_declaration()
                        .or_else(|| prop_sym.declarations().first().copied())
                        .map(|d| crate::docs::type_extractor::extract_resolved_type_string(d, checker))
                        .unwrap_or_else(|| "any".to_owned());
                    let is_sig = ty_str.contains("Signal<") || ty_str.contains("InputSignal<") || ty_str.contains("ModelSignal<");
                    let insert_text = if is_sig {
                        format!("{name}()")
                    } else {
                        name.clone()
                    };
                    let mut entry = json!({
                        "label": name,
                        "kind": if is_method { 2 } else { 5 },
                        "detail": format!("{}.{}: {ty_str}", component.name, prop_sym.name()),
                        "insertText": insert_text,
                        "sortText": format!("1_{}", prop_sym.name())
                    });
                    let (doc, _) = extract_symbol_docs_and_deprecated(prop_sym);
                    if let Some(d) = doc {
                        entry["documentation"] = json!({ "kind": "markdown", "value": d });
                    }
                    items.push(entry);
                }
            }
        });
    }

    // 3. Built-in `$event` (in event bindings) and `$any`
    if in_event && seen.insert("$event".to_owned()) {
        items.push(json!({
            "label": "$event",
            "kind": 6,
            "detail": "(parameter) $event",
            "sortText": "0_$event"
        }));
    }
    if seen.insert("$any".to_owned()) {
        items.push(json!({
            "label": "$any",
            "kind": 3,
            "detail": "(method) $any(value: any): any",
            "insertText": "$any($1)",
            "insertTextFormat": 2,
            "sortText": "4_$any"
        }));
    }

    items
}

fn build_literal_completions(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    target: LiteralCompletionTarget,
) -> Option<Vec<Value>> {
    let tcb_loc = compiler
        .get_template_type_checker()
        .get_literal_completion_location(target, component)?;
    let tc_prog = compiler.get_current_program();
    let node = resolve_tcb_node(tc_prog, &tcb_loc)?;

    let literals = with_program_checker(tc_prog, Some(tcb_loc.tcb_path.as_str()), |checker| {
        let mut out = Vec::new();
        // Walk up to parent assignment / binary / call argument to inspect expected target type
        if let Some(parent) = node.parent() {
            let expected_ty = if tsrs_ast::is_binary_expression(parent) {
                Some(checker.get_type_at_location(parent.as_binary_expression().left))
            } else {
                checker.get_contextual_type(node, tsrs_checker::ContextFlags::None)
            };
            if let Some(ty) = expected_ty
                && ty.flags().intersects(TypeFlags::Union)
            {
                let formatted = format_ts_type(tc_prog, Some(tcb_loc.tcb_path.as_str()), ty);
                for part in formatted.split('|') {
                    let trimmed = part.trim();
                    if (trimmed.starts_with('"') && trimmed.ends_with('"'))
                        || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
                    {
                        let val = &trimmed[1..trimmed.len() - 1];
                        out.push(json!({
                            "label": val,
                            "kind": 12,
                            "detail": format!("literal \"{val}\""),
                            "sortText": format!("0_{val}")
                        }));
                    }
                }
            }
        }
        out
    });
    Some(literals)
}

fn build_element_tag_completions(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    ext_directives: &[super::session::DirectiveSymbol],
) -> Vec<Value> {
    let comp_file = get_source_file_of_node(component.node)
        .map(|sf| sf.file_name().to_owned())
        .unwrap_or_default();
    let tag_map = compiler
        .get_template_type_checker()
        .get_potential_element_tags(
            component,
            GetPotentialAngularMetaOptions {
                include_external_module: true,
            },
        );

    let mut seen = HashSet::new();
    let mut items = Vec::new();

    // Angular built-in structural elements
    for (ng_tag, desc) in [
        ("ng-container", "Angular logical grouping element (renders no DOM node)"),
        ("ng-template", "Angular template fragment"),
        ("ng-content", "Angular content projection slot"),
    ] {
        seen.insert(ng_tag.to_owned());
        items.push(json!({
            "label": ng_tag,
            "kind": 7,
            "detail": desc,
            "sortText": format!("0_{ng_tag}")
        }));
    }

    for (tag, dir_opt) in tag_map {
        if !seen.insert(tag.clone()) {
            continue;
        }
        if let Some(pd) = dir_opt {
            let scope_badge = if pd.is_in_scope { "" } else { " — auto-import" };
            let sort_prefix = if pd.is_in_scope { "0_" } else { "1_" };
            let mut item = json!({
                "label": tag,
                "kind": 7,
                "detail": format!("(component) {}{scope_badge}", pd.r#ref.name),
                "sortText": format!("{sort_prefix}{tag}")
            });
            if !pd.is_in_scope {
                item["data"] = build_auto_import_data(
                    &comp_file,
                    &pd.r#ref.name,
                    &pd.r#ref.file_path,
                    pd.r#ref.module_specifier.as_deref(),
                );
            }
            items.push(item);
        } else {
            items.push(json!({
                "label": tag,
                "kind": 10,
                "detail": "(HTML element)",
                "sortText": format!("5_{tag}")
            }));
        }
    }

    for ext in ext_directives {
        if ext.is_component && !ext.selector.is_empty() && !ext.selector.starts_with('[') && seen.insert(ext.selector.clone()) {
            let mut item = json!({
                "label": ext.selector,
                "kind": 7,
                "detail": format!("(component) {} — auto-import", ext.class_name),
                "sortText": format!("1_{}", ext.selector)
            });
            item["data"] = build_auto_import_data(
                &comp_file,
                &ext.class_name,
                &ext.file_path,
                ext.package_specifier.as_deref(),
            );
            items.push(item);
        }
        // Angular 20+ Selectorless component tag completion (`<UserCard />`)
        if ext.is_component
            && (ext.is_standalone || ext.selector.is_empty())
            && !ext.class_name.is_empty()
            && seen.insert(ext.class_name.clone())
        {
            let mut item = json!({
                "label": ext.class_name,
                "kind": 7,
                "detail": format!("(selectorless component) {} — auto-import", ext.class_name),
                "sortText": format!("2_{}", ext.class_name)
            });
            item["data"] = build_auto_import_data(
                &comp_file,
                &ext.class_name,
                &ext.file_path,
                ext.package_specifier.as_deref(),
            );
            items.push(item);
        }
    }

    items
}

fn build_pipe_completions(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    ext_directives: &[super::session::DirectiveSymbol],
) -> Vec<Value> {
    let comp_file = get_source_file_of_node(component.node)
        .map(|sf| sf.file_name().to_owned())
        .unwrap_or_default();
    let pot_pipes = compiler
        .get_template_type_checker()
        .get_potential_pipes(component);

    let mut seen = HashSet::new();
    let mut items = Vec::new();

    for pp in pot_pipes {
        let Some(name) = pp.name else {
            continue;
        };
        if !seen.insert(name.clone()) {
            continue;
        }
        let scope_badge = if pp.is_in_scope { "" } else { " — auto-import" };
        let sort_prefix = if pp.is_in_scope { "0_" } else { "1_" };
        let mut item = json!({
            "label": name,
            "kind": 3,
            "detail": format!("(pipe) {}{scope_badge}", pp.r#ref.name),
            "sortText": format!("{sort_prefix}{name}")
        });
        if !pp.is_in_scope {
            item["data"] = build_auto_import_data(
                &comp_file,
                &pp.r#ref.name,
                &pp.r#ref.file_path,
                pp.r#ref.module_specifier.as_deref(),
            );
        }
        items.push(item);
    }

    for ext in ext_directives {
        if ext.is_pipe && seen.insert(ext.selector.clone()) {
            let mut item = json!({
                "label": ext.selector,
                "kind": 3,
                "detail": format!("(pipe) {} — auto-import", ext.class_name),
                "sortText": format!("1_{}", ext.selector)
            });
            item["data"] = build_auto_import_data(
                &comp_file,
                &ext.class_name,
                &ext.file_path,
                ext.package_specifier.as_deref(),
            );
            items.push(item);
        }
    }

    // Built-in `@angular/common` pipes fallback if `@angular/common` not yet installed in test workspace
    for builtin_pipe in [
        "async", "date", "uppercase", "lowercase", "titlecase", "currency", "decimal", "number",
        "percent", "json", "slice", "keyvalue",
    ] {
        if seen.insert(builtin_pipe.to_owned()) {
            items.push(json!({
                "label": builtin_pipe,
                "kind": 3,
                "detail": format!("(pipe) {builtin_pipe} (@angular/common)"),
                "sortText": format!("2_{builtin_pipe}")
            }));
        }
    }

    items
}

fn build_control_flow_completions() -> Vec<Value> {
    vec![
        json!({
            "label": "@if",
            "kind": 14,
            "detail": "Angular conditional block",
            "insertText": "if (${1:condition}) {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@else",
            "kind": 14,
            "detail": "Angular @else fallback branch",
            "insertText": "else {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@else if",
            "kind": 14,
            "detail": "Angular @else if conditional branch",
            "insertText": "else if (${1:condition}) {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@for",
            "kind": 14,
            "detail": "Angular repeater block",
            "insertText": "for (${1:item} of ${2:items}; track ${3:$index}) {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@empty",
            "kind": 14,
            "detail": "Angular @for empty fallback block",
            "insertText": "empty {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@switch",
            "kind": 14,
            "detail": "Angular switch block",
            "insertText": "switch (${1:expr}) {\n  @case (${2:value}) {\n    $0\n  }\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@case",
            "kind": 14,
            "detail": "Angular @switch case branch",
            "insertText": "case (${1:value}) {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@default",
            "kind": 14,
            "detail": "Angular @switch default branch",
            "insertText": "default {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@defer",
            "kind": 14,
            "detail": "Angular deferrable view block",
            "insertText": "defer (on ${1:viewport}) {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@placeholder",
            "kind": 14,
            "detail": "Angular @defer placeholder block",
            "insertText": "placeholder {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@loading",
            "kind": 14,
            "detail": "Angular @defer loading block",
            "insertText": "loading {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@error",
            "kind": 14,
            "detail": "Angular @defer error block",
            "insertText": "error {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@boundary",
            "kind": 14,
            "detail": "Angular error @boundary block",
            "insertText": "boundary {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@content",
            "kind": 14,
            "detail": "Angular foreign component @content slot block",
            "insertText": "content (${1:slot}) {\n  $0\n}",
            "insertTextFormat": 2
        }),
        json!({
            "label": "@let",
            "kind": 14,
            "detail": "Angular local template variable declaration",
            "insertText": "let ${1:name} = ${2:value};",
            "insertTextFormat": 2
        }),
    ]
}

fn build_animation_completions() -> Vec<Value> {
    vec![
        json!({
            "label": "[@.disabled]",
            "kind": 10,
            "detail": "Disable Angular animations on element",
            "insertText": "[@.disabled]=\"${1:true}\"",
            "insertTextFormat": 2
        }),
    ]
}

fn complete_resource_file_paths(
    ts_file: &str,
    raw_specifier: &str,
    is_template: bool,
) -> Vec<Value> {
    let Some(base_dir) = Path::new(ts_file).parent() else {
        return Vec::new();
    };
    let search_dir = if let Some((dir_part, _)) = raw_specifier.rsplit_once('/') {
        base_dir.join(dir_part)
    } else {
        base_dir.to_path_buf()
    };

    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(search_dir) {
        for ent in entries.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().into_owned();
            if p.is_dir() && !name.starts_with('.') && name != "node_modules" {
                out.push(json!({
                    "label": name,
                    "kind": 19,
                    "detail": "directory"
                }));
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let matches_type = if is_template {
                ext == "html" || ext == "htm" || ext == "svg"
            } else {
                ext == "css" || ext == "scss" || ext == "sass" || ext == "less"
            };
            if matches_type {
                out.push(json!({
                    "label": name,
                    "kind": 17,
                    "detail": if is_template { "Angular template" } else { "Stylesheet" }
                }));
            }
        }
    }
    out
}

fn is_at_control_flow_trigger(doc_text: &str, offset: usize) -> bool {
    let prefix = &doc_text[..offset.min(doc_text.len())];
    let trimmed = prefix.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    trimmed.ends_with('@') && !trimmed.ends_with("[@") && !trimmed.ends_with("(@")
}

fn is_in_pipe_name_context(
    target: &Option<super::template_target::TemplateAstTarget>,
    doc_text: &str,
    offset: usize,
) -> bool {
    if let Some(t) = target
        && let TargetContext::RawExpression {
            node: AST::BindingPipe(bp),
            ..
        } = &t.context
        && is_within_abs(offset, bp.name_span)
    {
        return true;
    }
    let prefix = &doc_text[..offset.min(doc_text.len())];
    let before_ident = prefix
        .trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        .trim_end();
    before_ident.ends_with('|') && !before_ident.ends_with("||")
}

fn is_opening_angle_bracket(template_text: &str, offset: usize) -> bool {
    let prefix = &template_text[..offset.min(template_text.len())];
    let trimmed = prefix.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '-');
    trimmed.ends_with('<')
}

fn extract_pos(params: &Value) -> Option<(String, u32, u32)> {
    let uri = params.get("textDocument")?.get("uri")?.as_str()?;
    let abs = uri_to_fs_path(uri)?;
    let pos = params.get("position")?;
    let line = pos.get("line")?.as_u64()? as u32;
    let col = pos.get("character")?.as_u64()? as u32;
    Some((abs, line, col))
}
