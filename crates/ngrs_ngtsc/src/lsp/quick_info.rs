//! 1:1 Rust port of `@angular/language-service/src/quick_info.ts` and `quick_info_built_ins.ts`.
//!
//! Resolves hover information (`textDocument/hover`) via `TemplateTypeChecker::get_symbol_of_node`,
//! `tsrs_checker` type & signature formatting, JSDoc + `@deprecated` extraction, built-in Angular
//! block/trigger documentation (`@if`, `@else`, `@for`, `track`, `@empty`, `@switch`, `@case`,
//! `@default`, `@defer`, `@placeholder`, `@loading`, `@error`, `@let`, `$any`, `<ng-template>`),
//! and out-of-scope directive fallback.

use ngrs_compiler::directive_matching::CssSelector;
use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::{self as t, Node};
use serde_json::{Value, json};
use tsrs_ast::{get_source_file_of_node, is_method_declaration, Kind};

use crate::core::NgCompiler;
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{
    GetPotentialAngularMetaOptions, Symbol, SymbolNode, TcbLocation,
};
use crate::typecheck::is_signal_reference;

use super::overlay_fs::{lsp_position_to_offset, span_to_lsp_range, uri_to_fs_path};
use super::session::LspWorkspaceSession;
use super::template_target::{
    AstOrTemplateNode, TargetContext, get_target_at_position, is_within_parse_span,
};
use super::utils::{
    extract_symbol_docs_and_deprecated, format_ts_type, get_call_signatures_of_type,
    get_resource_url_target_at_position, get_type_check_info_at_position, resolve_tcb_node,
    with_program_checker,
};

pub fn handle_hover(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return Value::Null;
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return Value::Null;
    };
    let offset = lsp_position_to_offset(&doc_text, line, col);

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            // 1. Check `templateUrl` / `styleUrl` / `styleUrls` hover inside `@Component`
            if let Some(res_url) = get_resource_url_target_at_position(compiler, &abs_path, offset)
            {
                let label = if res_url.is_template {
                    "templateUrl"
                } else {
                    "styleUrl"
                };
                let target_disp = res_url
                    .resolved_path
                    .as_deref()
                    .unwrap_or(&res_url.raw_specifier);
                let md = format!("```ts\n({label}) \"{target_disp}\"\n```");
                return Some(json!({
                    "contents": { "kind": "markdown", "value": md },
                    "range": span_to_lsp_range(&doc_text, res_url.literal_start, res_url.literal_end)
                }));
            }

            // 2. Resolve active template or host-binding AST via `NgCompiler`
            let info = get_type_check_info_at_position(compiler, &abs_path, offset)?;
            let target = get_target_at_position(&info.nodes, offset)?;

            // 3. Built-in block & `@defer` trigger documentation (`quick_info_built_ins.ts`)
            if let Some(builtin) = try_builtin_quick_info(&target.context, offset, &doc_text) {
                return Some(builtin);
            }

            let primary = target.context.primary_node();
            let (span_start, span_end) = primary.key_or_name_span();

            // 4. Built-in `$any(...)` & `$safeNavigationMigration(...)`
            if let Some(dollar_hover) =
                try_dollar_builtin_hover(&primary, target.parent.as_ref(), &doc_text)
            {
                return Some(dollar_hover);
            }

            // 5. Query `TemplateTypeChecker::get_symbol_of_node`
            if let Some(md) =
                build_symbol_hover_markdown(compiler, &info.declaration, &primary, &target.context)
            {
                return Some(json!({
                    "contents": { "kind": "markdown", "value": md },
                    "range": span_to_lsp_range(&doc_text, span_start, span_end)
                }));
            }

            None
        })
        .flatten()
        .unwrap_or(Value::Null)
}

fn build_symbol_hover_markdown(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    primary: &AstOrTemplateNode,
    context: &TargetContext,
) -> Option<String> {
    let sym_node = match primary {
        AstOrTemplateNode::Template(n) => SymbolNode::from(n.clone()),
        AstOrTemplateNode::Expression(e) => SymbolNode::from(e.clone()),
    };

    let symbol_opt = compiler
        .get_template_type_checker()
        .get_symbol_of_node(sym_node, component);

    if let Some(symbol) = symbol_opt {
        match &symbol {
            Symbol::InputBinding(inp) => {
                if let Some(binding) = inp.bindings.first() {
                    let owner_name = match &binding.target {
                        crate::typecheck::api::BindingTargetSymbol::Directive(d) => {
                            Some(d.r#ref.name.clone())
                        }
                        _ => None,
                    };
                    return format_binding_hover(compiler, binding, "property", owner_name.as_deref());
                }
            }
            Symbol::OutputBinding(out) => {
                if let Some(binding) = out.bindings.first() {
                    let owner_name = match &binding.target {
                        crate::typecheck::api::BindingTargetSymbol::Directive(d) => {
                            Some(d.r#ref.name.clone())
                        }
                        _ => None,
                    };
                    return format_binding_hover(compiler, binding, "event", owner_name.as_deref());
                }
            }
            Symbol::Template(_) => {
                return Some(
                    "```ts\n(template) ng-template\n```\n---\nThe `<ng-template>` is an Angular element for rendering HTML. It is never displayed directly."
                        .to_owned(),
                );
            }
            Symbol::Element(el_sym) => {
                // Match element tag against directive selectors on the element first
                for dir in &el_sym.directives {
                    if selector_matches_element_tag(dir.selector.as_deref(), &el_sym.template_node.name) {
                        return format_directive_symbol_hover(compiler, dir);
                    }
                }
                // If out-of-scope (e.g. missing from `imports: []`), check potential workspace directives!
                if let Some(out_of_scope_md) =
                    fallback_out_of_scope_element_hover(compiler, component, &el_sym.template_node.name)
                {
                    return Some(out_of_scope_md);
                }
                let tc_prog = compiler.get_current_program();
                let ty_str = compiler
                    .get_template_type_checker()
                    .get_type_of_symbol(&symbol)
                    .map(|ty| format_ts_type(tc_prog, Some(el_sym.tcb_location.tcb_path.as_str()), ty))
                    .unwrap_or_else(|| "HTMLElement".to_owned());
                return Some(format!(
                    "```ts\n(element) {}: {}\n```",
                    el_sym.template_node.name, ty_str
                ));
            }
            Symbol::DomBinding(dom_sym) => {
                // Check if an in-scope attribute directive matches
                let attr_name = match primary {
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
                            return format_directive_symbol_hover(compiler, dir);
                        }
                    }
                    // Out-of-scope component/directive `[input]` fallback (e.g. when `NG8001` is active!)
                    if let crate::typecheck::api::DomBindingHostSymbol::Element(host_el) = &dom_sym.host
                        && let Some(md) = fallback_out_of_scope_input_hover(
                            compiler,
                            component,
                            &host_el.template_node.name,
                            name,
                        )
                    {
                        return Some(md);
                    }
                }
                return None;
            }
            Symbol::Variable(var_sym) => {
                let tc_prog = compiler.get_current_program();
                let ty_str = compiler
                    .get_template_type_checker()
                    .get_type_of_symbol(&symbol)
                    .map(|ty| {
                        format_ts_type(
                            tc_prog,
                            Some(var_sym.local_var_location.tcb_path.as_str()),
                            ty,
                        )
                    })
                    .unwrap_or_else(|| "any".to_owned());
                return Some(format!(
                    "```ts\n(variable) {}: {}\n```",
                    var_sym.declaration.name, ty_str
                ));
            }
            Symbol::LetDeclaration(let_sym) => {
                let tc_prog = compiler.get_current_program();
                let ty_str = compiler
                    .get_template_type_checker()
                    .get_type_of_symbol(&symbol)
                    .map(|ty| {
                        format_ts_type(
                            tc_prog,
                            Some(let_sym.local_var_location.tcb_path.as_str()),
                            ty,
                        )
                    })
                    .unwrap_or_else(|| "any".to_owned());
                return Some(format!(
                    "```ts\n(@let) {}: {}\n```",
                    let_sym.declaration.name, ty_str
                ));
            }
            Symbol::Reference(ref_sym) => {
                let tc_prog = compiler.get_current_program();
                let ty_str = compiler
                    .get_template_type_checker()
                    .get_type_of_symbol(&symbol)
                    .map(|ty| {
                        format_ts_type(
                            tc_prog,
                            Some(ref_sym.target_location.tcb_path.as_str()),
                            ty,
                        )
                    })
                    .unwrap_or_else(|| "any".to_owned());
                return Some(format!(
                    "```ts\n(reference) #{}: {}\n```",
                    ref_sym.declaration.name, ty_str
                ));
            }
            Symbol::Pipe(pipe_sym) => {
                let tc_prog = compiler.get_current_program();
                let pipe_class_name = compiler
                    .get_template_type_checker()
                    .get_ts_symbol_of_class_symbol(&pipe_sym.class_symbol)
                    .map(|s| s.name().to_owned())
                    .unwrap_or_else(|| "Pipe".to_owned());
                if let Some(pipe_ty) = compiler
                    .get_template_type_checker()
                    .get_type_of_symbol(&symbol)
                {
                    let sigs = get_call_signatures_of_type(
                        tc_prog,
                        Some(pipe_sym.tcb_location.tcb_path.as_str()),
                        pipe_ty,
                    );
                    if let Some((params, ret, doc)) = sigs.first() {
                        let p_list: Vec<&str> = params.iter().map(|(p, _)| p.as_str()).collect();
                        let mut md = format!(
                            "```ts\n(pipe) {pipe_class_name}.transform({}): {ret}\n```",
                            p_list.join(", ")
                        );
                        if let Some(d) = doc {
                            use std::fmt::Write as _;
                            let _ = write!(md, "\n---\n{d}");
                        }
                        return Some(md);
                    }
                }
                return Some(format!("```ts\n(pipe) {pipe_class_name}\n```"));
            }
            Symbol::Directive(dir_sym) => {
                return format_directive_symbol_hover(compiler, dir_sym);
            }
            Symbol::Expression(expr_sym) => {
                let is_sig = is_signal_reference(&symbol, compiler.get_template_type_checker());
                return format_tcb_location_hover(
                    compiler,
                    &symbol,
                    &expr_sym.tcb_location,
                    primary,
                    is_sig,
                );
            }
            Symbol::SelectorlessComponent(sc) => {
                return Some(format!("```ts\n(component) {}\n```", sc.r#ref.name));
            }
            Symbol::SelectorlessDirective(sd) => {
                return Some(format!("```ts\n(directive) {}\n```", sd.r#ref.name));
            }
        }
    }

    // Fallback for unbound `(output)` on an out-of-scope element when `NG8001` is active
    if let TargetContext::AttributeInKeyContext {
        node: Node::BoundEvent(ev),
    } = context
    {
        return fallback_out_of_scope_output_hover(compiler, component, &ev.name);
    }

    None
}

fn format_binding_hover(
    compiler: &mut NgCompiler,
    binding: &crate::typecheck::api::BindingSymbol,
    kind_label: &str,
    owner_class: Option<&str>,
) -> Option<String> {
    let tc_prog = compiler.get_current_program();
    let ts_sym = compiler
        .get_template_type_checker()
        .get_ts_symbol_of_binding(binding);
    let ty_opt = compiler
        .get_template_type_checker()
        .get_type_of_binding(binding);

    let prop_name = ts_sym
        .map(|s| s.name().to_owned())
        .unwrap_or_else(|| "binding".to_owned());
    let ty_str = ty_opt
        .map(|ty| format_ts_type(tc_prog, Some(binding.tcb_location.tcb_path.as_str()), ty))
        .unwrap_or_else(|| "any".to_owned());

    let qualified = match owner_class {
        Some(cls) => format!("{cls}.{prop_name}"),
        None => prop_name,
    };
    let mut md = format!("```ts\n({kind_label}) {qualified}: {ty_str}\n```");

    if let Some(sym) = ts_sym {
        let (doc, dep) = extract_symbol_docs_and_deprecated(sym);
        append_docs_and_deprecated(&mut md, doc, dep);
    }
    Some(md)
}

fn format_directive_symbol_hover(
    compiler: &mut NgCompiler,
    dir: &crate::typecheck::api::DirectiveSymbol,
) -> Option<String> {
    let kind_label = if dir.is_component {
        "component"
    } else {
        "directive"
    };
    let mut container = String::new();
    if let Some(ng_mod) = &dir.ng_module {
        container = format!("{}.", ng_mod.name);
    }
    let sel_suffix = dir
        .selector
        .as_deref()
        .map(|s| format!(" [{s}]"))
        .unwrap_or_default();

    let mut md = format!(
        "```ts\n({kind_label}) {container}{}{sel_suffix}\n```",
        dir.r#ref.name
    );

    if let Some(ts_sym) = compiler
        .get_template_type_checker()
        .get_ts_symbol_of_symbol(&Symbol::Directive(dir.clone()))
    {
        let (doc, dep) = extract_symbol_docs_and_deprecated(ts_sym);
        append_docs_and_deprecated(&mut md, doc, dep);
    }
    Some(md)
}

fn format_tcb_location_hover(
    compiler: &mut NgCompiler,
    symbol: &Symbol,
    location: &TcbLocation,
    primary: &AstOrTemplateNode,
    is_signal: bool,
) -> Option<String> {
    let tc_prog = compiler.get_current_program();
    let ts_sym = compiler
        .get_template_type_checker()
        .get_ts_symbol_of_symbol(symbol);
    let ts_type = compiler.get_template_type_checker().get_type_of_symbol(symbol)?;

    let name = ts_sym
        .map(|s| s.name().to_owned())
        .or_else(|| match primary {
            AstOrTemplateNode::Expression(AST::PropertyRead(p)) => Some(p.name.clone()),
            AstOrTemplateNode::Expression(AST::SafePropertyRead(p)) => Some(p.name.clone()),
            _ => resolve_tcb_node(tc_prog, location).map(|n| n.text().to_owned()),
        })
        .unwrap_or_else(|| "expr".to_owned());

    let is_method = ts_sym.is_some_and(|sym| {
        sym.declarations()
            .iter()
            .copied()
            .any(|d| is_method_declaration(d) || d.kind() == Kind::MethodSignature)
    });

    let owner_prefix = ts_sym
        .and_then(|sym| sym.value_declaration().or_else(|| sym.declarations().first().copied()))
        .and_then(|decl| decl.parent())
        .and_then(|parent| {
            if tsrs_ast::is_class_declaration(parent) || tsrs_ast::is_interface_declaration(parent) {
                parent.name().map(|n| format!("{}.", n.text()))
            } else {
                None
            }
        })
        .unwrap_or_default();

    let mut md = if is_method && !is_signal {
        let sigs =
            get_call_signatures_of_type(tc_prog, Some(location.tcb_path.as_str()), ts_type);
        if let Some((params, ret, _)) = sigs.first() {
            let p_str: Vec<&str> = params.iter().map(|(p, _)| p.as_str()).collect();
            format!(
                "```ts\n(method) {owner_prefix}{name}({}): {ret}\n```",
                p_str.join(", ")
            )
        } else {
            let ty_str = format_ts_type(tc_prog, Some(location.tcb_path.as_str()), ts_type);
            format!("```ts\n(method) {owner_prefix}{name}: {ty_str}\n```")
        }
    } else {
        let ty_str = format_ts_type(tc_prog, Some(location.tcb_path.as_str()), ts_type);
        let label = if is_signal {
            "signal"
        } else if name == "$event" {
            "parameter"
        } else {
            "property"
        };
        format!("```ts\n({label}) {owner_prefix}{name}: {ty_str}\n```")
    };

    if let Some(sym) = ts_sym {
        let (doc, dep) = extract_symbol_docs_and_deprecated(sym);
        append_docs_and_deprecated(&mut md, doc, dep);
    }
    Some(md)
}

fn fallback_out_of_scope_element_hover(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    tag_name: &str,
) -> Option<String> {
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
            let kind = if pd.is_component {
                "component"
            } else {
                "directive"
            };
            return Some(format!(
                "```ts\n({kind}) {} [{}]\n```",
                pd.r#ref.name,
                pd.selector.as_deref().unwrap_or(tag_name)
            ));
        }
    }
    None
}

fn fallback_out_of_scope_input_hover(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    tag_name: &str,
    input_name: &str,
) -> Option<String> {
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
        if (selector_matches_element_tag(pd.selector.as_deref(), tag_name)
            || selector_matches_attribute(pd.selector.as_deref(), input_name))
            && let Some(sf) = prog.get_source_file(&pd.r#ref.file_path) {
                for cls in super::utils::collect_classes_in_sf(sf) {
                    if cls.name == pd.r#ref.name
                        && let Some(meta) = compiler
                            .get_template_type_checker()
                            .get_directive_metadata(&cls)
                        && let Some(prop_list) = meta.inputs.get_by_binding_property_name(input_name)
                        && let Some(first_prop) = prop_list.first()
                    {
                        let ty_str = lookup_class_member_type(prog, &cls, &first_prop.class_property_name)
                            .unwrap_or_else(|| "any".to_owned());
                        return Some(format!(
                            "```ts\n(property) {}.{}: {}\n```",
                            cls.name, first_prop.class_property_name, ty_str
                        ));
                    }
                }
            }
    }
    None
}

fn fallback_out_of_scope_output_hover(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    output_name: &str,
) -> Option<String> {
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
        if let Some(sf) = prog.get_source_file(&pd.r#ref.file_path) {
            for cls in super::utils::collect_classes_in_sf(sf) {
                if cls.name == pd.r#ref.name
                    && let Some(meta) = compiler
                        .get_template_type_checker()
                        .get_directive_metadata(&cls)
                    && let Some(prop_list) = meta.outputs.get_by_binding_property_name(output_name)
                    && let Some(first_prop) = prop_list.first()
                {
                    let ty_str = lookup_class_member_type(prog, &cls, &first_prop.class_property_name)
                        .unwrap_or_else(|| "EventEmitter<any>".to_owned());
                    return Some(format!(
                        "```ts\n(event) {}.{}: {}\n```",
                        cls.name, first_prop.class_property_name, ty_str
                    ));
                }
            }
        }
    }
    None
}

fn lookup_class_member_type(
    prog: &'static tsrs_compiler::Program,
    cls: &ClassDeclaration,
    member_name: &str,
) -> Option<String> {
    let sf = get_source_file_of_node(cls.node)?;
    with_program_checker(prog, Some(sf.file_name()), |checker| {
        let cls_sym = checker.get_symbol_at_location_exported(cls.name_node)?;
        let inst_ty = checker.get_declared_type_of_symbol(cls_sym);
        let prop_sym = checker.get_property_of_type_exported(inst_ty, member_name)?;
        let decl = prop_sym
            .value_declaration()
            .or_else(|| prop_sym.declarations().first().copied())?;
        Some(crate::docs::type_extractor::extract_resolved_type_string(
            decl, checker,
        ))
    })
}

fn append_docs_and_deprecated(md: &mut String, doc: Option<String>, deprecated: Option<String>) {
    use std::fmt::Write as _;
    if doc.is_some() || deprecated.is_some() {
        md.push_str("\n---");
        if let Some(dep) = deprecated {
            let _ = write!(md, "\n*@deprecated* — {dep}\n");
        }
        if let Some(d) = doc {
            let _ = write!(md, "\n{d}");
        }
    }
}

pub fn selector_matches_element_tag(selector: Option<&str>, tag_name: &str) -> bool {
    let Some(sel_str) = selector else {
        return false;
    };
    CssSelector::parse(sel_str)
        .map(|sels| {
            sels.iter()
                .any(|s| s.element.as_deref() == Some(tag_name))
        })
        .unwrap_or(false)
}

pub fn selector_matches_attribute(selector: Option<&str>, attr_name: &str) -> bool {
    let Some(sel_str) = selector else {
        return false;
    };
    CssSelector::parse(sel_str)
        .map(|sels| {
            sels.iter().any(|s| {
                s.attrs
                    .chunks(2)
                    .any(|pair| pair.first().map(String::as_str) == Some(attr_name))
            })
        })
        .unwrap_or(false)
}

// ============================================================================
// Built-In Angular Quick Info (`quick_info_built_ins.ts`)
// ============================================================================

fn try_dollar_builtin_hover(
    primary: &AstOrTemplateNode,
    parent: Option<&AstOrTemplateNode>,
    doc_text: &str,
) -> Option<Value> {
    let check_call = |ast: &AST| -> Option<(&str, &str, &str, (usize, usize))> {
        if let AST::Call(c) = ast
            && c.args.len() == 1
            && let AST::PropertyRead(pr) = c.receiver.as_ref()
            && matches!(pr.receiver.as_ref(), AST::ImplicitReceiver(_))
        {
            if pr.name == "$any" {
                return Some((
                    "$any",
                    "any",
                    "Function to cast an expression to the `any` type.",
                    (pr.name_span.start, pr.name_span.end),
                ));
            }
            if pr.name == "$safeNavigationMigration" {
                return Some((
                    "$safeNavigationMigration",
                    "null",
                    "Function to use legacy optional chaining behavior, where `?.` yields `null` rather than `undefined`.",
                    (pr.name_span.start, pr.name_span.end),
                ));
            }
        }
        None
    };

    let matched = match primary {
        AstOrTemplateNode::Expression(e) => check_call(e).or_else(|| {
            if let Some(AstOrTemplateNode::Expression(p)) = parent {
                check_call(p)
            } else {
                None
            }
        }),
        _ => None,
    }?;

    let (name, ret, doc, (s, e)) = matched;
    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": format!("```ts\n(method) {name}(value: any): {ret}\n```\n---\n{doc}")
        },
        "range": span_to_lsp_range(doc_text, s, e)
    }))
}

fn try_builtin_quick_info(
    context: &TargetContext,
    position: usize,
    doc_text: &str,
) -> Option<Value> {
    let TargetContext::RawTemplateNode { node } = context else {
        return None;
    };

    let part_span = match node {
        Node::DeferredTrigger(tr) => {
            let (prefetch_sp, hydrate_sp, when_or_on_sp, name_sp) = match tr {
                t::DeferredTrigger::Bound(b) => (
                    b.prefetch_span.as_ref(),
                    b.hydrate_span.as_ref(),
                    b.when_or_on_source_span.as_ref(),
                    b.name_span.as_ref(),
                ),
                t::DeferredTrigger::Never(n) => (
                    n.prefetch_span.as_ref(),
                    n.hydrate_span.as_ref(),
                    n.when_or_on_source_span.as_ref(),
                    n.name_span.as_ref(),
                ),
                t::DeferredTrigger::Idle(i) => (
                    i.prefetch_span.as_ref(),
                    i.hydrate_span.as_ref(),
                    i.when_or_on_source_span.as_ref(),
                    i.name_span.as_ref(),
                ),
                t::DeferredTrigger::Immediate(i) => (
                    i.prefetch_span.as_ref(),
                    i.hydrate_span.as_ref(),
                    i.when_or_on_source_span.as_ref(),
                    i.name_span.as_ref(),
                ),
                t::DeferredTrigger::Hover(h) => (
                    h.prefetch_span.as_ref(),
                    h.hydrate_span.as_ref(),
                    h.when_or_on_source_span.as_ref(),
                    h.name_span.as_ref(),
                ),
                t::DeferredTrigger::Timer(tm) => (
                    tm.prefetch_span.as_ref(),
                    tm.hydrate_span.as_ref(),
                    tm.when_or_on_source_span.as_ref(),
                    tm.name_span.as_ref(),
                ),
                t::DeferredTrigger::Interaction(it) => (
                    it.prefetch_span.as_ref(),
                    it.hydrate_span.as_ref(),
                    it.when_or_on_source_span.as_ref(),
                    it.name_span.as_ref(),
                ),
                t::DeferredTrigger::Viewport(vp) => (
                    vp.prefetch_span.as_ref(),
                    vp.hydrate_span.as_ref(),
                    vp.when_or_on_source_span.as_ref(),
                    vp.name_span.as_ref(),
                ),
            };
            if let Some(sp) = prefetch_sp
                && is_within_parse_span(position, sp)
            {
                Some(sp)
            } else if let Some(sp) = hydrate_sp
                && is_within_parse_span(position, sp)
            {
                Some(sp)
            } else if let Some(sp) = when_or_on_sp
                && is_within_parse_span(position, sp)
            {
                Some(sp)
            } else if let Some(sp) = name_sp
                && is_within_parse_span(position, sp)
            {
                Some(sp)
            } else {
                None
            }
        }
        Node::DeferredBlock(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::DeferredBlockPlaceholder(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::DeferredBlockLoading(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::DeferredBlockError(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::ForLoopBlockEmpty(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::ForLoopBlock(b) => {
            if is_within_parse_span(position, &b.name_span) {
                Some(&b.name_span)
            } else if let Some(tk) = &b.track_keyword_span
                && is_within_parse_span(position, tk)
            {
                Some(tk)
            } else {
                None
            }
        }
        Node::IfBlockBranch(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::SwitchBlock(b) if is_within_parse_span(position, &b.name_span) => Some(&b.name_span),
        Node::SwitchBlockCase(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::BoundaryBlock(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::BoundaryErrorBlock(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        Node::ContentBlock(b) if is_within_parse_span(position, &b.name_span) => {
            Some(&b.name_span)
        }
        _ => None,
    }?;

    let part_name = part_span.to_string();
    let trimmed = part_name.trim();
    let (kind_label, doc, link) = builtin_doc_entry(trimmed)?;

    Some(json!({
        "contents": {
            "kind": "markdown",
            "value": format!("```ts\n({kind_label}) {trimmed}\n```\n---\n{doc}\n\n[Angular Reference]({link})")
        },
        "range": span_to_lsp_range(doc_text, part_span.start.offset, part_span.end.offset)
    }))
}

fn builtin_doc_entry(name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match name {
        "@defer" => (
            "block",
            "A block used to defer-load the JavaScript for components, directives, and pipes inside a component template.",
            "https://angular.dev/guide/templates/defer#defer",
        ),
        "@placeholder" => (
            "block",
            "A block for content shown prior to defer loading (Optional).",
            "https://angular.dev/guide/templates/defer#placeholder",
        ),
        "@loading" => (
            "block",
            "A block for content shown during defer loading (Optional).",
            "https://angular.dev/guide/templates/defer#loading",
        ),
        "@error" => (
            "block",
            "A block for content shown when defer loading errors occur (Optional).",
            "https://angular.dev/guide/templates/defer#error",
        ),
        "@for" => (
            "block",
            "Repeats a block of HTML for each item in an iterable collection.",
            "https://angular.dev/guide/templates/control-flow#repeating-content-with-the-for-block",
        ),
        "@empty" => (
            "block",
            "A fallback block displayed when the `@for` collection is empty.",
            "https://angular.dev/guide/templates/control-flow#providing-a-fallback-for-for-blocks-with-the-empty-block",
        ),
        "@if" | "@else" | "@else if" => (
            "block",
            "Conditionally displays template content based on a boolean expression.",
            "https://angular.dev/guide/templates/control-flow#conditionally-display-content-with-if-else-if-and-else",
        ),
        "@switch" | "@case" | "@default" => (
            "block",
            "Selects and renders one of several alternative template branches by value equality.",
            "https://angular.dev/guide/templates/control-flow#conditionally-display-content-with-the-switch-block",
        ),
        "@boundary" => (
            "block",
            "Catches rendering errors thrown inside the block and renders an accompanying `@error` fallback block.",
            "https://angular.dev/guide/templates/control-flow",
        ),
        "@content" => (
            "block",
            "Projects template content into a named slot of a foreign component.",
            "https://angular.dev/guide/templates",
        ),
        "track" => (
            "keyword",
            "Keyword controlling how the `@for` loop uniquely identifies items to minimize DOM updates.",
            "https://angular.dev/guide/templates/control-flow#why-is-track-in-for-blocks-important",
        ),
        "idle" => (
            "keyword",
            "A trigger to start loading the defer content once the browser has reached an idle state.",
            "https://angular.dev/guide/templates/defer#on-idle",
        ),
        "viewport" => (
            "keyword",
            "A trigger to start loading the defer content when the specified element enters the viewport.",
            "https://angular.dev/guide/templates/defer#on-viewport",
        ),
        "interaction" => (
            "keyword",
            "A trigger to start loading the defer content when the user interacts with the specified element.",
            "https://angular.dev/guide/templates/defer#on-interaction",
        ),
        "hover" => (
            "keyword",
            "A trigger to start loading the defer content when the user hovers over the trigger area.",
            "https://angular.dev/guide/templates/defer#on-hover",
        ),
        "immediate" => (
            "keyword",
            "A trigger to start loading the defer content immediately once the client finishes rendering.",
            "https://angular.dev/guide/templates/defer#on-immediate",
        ),
        "timer" => (
            "keyword",
            "A trigger to start loading the defer content after a specified duration.",
            "https://angular.dev/guide/templates/defer#on-timer",
        ),
        "never" => (
            "keyword",
            "Specifies that hydration should never occur for this `@defer` block.",
            "https://angular.dev/guide/incremental-hydration",
        ),
        "prefetch" => (
            "keyword",
            "Keyword configuring when `@defer` dependencies should be prefetched before rendering.",
            "https://angular.dev/guide/templates/defer#prefetching",
        ),
        "hydrate" => (
            "keyword",
            "Keyword configuring incremental hydration triggers for a `@defer` block.",
            "https://angular.dev/guide/incremental-hydration",
        ),
        "when" => (
            "keyword",
            "Keyword starting `@defer` loading as soon as a custom boolean expression becomes truthy.",
            "https://angular.dev/guide/templates/defer#when",
        ),
        "on" => (
            "keyword",
            "Keyword specifying a declarative event/built-in trigger condition for `@defer`.",
            "https://angular.dev/guide/templates/defer#triggers",
        ),
        _ => return None,
    })
}

fn extract_pos(params: &Value) -> Option<(String, u32, u32)> {
    let uri = params.get("textDocument")?.get("uri")?.as_str()?;
    let abs = uri_to_fs_path(uri)?;
    let pos = params.get("position")?;
    let line = pos.get("line")?.as_u64()? as u32;
    let col = pos.get("character")?.as_u64()? as u32;
    Some((abs, line, col))
}
