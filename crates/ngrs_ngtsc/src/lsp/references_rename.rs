//! 1:1 Rust port of `@angular/language-service/src/references_and_rename.ts` and
//! `references_and_rename_utils.ts`.
//!
//! Symbol-exact Find All References (`textDocument/references`), Prepare Rename
//! (`textDocument/prepareRename`), and Rename (`textDocument/rename`) powered by
//! `NgCompiler` + `TemplateTypeChecker` + `tsrs_checker`:
//! - Never touches comments or unrelated string literals (walks real TypeScript & Template ASTs!)
//! - Cross-file `.ts` <-> `.html` <-> inline `template` <-> `host` bindings
//! - Handles aliased `@Input('alias') internalProp` vs unaliased `@Input() prop`
//! - Handles `@Component({ selector: 'app-foo' })` <-> `<app-foo>...</app-foo>` tag renames
//! - Handles `@Pipe({ name: 'myPipe' })` <-> `{{ val | myPipe }}` renames
//! - Handles template-scoped `#ref`, `let-var`, `@for` variables, `@if` aliases, and `@let` declarations.

use std::collections::HashMap;

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::{self as t, Node};
use serde_json::{Map, Value, json};
use tsrs_ast::{
    Kind, Node as TsNode, SourceFile, Symbol as TsSymbol, SymbolFlags,
    is_identifier, is_string_literal,
};
use tsrs_compiler::Program;
use tsrs_core::P;

use crate::core::NgCompiler;
use crate::metadata::is_external_resource;
use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use crate::typecheck::api::{OptimizeFor, Symbol, SymbolNode};
use crate::util::node_start;

use super::overlay_fs::{
    OverlayFileSystem, fs_path_to_uri, lsp_position_to_offset, normalize_key, span_to_lsp_range,
    uri_to_fs_path,
};
use super::quick_info::selector_matches_element_tag;
use super::session::LspWorkspaceSession;
use super::template_target::{
    AstOrTemplateNode, TargetContext, get_target_at_position, is_within_abs, is_within_parse_span,
};
use super::utils::{
    collect_classes_in_sf, find_tightest_node, get_all_declaration_spans,
    get_parent_class_declaration, get_type_check_info_at_position, is_typescript_file,
    with_program_checker,
};

/// Canonical identity of a TypeScript declaration (`(normalized_file_path, byte_start, byte_end)`).
pub type DeclKey = (String, usize, usize);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SpanEditTarget {
    pub file_path: String,
    pub start: usize,
    pub end: usize,
    pub is_declaration: bool,
}

#[derive(Debug, Clone)]
enum ResolvedRenameTarget {
    /// Standard TypeScript symbol (property, signal, method, class, `@Input`, `@Output`, etc.)
    TsSymbol {
        decl_keys: Vec<DeclKey>,
        display_name: String,
        trigger_span: (usize, usize),
        /// If triggered on an aliased `@Input('publicAlias')` binding, holds `(alias_literal_span, old_alias)`.
        alias_binding_name: Option<String>,
    },
    /// Template-local `#ref`, `let-var`, `@for` variable, `@if` alias, or `@let` declaration
    TemplateLocal {
        template_file: String,
        component: ClassDeclaration,
        decl_span: (usize, usize),
        name: String,
        trigger_span: (usize, usize),
    },
    /// Element tag selector (`<app-card>` <-> `@Component({ selector: 'app-card' })`)
    ElementSelector {
        old_tag: String,
        selector_literal: Option<(String, usize, usize)>,
        trigger_span: (usize, usize),
    },
    /// Pipe name (`| myPipe` <-> `@Pipe({ name: 'myPipe' })`)
    PipeName {
        old_pipe_name: String,
        pipe_name_literal: Option<(String, usize, usize)>,
        trigger_span: (usize, usize),
    },
}

pub fn handle_prepare_rename(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return Value::Null;
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return Value::Null;
    };
    let offset = lsp_position_to_offset(&doc_text, line, col);

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            let resolved = resolve_target_for_refs_or_rename(compiler, &abs_path, offset)?;
            let (trigger, placeholder) = match resolved {
                ResolvedRenameTarget::TsSymbol {
                    display_name,
                    trigger_span,
                    ..
                } => (trigger_span, display_name),
                ResolvedRenameTarget::TemplateLocal {
                    name, trigger_span, ..
                } => (trigger_span, name),
                ResolvedRenameTarget::ElementSelector {
                    old_tag,
                    trigger_span,
                    ..
                } => (trigger_span, old_tag),
                ResolvedRenameTarget::PipeName {
                    old_pipe_name,
                    trigger_span,
                    ..
                } => (trigger_span, old_pipe_name),
            };
            Some(json!({
                "range": span_to_lsp_range(&doc_text, trigger.0, trigger.1),
                "placeholder": placeholder
            }))
        })
        .flatten()
        .unwrap_or(Value::Null)
}

pub fn handle_references(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return json!([]);
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return json!([]);
    };
    let include_decl = params
        .get("context")
        .and_then(|c| c.get("includeDeclaration"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let offset = lsp_position_to_offset(&doc_text, line, col);

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            compiler
                .get_template_type_checker()
                .generate_all_type_check_blocks();
            let resolved = resolve_target_for_refs_or_rename(compiler, &abs_path, offset)?;
            let spans = collect_matching_spans(compiler, &resolved, &session.fs);
            let mut locations = Vec::new();
            for sp in spans {
                if !include_decl && sp.is_declaration {
                    continue;
                }
                if let Some(txt) = session.fs.get_text(&sp.file_path) {
                    let loc = json!({
                        "uri": fs_path_to_uri(&sp.file_path),
                        "range": span_to_lsp_range(&txt, sp.start, sp.end)
                    });
                    if !locations.contains(&loc) {
                        locations.push(loc);
                    }
                }
            }
            Some(Value::Array(locations))
        })
        .flatten()
        .unwrap_or_else(|| json!([]))
}

pub fn handle_rename(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return Value::Null;
    };
    let Some(new_name) = params
        .get("newName")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    else {
        return Value::Null;
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return Value::Null;
    };
    let offset = lsp_position_to_offset(&doc_text, line, col);

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            compiler
                .get_template_type_checker()
                .generate_all_type_check_blocks();
            let resolved = resolve_target_for_refs_or_rename(compiler, &abs_path, offset)?;
            let spans = collect_matching_spans(compiler, &resolved, &session.fs);
            if spans.is_empty() {
                return None;
            }

            let mut by_file: HashMap<String, Vec<SpanEditTarget>> = HashMap::new();
            for sp in spans {
                let list = by_file.entry(normalize_key(&sp.file_path)).or_default();
                if !list.iter().any(|e| e.start == sp.start && e.end == sp.end) {
                    list.push(sp);
                }
            }

            let mut changes = Map::new();
            for (_, mut file_spans) in by_file {
                file_spans.sort_by_key(|s| s.start);
                let real_path = file_spans[0].file_path.clone();
                let Some(txt) = session.fs.get_text(&real_path) else {
                    continue;
                };
                let edits: Vec<Value> = file_spans
                    .into_iter()
                    .map(|sp| {
                        json!({
                            "range": span_to_lsp_range(&txt, sp.start, sp.end),
                            "newText": new_name
                        })
                    })
                    .collect();
                if !edits.is_empty() {
                    changes.insert(fs_path_to_uri(&real_path), Value::Array(edits));
                }
            }

            if changes.is_empty() {
                None
            } else {
                Some(json!({ "changes": Value::Object(changes) }))
            }
        })
        .flatten()
        .unwrap_or(Value::Null)
}

// ============================================================================
// Target Resolution (`.html` / Inline Template / Host Binding / `.ts`)
// ============================================================================

fn resolve_target_for_refs_or_rename(
    compiler: &mut NgCompiler,
    abs_path: &str,
    offset: usize,
) -> Option<ResolvedRenameTarget> {
    // 1. Check if cursor is inside an Angular template or host binding
    if let Some(info) = get_type_check_info_at_position(compiler, abs_path, offset)
        && let Some(target) = get_target_at_position(&info.nodes, offset)
    {
        return resolve_from_template_target(compiler, abs_path, offset, &info.declaration, &target);
    }

    // 2. Otherwise resolve from a `.ts` AST position!
    if is_typescript_file(abs_path) {
        return resolve_from_ts_position(compiler, abs_path, offset);
    }

    None
}

fn resolve_from_template_target(
    compiler: &mut NgCompiler,
    abs_path: &str,
    offset: usize,
    component: &ClassDeclaration,
    target: &super::template_target::TemplateAstTarget,
) -> Option<ResolvedRenameTarget> {
    let primary = target.context.primary_node();
    let trigger_span = match &primary {
        AstOrTemplateNode::Template(Node::Element(el)) => {
            if let Some(end_sp) = &el.end_source_span
                && is_within_parse_span(offset, end_sp)
            {
                let cs = end_sp.start.offset + 2;
                (cs, cs + el.name.len())
            } else {
                let os = el.start_source_span.start.offset + 1;
                (os, os + el.name.len())
            }
        }
        other => other.key_or_name_span(),
    };

    // Element tag rename (`<app-card>` or `</app-card>`): only match directives whose CSS selector
    // actually matches the element tag name (never fall back to an attribute directive like `[myDir]`
    // on a plain `<div myDir>` tag — matching `@angular/language-service` `getDirectiveMatchesForElementTag`).
    if let TargetContext::ElementInTagContext {
        node: Node::Element(el),
    } = &target.context
    {
        let lit = find_directive_selector_literal_for_tag(compiler, component, &el.name);
        if lit.is_some() {
            return Some(ResolvedRenameTarget::ElementSelector {
                old_tag: el.name.clone(),
                selector_literal: lit,
                trigger_span,
            });
        }
        let elem_symbol = compiler
            .get_template_type_checker()
            .get_symbol_of_node(SymbolNode::from(Node::Element(el.clone())), component)?;
        if let Symbol::Element(elem_sym) = elem_symbol {
            let tag_dir = elem_sym
                .directives
                .iter()
                .find(|d| selector_matches_element_tag(d.selector.as_deref(), &el.name))?;
            let ts_sym = compiler
                .get_template_type_checker()
                .get_ts_symbol_of_symbol(&Symbol::Directive(tag_dir.clone()))?;
            let decl_keys = canonical_decl_keys(compiler.get_current_program(), ts_sym);
            if decl_keys.is_empty() {
                return None;
            }
            return Some(ResolvedRenameTarget::TsSymbol {
                decl_keys,
                display_name: ts_sym.name().to_owned(),
                trigger_span,
                alias_binding_name: None,
            });
        }
        return None;
    }

    // Pipe name rename (`{{ val | myPipe }}`)
    if let TargetContext::RawExpression {
        node: AST::BindingPipe(bp),
        ..
    } = &target.context
        && is_within_abs(offset, bp.name_span)
    {
        let pipe_lit = find_pipe_name_literal(compiler, component, &bp.name);
        return Some(ResolvedRenameTarget::PipeName {
            old_pipe_name: bp.name.clone(),
            pipe_name_literal: pipe_lit,
            trigger_span: (bp.name_span.start, bp.name_span.end),
        });
    }

    let sym_node = match &primary {
        AstOrTemplateNode::Template(n) => SymbolNode::from(n.clone()),
        AstOrTemplateNode::Expression(e) => SymbolNode::from(e.clone()),
    };

    let symbol = compiler
        .get_template_type_checker()
        .get_symbol_of_node(sym_node, component)?;

    match &symbol {
        Symbol::Variable(v) => Some(ResolvedRenameTarget::TemplateLocal {
            template_file: abs_path.to_owned(),
            component: component.clone(),
            decl_span: (
                v.declaration.key_span.start.offset,
                v.declaration.key_span.end.offset,
            ),
            name: v.declaration.name.clone(),
            trigger_span,
        }),
        Symbol::LetDeclaration(l) => Some(ResolvedRenameTarget::TemplateLocal {
            template_file: abs_path.to_owned(),
            component: component.clone(),
            decl_span: (
                l.declaration.name_span.start.offset,
                l.declaration.name_span.end.offset,
            ),
            name: l.declaration.name.clone(),
            trigger_span,
        }),
        Symbol::Reference(r) => Some(ResolvedRenameTarget::TemplateLocal {
            template_file: abs_path.to_owned(),
            component: component.clone(),
            decl_span: (
                r.declaration.key_span.start.offset,
                r.declaration.key_span.end.offset,
            ),
            name: r.declaration.name.clone(),
            trigger_span,
        }),
        Symbol::InputBinding(inp) => {
            let b = inp.bindings.first()?;
            let ts_sym = compiler
                .get_template_type_checker()
                .get_ts_symbol_of_binding(b)?;
            let decl_keys = canonical_decl_keys(compiler.get_current_program(), ts_sym);
            let bound_attr_name = match &primary {
                AstOrTemplateNode::Template(Node::BoundAttribute(a)) => Some(a.name.clone()),
                AstOrTemplateNode::Template(Node::TextAttribute(a)) => Some(a.name.clone()),
                _ => None,
            };
            let alias_only = bound_attr_name
                .as_ref()
                .filter(|bname| bname.as_str() != ts_sym.name())
                .cloned();
            Some(ResolvedRenameTarget::TsSymbol {
                decl_keys,
                display_name: bound_attr_name.unwrap_or_else(|| ts_sym.name().to_owned()),
                trigger_span,
                alias_binding_name: alias_only,
            })
        }
        Symbol::OutputBinding(out) => {
            let b = out.bindings.first()?;
            let ts_sym = compiler
                .get_template_type_checker()
                .get_ts_symbol_of_binding(b)?;
            let decl_keys = canonical_decl_keys(compiler.get_current_program(), ts_sym);
            let ev_name = match &primary {
                AstOrTemplateNode::Template(Node::BoundEvent(e)) => Some(e.name.clone()),
                _ => None,
            };
            let alias_only = ev_name
                .as_ref()
                .filter(|ename| ename.as_str() != ts_sym.name())
                .cloned();
            Some(ResolvedRenameTarget::TsSymbol {
                decl_keys,
                display_name: ev_name.unwrap_or_else(|| ts_sym.name().to_owned()),
                trigger_span,
                alias_binding_name: alias_only,
            })
        }
        other => {
            let ts_sym = compiler
                .get_template_type_checker()
                .get_ts_symbol_of_symbol(other)?;
            // Check if this `Expression` actually points to a template-local variable in `.ngtypecheck.ts`!
            let decl_keys = canonical_decl_keys(compiler.get_current_program(), ts_sym);
            if decl_keys.is_empty() {
                // Local variable inside `.ngtypecheck.ts` — resolve its template declaration!
                if let AstOrTemplateNode::Expression(expr) = &primary
                    && let Some(entity) = compiler
                        .get_template_type_checker()
                        .get_expression_target(expr, component)
                {
                    use ngrs_compiler::render3::view::t2_api::TemplateEntity;
                    let (d_span, nm) = match entity {
                        TemplateEntity::Reference(r) => (
                            (r.key_span.start.offset, r.key_span.end.offset),
                            r.name.clone(),
                        ),
                        TemplateEntity::Variable(v) => (
                            (v.key_span.start.offset, v.key_span.end.offset),
                            v.name.clone(),
                        ),
                        TemplateEntity::LetDeclaration(l) => (
                            (l.name_span.start.offset, l.name_span.end.offset),
                            l.name.clone(),
                        ),
                    };
                    return Some(ResolvedRenameTarget::TemplateLocal {
                        template_file: abs_path.to_owned(),
                        component: component.clone(),
                        decl_span: d_span,
                        name: nm,
                        trigger_span,
                    });
                }
                return None;
            }
            Some(ResolvedRenameTarget::TsSymbol {
                decl_keys,
                display_name: ts_sym.name().to_owned(),
                trigger_span,
                alias_binding_name: None,
            })
        }
    }
}

fn resolve_from_ts_position(
    compiler: &mut NgCompiler,
    abs_path: &str,
    offset: usize,
) -> Option<ResolvedRenameTarget> {
    let norm = normalize_key(abs_path);
    let prog = compiler.get_current_program();
    let sf = prog
        .get_source_file(&norm)
        .or_else(|| prog.get_source_file(abs_path))?;
    let node = find_tightest_node(sf, offset as u32)?;

    // Check if cursor is on `@Component({ selector: 'app-foo' })` or `@Pipe({ name: 'myPipe' })`!
    if is_string_literal(node)
        && let Some(parent) = node.parent()
        && parent.kind() == Kind::PropertyAssignment
    {
        let prop_name = parent.name().map(|n| n.text()).unwrap_or("");
        let start = node_start(node, Some(sf)).unwrap_or(0) as usize + 1;
        let end = (node.end().source_offset().unwrap_or(0) as usize).saturating_sub(1);
        let val = node.text().to_owned();
        if prop_name == "selector" && !val.starts_with('[') && !val.contains(',') {
            return Some(ResolvedRenameTarget::ElementSelector {
                old_tag: val,
                selector_literal: Some((sf.file_name().to_owned(), start, end)),
                trigger_span: (start, end),
            });
        }
        if prop_name == "name"
            && let Some(cls) = get_parent_class_declaration(node)
            && matches!(
                compiler.get_meta(&cls),
                Some(crate::core::CompiledClassMetadata::Pipe(_))
            )
        {
            return Some(ResolvedRenameTarget::PipeName {
                old_pipe_name: val,
                pipe_name_literal: Some((sf.file_name().to_owned(), start, end)),
                trigger_span: (start, end),
            });
        }
    }

    if !is_identifier(node) {
        return None;
    }

    let start = node_start(node, Some(sf))? as usize;
    let end = node.end().source_offset()? as usize;

    let sym = with_program_checker(prog, Some(sf.file_name()), |checker| {
        let raw = checker.get_symbol_at_location_exported(node)?;
        if raw.flags().intersects(SymbolFlags::Alias) {
            Some(checker.get_aliased_symbol(raw))
        } else {
            Some(raw)
        }
    })?;

    let decl_keys = canonical_decl_keys(prog, sym);
    if decl_keys.is_empty() {
        return None;
    }

    Some(ResolvedRenameTarget::TsSymbol {
        decl_keys,
        display_name: node.text().to_owned(),
        trigger_span: (start, end),
        alias_binding_name: None,
    })
}

// ============================================================================
// AST Span Collection Across `.ts` + All Templates + Host Bindings
// ============================================================================

fn collect_matching_spans(
    compiler: &mut NgCompiler,
    target: &ResolvedRenameTarget,
    _fs: &OverlayFileSystem,
) -> Vec<SpanEditTarget> {
    let mut results = Vec::new();

    match target {
        ResolvedRenameTarget::TemplateLocal {
            template_file,
            component,
            decl_span,
            name,
            ..
        } => {
            results.push(SpanEditTarget {
                file_path: template_file.clone(),
                start: decl_span.0,
                end: decl_span.1,
                is_declaration: true,
            });
            if let Some(nodes) = compiler
                .get_template_type_checker()
                .get_template(component, OptimizeFor::SingleFile)
            {
                let mut exprs = Vec::new();
                collect_all_template_property_reads(&nodes, name, &mut exprs);
                for pr_ast in exprs {
                    if let Some(entity) = compiler
                        .get_template_type_checker()
                        .get_expression_target(&pr_ast, component)
                    {
                        use ngrs_compiler::render3::view::t2_api::TemplateEntity;
                        let ent_span = match entity {
                            TemplateEntity::Reference(r) => {
                                (r.key_span.start.offset, r.key_span.end.offset)
                            }
                            TemplateEntity::Variable(v) => {
                                (v.key_span.start.offset, v.key_span.end.offset)
                            }
                            TemplateEntity::LetDeclaration(l) => {
                                (l.name_span.start.offset, l.name_span.end.offset)
                            }
                        };
                        if ent_span == *decl_span
                            && let AST::PropertyRead(p) = pr_ast
                        {
                            results.push(SpanEditTarget {
                                file_path: template_file.clone(),
                                start: p.name_span.start,
                                end: p.name_span.end,
                                is_declaration: false,
                            });
                        }
                    }
                }
            }
        }
        ResolvedRenameTarget::ElementSelector {
            old_tag,
            selector_literal,
            ..
        } => {
            if let Some((f, s, e)) = selector_literal {
                results.push(SpanEditTarget {
                    file_path: f.clone(),
                    start: *s,
                    end: *e,
                    is_declaration: true,
                });
            }
            for (tpl_file, _, nodes) in collect_all_workspace_templates(compiler) {
                collect_element_tag_spans(&nodes, old_tag, &tpl_file, &mut results);
            }
        }
        ResolvedRenameTarget::PipeName {
            old_pipe_name,
            pipe_name_literal,
            ..
        } => {
            if let Some((f, s, e)) = pipe_name_literal {
                results.push(SpanEditTarget {
                    file_path: f.clone(),
                    start: *s,
                    end: *e,
                    is_declaration: true,
                });
            }
            for (tpl_file, _, nodes) in collect_all_workspace_templates(compiler) {
                collect_pipe_name_spans(&nodes, old_pipe_name, &tpl_file, &mut results);
            }
        }
        ResolvedRenameTarget::TsSymbol {
            decl_keys,
            display_name,
            alias_binding_name,
            ..
        } => {
            let prog = compiler.get_current_program();

            if let Some(alias_name) = alias_binding_name {
                // Renaming an aliased `@Input('publicAlias')` / `@Output('publicAlias')`:
                // update the string literal inside `@Input('publicAlias')` + template bindings!
                for (decl_file, decl_start, _) in decl_keys {
                    if let Some(sf) = prog.get_source_file(decl_file)
                        && let Some(lit_span) =
                            find_decorator_alias_literal_near(sf, *decl_start, alias_name)
                    {
                        results.push(SpanEditTarget {
                            file_path: decl_file.clone(),
                            start: lit_span.0,
                            end: lit_span.1,
                            is_declaration: true,
                        });
                    }
                }
            } else {
                // 1. Collect all AST identifier references across user `.ts` files in `prog`!
                let user_sfs: Vec<P<SourceFile>> = prog
                    .get_source_files()
                    .iter()
                    .copied()
                    .filter(|sf| {
                        !sf.is_declaration_file()
                            && !sf.file_name().ends_with(".ngtypecheck.ts")
                            && !sf.file_name().contains("/node_modules/")
                    })
                    .collect();

                for sf in user_sfs {
                    // Quick substring pre-filter before walking AST
                    if !sf.text().contains(display_name.as_str()) {
                        continue;
                    }
                    with_program_checker(prog, Some(sf.file_name()), |checker| {
                        collect_ts_ast_identifier_refs(
                            sf,
                            sf.as_node(),
                            display_name,
                            decl_keys,
                            prog,
                            checker,
                            &mut results,
                        );
                    });
                }
            }

            // 2. Collect all template & host-binding AST references across every component in `prog`!
            let templates = collect_all_workspace_templates(compiler);
            for (tpl_file, comp_cls, nodes) in templates {
                collect_template_symbol_refs(
                    compiler,
                    &comp_cls,
                    &tpl_file,
                    &nodes,
                    decl_keys,
                    alias_binding_name.as_deref(),
                    &mut results,
                );
            }
        }
    }

    results
}

fn canonical_decl_keys(prog: &'static Program, sym: P<TsSymbol>) -> Vec<DeclKey> {
    let resolved = with_program_checker(prog, None, |checker| {
        if sym.flags().intersects(SymbolFlags::Alias) {
            checker.get_aliased_symbol(sym)
        } else {
            sym
        }
    });
    get_all_declaration_spans(resolved)
        .into_iter()
        .map(|(f, s, e)| (normalize_key(&f), s, e))
        .collect()
}

fn collect_ts_ast_identifier_refs(
    sf: P<SourceFile>,
    node: P<TsNode>,
    expected_ident: &str,
    target_decl_keys: &[DeclKey],
    prog: &'static Program,
    checker: &mut tsrs_checker::Checker,
    out: &mut Vec<SpanEditTarget>,
) {
    if is_identifier(node) && node.text() == expected_ident {
        if let Some(raw_sym) = checker.get_symbol_at_location_exported(node) {
            let resolved = if raw_sym.flags().intersects(SymbolFlags::Alias) {
                checker.get_aliased_symbol(raw_sym)
            } else {
                raw_sym
            };
            let keys: Vec<DeclKey> = get_all_declaration_spans(resolved)
                .into_iter()
                .map(|(f, s, e)| (normalize_key(&f), s, e))
                .collect();
            if keys.iter().any(|k| target_decl_keys.contains(k))
                && let (Some(start), Some(end)) =
                    (node_start(node, Some(sf)), node.end().source_offset())
            {
                let norm_sf = normalize_key(sf.file_name());
                let is_decl =
                    target_decl_keys.contains(&(norm_sf, start as usize, end as usize));
                out.push(SpanEditTarget {
                    file_path: sf.file_name().to_owned(),
                    start: start as usize,
                    end: end as usize,
                    is_declaration: is_decl,
                });
            }
        }
        let _ = prog;
        return;
    }

    node.for_each_child(&mut |child| {
        collect_ts_ast_identifier_refs(
            sf,
            child,
            expected_ident,
            target_decl_keys,
            prog,
            checker,
            out,
        );
        false
    });
}

fn collect_all_workspace_templates(
    compiler: &mut NgCompiler,
) -> Vec<(String, ClassDeclaration, std::sync::Arc<[Node]>)> {
    let prog = compiler.get_current_program();
    let user_sfs: Vec<P<SourceFile>> = prog
        .get_source_files()
        .iter()
        .copied()
        .filter(|sf| {
            !sf.is_declaration_file()
                && !sf.file_name().ends_with(".ngtypecheck.ts")
                && !sf.file_name().contains("/node_modules/")
        })
        .collect();

    let mut out = Vec::new();
    for sf in user_sfs {
        let ts_file = sf.file_name().to_owned();
        for cls in collect_classes_in_sf(sf) {
            let Some(res) = compiler.get_directive_resources(&cls) else {
                continue;
            };
            if let Some(tpl_res) = &res.template {
                let tpl_file = if is_external_resource(tpl_res) {
                    tpl_res
                        .path
                        .as_ref()
                        .map(|p| p.as_str().to_owned())
                        .unwrap_or_else(|| ts_file.clone())
                } else {
                    ts_file.clone()
                };
                if let Some(nodes) = compiler
                    .get_template_type_checker()
                    .get_template(&cls, OptimizeFor::SingleFile)
                {
                    out.push((tpl_file, cls.clone(), nodes));
                }
            }
            if res.host_bindings.is_some()
                && let Some(host_el) = compiler
                    .get_template_type_checker()
                    .get_host_element(&cls, OptimizeFor::SingleFile)
            {
                out.push((
                    ts_file.clone(),
                    cls,
                    std::sync::Arc::from(vec![Node::HostElement(host_el)]),
                ));
            }
        }
    }
    out
}

fn collect_template_symbol_refs(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    tpl_file: &str,
    nodes: &[Node],
    target_decl_keys: &[DeclKey],
    alias_filter: Option<&str>,
    out: &mut Vec<SpanEditTarget>,
) {
    let mut candidates: Vec<(AstOrTemplateNode, (usize, usize), Option<String>)> = Vec::new();
    gather_template_binding_and_expr_nodes(nodes, &mut candidates);

    let prog = compiler.get_current_program();
    for (cand_node, span, bound_name_opt) in candidates {
        if let Some(alias) = alias_filter
            && bound_name_opt.as_deref() != Some(alias) {
                continue;
            }
        let sym_node = match &cand_node {
            AstOrTemplateNode::Template(n) => SymbolNode::from(n.clone()),
            AstOrTemplateNode::Expression(e) => SymbolNode::from(e.clone()),
        };
        let Some(sym) = compiler
            .get_template_type_checker()
            .get_symbol_of_node(sym_node, component)
        else {
            continue;
        };

        let mut ts_syms = Vec::new();
        match &sym {
            Symbol::InputBinding(inp) => {
                for b in &inp.bindings {
                    if let Some(s) = compiler
                        .get_template_type_checker()
                        .get_ts_symbol_of_binding(b)
                    {
                        // If renaming internal field (`alias_filter.is_none()`), skip bindings that use a different public alias!
                        if alias_filter.is_none()
                            && let Some(bname) = &bound_name_opt
                            && bname != s.name()
                        {
                            continue;
                        }
                        ts_syms.push(s);
                    }
                }
            }
            Symbol::OutputBinding(ev) => {
                for b in &ev.bindings {
                    if let Some(s) = compiler
                        .get_template_type_checker()
                        .get_ts_symbol_of_binding(b)
                    {
                        if alias_filter.is_none()
                            && let Some(bname) = &bound_name_opt
                            && bname != s.name()
                        {
                            continue;
                        }
                        ts_syms.push(s);
                    }
                }
            }
            Symbol::Expression(_) => {
                if alias_filter.is_none()
                    && let Some(s) = compiler.get_template_type_checker().get_ts_symbol_of_symbol(&sym)
                {
                    ts_syms.push(s);
                }
            }
            _ => {}
        }

        for ts_sym in ts_syms {
            let keys = canonical_decl_keys(prog, ts_sym);
            if keys.iter().any(|k| target_decl_keys.contains(k)) {
                out.push(SpanEditTarget {
                    file_path: tpl_file.to_owned(),
                    start: span.0,
                    end: span.1,
                    is_declaration: false,
                });
                break;
            }
        }
    }
}

fn gather_template_binding_and_expr_nodes(
    nodes: &[Node],
    out: &mut Vec<(AstOrTemplateNode, (usize, usize), Option<String>)>,
) {
    for node in nodes {
        match node {
            Node::HostElement(host) => {
                for b in &host.bindings {
                    gather_expr_reads(&b.value.ast, out);
                }
                for l in &host.listeners {
                    gather_expr_reads(&l.handler.ast, out);
                }
            }
            Node::Element(el) => {
                for a in &el.attributes {
                    if let Some(ks) = &a.key_span {
                        out.push((
                            AstOrTemplateNode::Template(Node::TextAttribute(a.clone())),
                            (ks.start.offset, ks.end.offset),
                            Some(a.name.clone()),
                        ));
                    }
                }
                for inp in &el.inputs {
                    // Strip surrounding `[` / `]` or `[(` / `)]` from `key_span` if present,
                    // Note: in `ngrs_compiler`, `inp.key_span` is already just `label` inside `[label]`!
                    out.push((
                        AstOrTemplateNode::Template(Node::BoundAttribute(inp.clone())),
                        (inp.key_span.start.offset, inp.key_span.end.offset),
                        Some(inp.name.clone()),
                    ));
                    gather_expr_reads(&inp.value.ast, out);
                }
                for ev in &el.outputs {
                    if ev.r#type != ngrs_compiler::expression_parser::ast::ParsedEventType::TwoWay {
                        out.push((
                            AstOrTemplateNode::Template(Node::BoundEvent(ev.clone())),
                            (ev.key_span.start.offset, ev.key_span.end.offset),
                            Some(ev.name.clone()),
                        ));
                        gather_expr_reads(&ev.handler.ast, out);
                    }
                }
                gather_template_binding_and_expr_nodes(&el.children, out);
            }
            Node::Template(tpl) => {
                for inp in &tpl.inputs {
                    out.push((
                        AstOrTemplateNode::Template(Node::BoundAttribute(inp.clone())),
                        (inp.key_span.start.offset, inp.key_span.end.offset),
                        Some(inp.name.clone()),
                    ));
                    gather_expr_reads(&inp.value.ast, out);
                }
                for ta in &tpl.template_attrs {
                    if let t::TemplateAttr::Bound(inp) = ta {
                        out.push((
                            AstOrTemplateNode::Template(Node::BoundAttribute(inp.clone())),
                            (inp.key_span.start.offset, inp.key_span.end.offset),
                            Some(inp.name.clone()),
                        ));
                        gather_expr_reads(&inp.value.ast, out);
                    }
                }
                for ev in &tpl.outputs {
                    out.push((
                        AstOrTemplateNode::Template(Node::BoundEvent(ev.clone())),
                        (ev.key_span.start.offset, ev.key_span.end.offset),
                        Some(ev.name.clone()),
                    ));
                    gather_expr_reads(&ev.handler.ast, out);
                }
                gather_template_binding_and_expr_nodes(&tpl.children, out);
            }
            Node::BoundText(bt) => gather_expr_reads(&bt.value.ast, out),
            Node::ForLoopBlock(fl) => {
                gather_expr_reads(&fl.expression.ast, out);
                if let Some(tb) = &fl.track_by {
                    gather_expr_reads(&tb.ast, out);
                }
                gather_template_binding_and_expr_nodes(&fl.children, out);
                if let Some(emp) = &fl.empty {
                    gather_template_binding_and_expr_nodes(&emp.children, out);
                }
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    if let Some(expr) = &br.expression {
                        gather_expr_reads(&expr.ast, out);
                    }
                    gather_template_binding_and_expr_nodes(&br.children, out);
                }
            }
            Node::SwitchBlock(sw) => {
                gather_expr_reads(&sw.expression.ast, out);
                for grp in &sw.groups {
                    for cs in &grp.cases {
                        if let Some(e) = &cs.expression {
                            gather_expr_reads(&e.ast, out);
                        }
                    }
                    gather_template_binding_and_expr_nodes(&grp.children, out);
                }
            }
            Node::DeferredBlock(def) => {
                for tr in def
                    .triggers
                    .ordered_triggers()
                    .into_iter()
                    .chain(def.prefetch_triggers.ordered_triggers())
                    .chain(def.hydrate_triggers.ordered_triggers())
                {
                    if let t::DeferredTrigger::Bound(bt) = tr {
                        gather_expr_reads(&bt.value.ast, out);
                    }
                }
                gather_template_binding_and_expr_nodes(&def.children, out);
                if let Some(p) = &def.placeholder {
                    gather_template_binding_and_expr_nodes(&p.children, out);
                }
                if let Some(l) = &def.loading {
                    gather_template_binding_and_expr_nodes(&l.children, out);
                }
                if let Some(e) = &def.error {
                    gather_template_binding_and_expr_nodes(&e.children, out);
                }
            }
            Node::LetDeclaration(ld) => gather_expr_reads(&ld.value.ast, out),
            _ => {}
        }
    }
}

fn gather_expr_reads(
    expr: &AST,
    out: &mut Vec<(AstOrTemplateNode, (usize, usize), Option<String>)>,
) {
    match expr {
        AST::PropertyRead(p) => {
            out.push((
                AstOrTemplateNode::Expression(expr.clone()),
                (p.name_span.start, p.name_span.end),
                None,
            ));
            gather_expr_reads(&p.receiver, out);
        }
        AST::SafePropertyRead(p) => {
            out.push((
                AstOrTemplateNode::Expression(expr.clone()),
                (p.name_span.start, p.name_span.end),
                None,
            ));
            gather_expr_reads(&p.receiver, out);
        }
        AST::Call(c) => {
            gather_expr_reads(&c.receiver, out);
            for a in &c.args {
                gather_expr_reads(a, out);
            }
        }
        AST::SafeCall(c) => {
            gather_expr_reads(&c.receiver, out);
            for a in &c.args {
                gather_expr_reads(a, out);
            }
        }
        AST::BindingPipe(bp) => {
            gather_expr_reads(&bp.exp, out);
            for a in &bp.args {
                gather_expr_reads(a, out);
            }
        }
        AST::Interpolation(i) => {
            for e in &i.expressions {
                gather_expr_reads(e, out);
            }
        }
        AST::Binary(b) => {
            gather_expr_reads(&b.left, out);
            gather_expr_reads(&b.right, out);
        }
        AST::Conditional(c) => {
            gather_expr_reads(&c.condition, out);
            gather_expr_reads(&c.true_exp, out);
            gather_expr_reads(&c.false_exp, out);
        }
        AST::KeyedRead(k) => {
            gather_expr_reads(&k.receiver, out);
            gather_expr_reads(&k.key, out);
        }
        AST::SafeKeyedRead(k) => {
            gather_expr_reads(&k.receiver, out);
            gather_expr_reads(&k.key, out);
        }
        AST::PrefixNot(p) => gather_expr_reads(&p.expression, out),
        AST::Unary(u) => gather_expr_reads(&u.expr, out),
        AST::NonNullAssert(n) => gather_expr_reads(&n.expression, out),
        AST::ParenthesizedExpression(p) => gather_expr_reads(&p.expression, out),
        AST::LiteralArray(a) => {
            for e in &a.expressions {
                gather_expr_reads(e, out);
            }
        }
        AST::LiteralMap(m) => {
            for v in &m.values {
                gather_expr_reads(v, out);
            }
        }
        AST::Chain(c) => {
            for e in &c.expressions {
                gather_expr_reads(e, out);
            }
        }
        _ => {}
    }
}

fn collect_all_template_property_reads(nodes: &[Node], target_name: &str, out: &mut Vec<AST>) {
    let mut all = Vec::new();
    gather_template_binding_and_expr_nodes(nodes, &mut all);
    for (node, _, _) in all {
        if let AstOrTemplateNode::Expression(AST::PropertyRead(ref p)) = node
            && p.name == target_name
            && matches!(p.receiver.as_ref(), AST::ImplicitReceiver(_))
        {
            out.push(AST::PropertyRead(p.clone()));
        }
    }
}

fn collect_element_tag_spans(
    nodes: &[Node],
    tag_name: &str,
    tpl_file: &str,
    out: &mut Vec<SpanEditTarget>,
) {
    for node in nodes {
        match node {
            Node::Element(el) => {
                if el.name == tag_name {
                    let open_start = el.start_source_span.start.offset + 1;
                    out.push(SpanEditTarget {
                        file_path: tpl_file.to_owned(),
                        start: open_start,
                        end: open_start + el.name.len(),
                        is_declaration: false,
                    });
                    if let Some(end_sp) = &el.end_source_span {
                        let close_start = end_sp.start.offset + 2;
                        out.push(SpanEditTarget {
                            file_path: tpl_file.to_owned(),
                            start: close_start,
                            end: close_start + el.name.len(),
                            is_declaration: false,
                        });
                    }
                }
                collect_element_tag_spans(&el.children, tag_name, tpl_file, out);
            }
            Node::Template(tpl) => collect_element_tag_spans(&tpl.children, tag_name, tpl_file, out),
            Node::ForLoopBlock(fl) => {
                collect_element_tag_spans(&fl.children, tag_name, tpl_file, out);
                if let Some(emp) = &fl.empty {
                    collect_element_tag_spans(&emp.children, tag_name, tpl_file, out);
                }
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    collect_element_tag_spans(&br.children, tag_name, tpl_file, out);
                }
            }
            Node::SwitchBlock(sw) => {
                for grp in &sw.groups {
                    collect_element_tag_spans(&grp.children, tag_name, tpl_file, out);
                }
            }
            Node::DeferredBlock(def) => {
                collect_element_tag_spans(&def.children, tag_name, tpl_file, out);
            }
            _ => {}
        }
    }
}

fn collect_pipe_name_spans(
    nodes: &[Node],
    pipe_name: &str,
    tpl_file: &str,
    out: &mut Vec<SpanEditTarget>,
) {
    fn visit_ast_pipes(ast: &AST, pipe_name: &str, tpl_file: &str, out: &mut Vec<SpanEditTarget>) {
        match ast {
            AST::BindingPipe(bp) => {
                if bp.name == pipe_name {
                    out.push(SpanEditTarget {
                        file_path: tpl_file.to_owned(),
                        start: bp.name_span.start,
                        end: bp.name_span.end,
                        is_declaration: false,
                    });
                }
                visit_ast_pipes(&bp.exp, pipe_name, tpl_file, out);
                for a in &bp.args {
                    visit_ast_pipes(a, pipe_name, tpl_file, out);
                }
            }
            AST::Interpolation(i) => {
                for e in &i.expressions {
                    visit_ast_pipes(e, pipe_name, tpl_file, out);
                }
            }
            AST::PropertyRead(p) => visit_ast_pipes(&p.receiver, pipe_name, tpl_file, out),
            AST::SafePropertyRead(p) => visit_ast_pipes(&p.receiver, pipe_name, tpl_file, out),
            AST::Call(c) => {
                visit_ast_pipes(&c.receiver, pipe_name, tpl_file, out);
                for a in &c.args {
                    visit_ast_pipes(a, pipe_name, tpl_file, out);
                }
            }
            AST::Binary(b) => {
                visit_ast_pipes(&b.left, pipe_name, tpl_file, out);
                visit_ast_pipes(&b.right, pipe_name, tpl_file, out);
            }
            AST::Conditional(c) => {
                visit_ast_pipes(&c.condition, pipe_name, tpl_file, out);
                visit_ast_pipes(&c.true_exp, pipe_name, tpl_file, out);
                visit_ast_pipes(&c.false_exp, pipe_name, tpl_file, out);
            }
            AST::ParenthesizedExpression(p) => visit_ast_pipes(&p.expression, pipe_name, tpl_file, out),
            _ => {}
        }
    }

    for node in nodes {
        match node {
            Node::BoundText(bt) => visit_ast_pipes(&bt.value.ast, pipe_name, tpl_file, out),
            Node::Element(el) => {
                for inp in &el.inputs {
                    visit_ast_pipes(&inp.value.ast, pipe_name, tpl_file, out);
                }
                collect_pipe_name_spans(&el.children, pipe_name, tpl_file, out);
            }
            Node::ForLoopBlock(fl) => {
                visit_ast_pipes(&fl.expression.ast, pipe_name, tpl_file, out);
                collect_pipe_name_spans(&fl.children, pipe_name, tpl_file, out);
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    if let Some(e) = &br.expression {
                        visit_ast_pipes(&e.ast, pipe_name, tpl_file, out);
                    }
                    collect_pipe_name_spans(&br.children, pipe_name, tpl_file, out);
                }
            }
            Node::LetDeclaration(ld) => visit_ast_pipes(&ld.value.ast, pipe_name, tpl_file, out),
            Node::Template(tpl) => collect_pipe_name_spans(&tpl.children, pipe_name, tpl_file, out),
            _ => {}
        }
    }
}

fn find_directive_selector_literal_for_tag(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    tag_name: &str,
) -> Option<(String, usize, usize)> {
    let pot_dirs = compiler
        .get_template_type_checker()
        .get_potential_template_directives(
            component,
            crate::typecheck::api::GetPotentialAngularMetaOptions {
                include_external_module: true,
            },
        );
    let prog = compiler.get_current_program();
    for pd in pot_dirs {
        if pd.r#ref.file_path.ends_with(".d.ts") {
            continue;
        }
        if selector_matches_element_tag(pd.selector.as_deref(), tag_name)
            && let Some(sf) = prog.get_source_file(&pd.r#ref.file_path)
        {
            for cls in collect_classes_in_sf(sf) {
                if cls.name == pd.r#ref.name {
                    return find_decorator_prop_string_literal(sf, cls.node, "selector", tag_name);
                }
            }
        }
    }
    None
}

fn find_pipe_name_literal(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    pipe_name: &str,
) -> Option<(String, usize, usize)> {
    let pot_pipes = compiler
        .get_template_type_checker()
        .get_potential_pipes(component);
    let prog = compiler.get_current_program();
    for pp in pot_pipes {
        if pp.r#ref.file_path.ends_with(".d.ts") {
            continue;
        }
        if pp.name.as_deref() == Some(pipe_name)
            && let Some(sf) = prog.get_source_file(&pp.r#ref.file_path)
        {
            for cls in collect_classes_in_sf(sf) {
                if cls.name == pp.r#ref.name {
                    return find_decorator_prop_string_literal(sf, cls.node, "name", pipe_name);
                }
            }
        }
    }
    None
}

fn find_decorator_prop_string_literal(
    sf: P<SourceFile>,
    cls_node: P<TsNode>,
    prop_name: &str,
    expected_val: &str,
) -> Option<(String, usize, usize)> {
    let reflector = TypeScriptReflectionHost::syntactic();
    let decs = reflector.get_decorators_of_declaration(cls_node)?;
    for dec in decs {
        if let Some(args) = &dec.args
            && let Some(&first) = args.first()
            && first.kind() == Kind::ObjectLiteralExpression
        {
            for &prop in first.properties() {
                if prop.kind() == Kind::PropertyAssignment
                    && prop.name().map(|n| n.text()) == Some(prop_name)
                    && let Some(init) = prop.initializer()
                    && is_string_literal(init)
                    && init.text() == expected_val
                {
                    let s = node_start(init, Some(sf))? as usize + 1;
                    let e = (init.end().source_offset()? as usize).saturating_sub(1);
                    return Some((sf.file_name().to_owned(), s, e));
                }
            }
        }
    }
    None
}

fn find_decorator_alias_literal_near(
    sf: P<SourceFile>,
    decl_name_start: usize,
    alias_name: &str,
) -> Option<(usize, usize)> {
    let tight = find_tightest_node(sf, decl_name_start as u32)?;
    let member_decl = tight.parent()?;
    let mut found = None;
    fn walk_str(node: P<TsNode>, sf: P<SourceFile>, alias_name: &str, found: &mut Option<(usize, usize)>) {
        if found.is_some() {
            return;
        }
        if is_string_literal(node)
            && node.text() == alias_name
            && let (Some(s), Some(e)) = (node_start(node, Some(sf)), node.end().source_offset())
        {
            *found = Some((s as usize + 1, (e as usize).saturating_sub(1)));
            return;
        }
        node.for_each_child(&mut |c| {
            walk_str(c, sf, alias_name, found);
            found.is_some()
        });
    }
    walk_str(member_decl, sf, alias_name, &mut found);
    found
}

fn extract_pos(params: &Value) -> Option<(String, u32, u32)> {
    let uri = params.get("textDocument")?.get("uri")?.as_str()?;
    let abs = uri_to_fs_path(uri)?;
    let pos = params.get("position")?;
    let line = pos.get("line")?.as_u64()? as u32;
    let col = pos.get("character")?.as_u64()? as u32;
    Some((abs, line, col))
}
