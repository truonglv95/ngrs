//! 1:1 Rust port of `@angular/language-service/src/refactorings/`:
//! - `convert_to_signal_input` (individual `@Input()` + full class, safe + best-effort)
//! - `convert_to_signal_queries` (individual `@ViewChild`/`@ViewChildren`/`@ContentChild`/
//!   `@ContentChildren` + full class, safe + best-effort).
//!
//! Automatically rewrites the decorator property declaration(s) to `input()` / `input.required()`
//! or `viewChild()` / `viewChildren()` / `contentChild()` / `contentChildren()`, updates `@angular/core`
//! imports, and appends `()` to all value reads across `.ts` (`this.prop` -> `this.prop()`) and
//! component templates (`{{ prop }}` -> `{{ prop() }}`).

use std::collections::{HashMap, HashSet};

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::{Node, TemplateAttr};
use serde_json::{Map, Value, json};
use tsrs_ast::{
    Kind, Node as TsNode, SourceFile, is_binary_expression,
    is_call_expression, is_identifier, is_property_access_expression, is_property_declaration,
};
use tsrs_core::P;

use crate::core::NgCompiler;
use crate::metadata::is_external_resource;
use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use crate::typecheck::api::OptimizeFor;
use crate::util::node_start;

use super::overlay_fs::{OverlayFileSystem, fs_path_to_uri, span_to_lsp_range};
use super::utils::{find_tightest_node, get_parent_class_declaration, is_typescript_file};

#[derive(Debug, Clone)]
pub(crate) struct DecoratorInputField {
    pub(crate) prop_node: P<TsNode>,
    pub(crate) prop_name: String,
    pub(crate) alias: Option<String>,
    pub(crate) required: bool,
    pub(crate) transform_expr: Option<String>,
    pub(crate) type_ann: Option<String>,
    pub(crate) init_expr: Option<String>,
    pub(crate) has_definite_bang: bool,
    pub(crate) has_writes_in_class: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct DecoratorQueryField {
    pub(crate) prop_node: P<TsNode>,
    pub(crate) prop_name: String,
    pub(crate) decorator_name: String, // ViewChild | ViewChildren | ContentChild | ContentChildren
    pub(crate) locator_arg: String,
    pub(crate) read_opt: Option<String>,
    pub(crate) descendants_opt: Option<String>,
    pub(crate) type_ann: Option<String>,
    pub(crate) has_definite_bang: bool,
    pub(crate) has_writes_in_class: bool,
}

/// Computes all applicable Angular Signal Refactoring `CodeAction`s (`refactor.rewrite`) at `[start_off, end_off]`.
pub fn compute_refactoring_code_actions(
    compiler: &mut NgCompiler,
    fs: &OverlayFileSystem,
    abs_path: &str,
    start_off: usize,
) -> Vec<Value> {
    if !is_typescript_file(abs_path) {
        return Vec::new();
    }
    let norm = abs_path.replace('\\', "/");
    let prog = compiler.get_current_program();
    let Some(sf) = prog
        .get_source_file(&norm)
        .or_else(|| prog.get_source_file(abs_path))
    else {
        return Vec::new();
    };
    let Some(tightest) = find_tightest_node(sf, start_off as u32) else {
        return Vec::new();
    };
    let Some(class_decl) = get_parent_class_declaration(tightest) else {
        return Vec::new();
    };
    if !matches!(
        compiler.get_meta(&class_decl),
        Some(crate::core::CompiledClassMetadata::Directive(_))
    ) {
        return Vec::new();
    }

    let all_inputs = extract_decorator_inputs_in_class(sf, &class_decl);
    let all_queries = extract_decorator_queries_in_class(sf, &class_decl);

    let enclosing_prop = find_enclosing_property_decl(tightest);
    let mut actions = Vec::new();

    // 1. Individual `@Input()` field under cursor
    if let Some(prop_node) = enclosing_prop
        && let Some(inp) = all_inputs.iter().find(|i| i.prop_node == prop_node)
    {
        if !inp.has_writes_in_class {
            if let Some(edit) = build_signal_input_workspace_edit(
                compiler,
                fs,
                sf,
                &class_decl,
                std::slice::from_ref(inp),
            ) {
                actions.push(json!({
                    "title": format!("Convert '@Input() {}' to a signal input", inp.prop_name),
                    "kind": "refactor.rewrite",
                    "data": { "refactorId": "convert-field-to-signal-input" },
                    "edit": edit
                }));
            }
        }
        if let Some(edit) = build_signal_input_workspace_edit(
            compiler,
            fs,
            sf,
            &class_decl,
            std::slice::from_ref(inp),
        ) {
            actions.push(json!({
                "title": format!("Convert '@Input() {}' to a signal input (best-effort, forceful)", inp.prop_name),
                "kind": "refactor.rewrite",
                "data": { "refactorId": "convert-field-to-signal-input-best-effort" },
                "edit": edit
            }));
        }
    }

    // 2. Full-class `@Input()`s refactoring (available on class header or when >= 1 `@Input` exists)
    if !all_inputs.is_empty() {
        let safe_inputs: Vec<DecoratorInputField> = all_inputs
            .iter()
            .filter(|i| !i.has_writes_in_class)
            .cloned()
            .collect();
        if !safe_inputs.is_empty()
            && let Some(edit) =
                build_signal_input_workspace_edit(compiler, fs, sf, &class_decl, &safe_inputs)
        {
            actions.push(json!({
                "title": format!("Convert all @Input()s of '{}' to signal inputs", class_decl.name),
                "kind": "refactor.rewrite",
                "data": { "refactorId": "convert-full-class-to-signal-inputs" },
                "edit": edit
            }));
        }
        if let Some(edit) =
            build_signal_input_workspace_edit(compiler, fs, sf, &class_decl, &all_inputs)
        {
            actions.push(json!({
                "title": format!("Convert all @Input()s of '{}' to signal inputs (best-effort, forceful)", class_decl.name),
                "kind": "refactor.rewrite",
                "data": { "refactorId": "convert-full-class-to-signal-inputs-best-effort" },
                "edit": edit
            }));
        }
    }

    // 3. Individual `@ViewChild` / `@ViewChildren` / `@ContentChild` / `@ContentChildren` query under cursor
    if let Some(prop_node) = enclosing_prop
        && let Some(q) = all_queries.iter().find(|q| q.prop_node == prop_node)
    {
        if !q.has_writes_in_class
            && let Some(edit) = build_signal_query_workspace_edit(
                compiler,
                fs,
                sf,
                &class_decl,
                std::slice::from_ref(q),
            )
        {
            actions.push(json!({
                "title": format!("Convert '@{}() {}' to a signal query", q.decorator_name, q.prop_name),
                "kind": "refactor.rewrite",
                "data": { "refactorId": "convert-field-to-signal-query" },
                "edit": edit
            }));
        }
        if let Some(edit) = build_signal_query_workspace_edit(
            compiler,
            fs,
            sf,
            &class_decl,
            std::slice::from_ref(q),
        ) {
            actions.push(json!({
                "title": format!("Convert '@{}() {}' to a signal query (best-effort, forceful)", q.decorator_name, q.prop_name),
                "kind": "refactor.rewrite",
                "data": { "refactorId": "convert-field-to-signal-query-best-effort" },
                "edit": edit
            }));
        }
    }

    // 4. Full-class signal queries refactoring
    if !all_queries.is_empty() {
        let safe_queries: Vec<DecoratorQueryField> = all_queries
            .iter()
            .filter(|q| !q.has_writes_in_class)
            .cloned()
            .collect();
        if !safe_queries.is_empty()
            && let Some(edit) =
                build_signal_query_workspace_edit(compiler, fs, sf, &class_decl, &safe_queries)
        {
            actions.push(json!({
                "title": format!("Convert all queries of '{}' to signal queries", class_decl.name),
                "kind": "refactor.rewrite",
                "data": { "refactorId": "convert-full-class-to-signal-queries" },
                "edit": edit
            }));
        }
        if let Some(edit) =
            build_signal_query_workspace_edit(compiler, fs, sf, &class_decl, &all_queries)
        {
            actions.push(json!({
                "title": format!("Convert all queries of '{}' to signal queries (best-effort, forceful)", class_decl.name),
                "kind": "refactor.rewrite",
                "data": { "refactorId": "convert-full-class-to-signal-queries-best-effort" },
                "edit": edit
            }));
        }
    }

    actions
}

fn find_enclosing_property_decl(mut node: P<TsNode>) -> Option<P<TsNode>> {
    loop {
        if node.kind() == Kind::Block {
            return None;
        }
        if is_property_declaration(node) {
            return Some(node);
        }
        node = node.parent()?;
    }
}

pub(crate) fn extract_decorator_inputs_in_class(
    sf: P<SourceFile>,
    class_decl: &ClassDeclaration,
) -> Vec<DecoratorInputField> {
    let reflector = TypeScriptReflectionHost::syntactic();
    let src = sf.text();
    let mut out = Vec::new();

    for &member in class_decl.node.members() {
        if !is_property_declaration(member) {
            continue;
        }
        let Some(decs) = reflector.get_decorators_of_declaration(member) else {
            continue;
        };
        let Some(inp_dec) = decs.iter().find(|d| d.name == "Input") else {
            continue;
        };
        let Some(name_node) = member.name() else {
            continue;
        };
        let prop_name = name_node.text().to_owned();

        let mut alias = None;
        let mut required = false;
        let mut transform_expr = None;

        if let Some(args) = &inp_dec.args
            && let Some(&arg0) = args.first()
        {
            if arg0.kind() == Kind::StringLiteral {
                alias = Some(arg0.text().to_owned());
            } else if arg0.kind() == Kind::ObjectLiteralExpression {
                for &p in arg0.properties() {
                    if p.kind() == Kind::PropertyAssignment {
                        let k = p.name().map(|n| n.text()).unwrap_or("");
                        if let Some(init) = p.initializer() {
                            if k == "alias" && init.kind() == Kind::StringLiteral {
                                alias = Some(init.text().to_owned());
                            } else if k == "required" && init.kind() == Kind::TrueKeyword {
                                required = true;
                            } else if k == "transform"
                                && let (Some(s), Some(e)) =
                                    (node_start(init, Some(sf)), init.end().source_offset())
                            {
                                transform_expr =
                                    src.get(s as usize..e as usize).map(str::to_owned);
                            }
                        }
                    }
                }
            }
        }

        let name_end = name_node.end().source_offset().unwrap_or(0) as usize;
        let has_definite_bang = src.get(name_end..).is_some_and(|s| s.trim_start().starts_with('!'));
        let type_ann = member.type_node().and_then(|t| {
            let s = node_start(t, Some(sf))? as usize;
            let e = t.end().source_offset()? as usize;
            src.get(s..e).map(|txt| txt.trim().to_owned())
        });
        let init_expr = member.initializer().and_then(|ini| {
            let s = node_start(ini, Some(sf))? as usize;
            let e = ini.end().source_offset()? as usize;
            src.get(s..e).map(|txt| txt.trim().to_owned())
        });

        let has_writes_in_class = class_has_write_to_this_prop(class_decl.node, &prop_name);

        out.push(DecoratorInputField {
            prop_node: member,
            prop_name,
            alias,
            required,
            transform_expr,
            type_ann,
            init_expr,
            has_definite_bang,
            has_writes_in_class,
        });
    }
    out
}

pub(crate) fn extract_decorator_queries_in_class(
    sf: P<SourceFile>,
    class_decl: &ClassDeclaration,
) -> Vec<DecoratorQueryField> {
    let reflector = TypeScriptReflectionHost::syntactic();
    let src = sf.text();
    let mut out = Vec::new();

    for &member in class_decl.node.members() {
        if !is_property_declaration(member) {
            continue;
        }
        let Some(decs) = reflector.get_decorators_of_declaration(member) else {
            continue;
        };
        let Some(q_dec) = decs.iter().find(|d| {
            matches!(
                d.name.as_str(),
                "ViewChild" | "ViewChildren" | "ContentChild" | "ContentChildren"
            )
        }) else {
            continue;
        };
        let Some(args) = &q_dec.args else {
            continue;
        };
        let Some(&locator) = args.first() else {
            continue;
        };
        let Some(loc_s) = node_start(locator, Some(sf)) else {
            continue;
        };
        let Some(loc_e) = locator.end().source_offset() else {
            continue;
        };
        let locator_arg = src[loc_s as usize..loc_e as usize].trim().to_owned();

        let mut read_opt = None;
        let mut descendants_opt = None;
        if let Some(&opts_node) = args.get(1)
            && opts_node.kind() == Kind::ObjectLiteralExpression
        {
            for &p in opts_node.properties() {
                if p.kind() == Kind::PropertyAssignment {
                    let k = p.name().map(|n| n.text()).unwrap_or("");
                    if let Some(init) = p.initializer()
                        && let (Some(s), Some(e)) =
                            (node_start(init, Some(sf)), init.end().source_offset())
                    {
                        let slice = src[s as usize..e as usize].trim().to_owned();
                        if k == "read" {
                            read_opt = Some(slice);
                        } else if k == "descendants" {
                            descendants_opt = Some(slice);
                        }
                    }
                }
            }
        }

        let Some(name_node) = member.name() else {
            continue;
        };
        let prop_name = name_node.text().to_owned();
        let name_end = name_node.end().source_offset().unwrap_or(0) as usize;
        let has_definite_bang = src.get(name_end..).is_some_and(|s| s.trim_start().starts_with('!'));
        let type_ann = member.type_node().and_then(|t| {
            let s = node_start(t, Some(sf))? as usize;
            let e = t.end().source_offset()? as usize;
            src.get(s..e).map(|txt| {
                // Unwrap `QueryList<T>` -> `T` for `viewChildren`/`contentChildren`
                let trimmed = txt.trim();
                if let Some(inner) = trimmed
                    .strip_prefix("QueryList<")
                    .and_then(|r| r.strip_suffix('>'))
                {
                    inner.trim().to_owned()
                } else {
                    trimmed
                        .trim_end_matches("| undefined")
                        .trim_end_matches("| null")
                        .trim()
                        .to_owned()
                }
            })
        });

        let has_writes_in_class = class_has_write_to_this_prop(class_decl.node, &prop_name);

        out.push(DecoratorQueryField {
            prop_node: member,
            prop_name,
            decorator_name: q_dec.name.clone(),
            locator_arg,
            read_opt,
            descendants_opt,
            type_ann,
            has_definite_bang,
            has_writes_in_class,
        });
    }
    out
}

fn build_signal_input_workspace_edit(
    compiler: &mut NgCompiler,
    fs: &OverlayFileSystem,
    sf: P<SourceFile>,
    class_decl: &ClassDeclaration,
    fields: &[DecoratorInputField],
) -> Option<Value> {
    if fields.is_empty() {
        return None;
    }
    let ts_file = sf.file_name().to_owned();
    let ts_text = sf.text();
    let mut edits_by_file: HashMap<String, Vec<(usize, usize, String)>> = HashMap::new();

    // 1. Add `input` to `@angular/core` import if missing
    if let Some(imp_edit) = ensure_core_named_import(sf, &["input"]) {
        edits_by_file
            .entry(ts_file.clone())
            .or_default()
            .push(imp_edit);
    }

    let mut migrated_names = HashSet::new();
    for f in fields {
        migrated_names.insert(f.prop_name.clone());
        let start = node_start(f.prop_node, Some(sf))? as usize;
        let end = f.prop_node.end().source_offset()? as usize;

        let mut opts_parts = Vec::new();
        if let Some(al) = &f.alias {
            opts_parts.push(format!("alias: '{al}'"));
        }
        if let Some(tr) = &f.transform_expr {
            opts_parts.push(format!("transform: {tr}"));
        }
        let opts_str = if opts_parts.is_empty() {
            String::new()
        } else {
            format!("{{ {} }}", opts_parts.join(", "))
        };

        let generic = f
            .type_ann
            .as_deref()
            .map(|t| format!("<{t}>"))
            .unwrap_or_default();

        let rhs = if f.required {
            format!("input.required{generic}({opts_str})")
        } else if let Some(init) = &f.init_expr {
            if opts_str.is_empty() {
                format!("input{generic}({init})")
            } else {
                format!("input{generic}({init}, {opts_str})")
            }
        } else if opts_str.is_empty() {
            let _ = f.has_definite_bang;
            format!("input{generic}()")
        } else {
            format!("input{generic}(undefined, {opts_str})")
        };

        let replacement = format!("readonly {} = {rhs};", f.prop_name);
        edits_by_file
            .entry(ts_file.clone())
            .or_default()
            .push((start, end, replacement));
    }

    // 2. Append `()` to all `this.<prop>` reads in the class AND `<prop>` reads in templates!
    append_signal_call_parens_for_members(
        compiler,
        sf,
        class_decl,
        &migrated_names,
        &mut edits_by_file,
    );

    materialize_workspace_edit(&edits_by_file, ts_text, &ts_file, fs)
}

fn build_signal_query_workspace_edit(
    compiler: &mut NgCompiler,
    fs: &OverlayFileSystem,
    sf: P<SourceFile>,
    class_decl: &ClassDeclaration,
    fields: &[DecoratorQueryField],
) -> Option<Value> {
    if fields.is_empty() {
        return None;
    }
    let ts_file = sf.file_name().to_owned();
    let ts_text = sf.text();
    let mut edits_by_file: HashMap<String, Vec<(usize, usize, String)>> = HashMap::new();

    let mut needed_fns = Vec::new();
    for q in fields {
        let fn_name = match q.decorator_name.as_str() {
            "ViewChild" => "viewChild",
            "ViewChildren" => "viewChildren",
            "ContentChild" => "contentChild",
            _ => "contentChildren",
        };
        if !needed_fns.contains(&fn_name) {
            needed_fns.push(fn_name);
        }
    }
    if let Some(imp_edit) = ensure_core_named_import(sf, &needed_fns) {
        edits_by_file
            .entry(ts_file.clone())
            .or_default()
            .push(imp_edit);
    }

    let mut migrated_names = HashSet::new();
    for q in fields {
        migrated_names.insert(q.prop_name.clone());
        let start = node_start(q.prop_node, Some(sf))? as usize;
        let end = q.prop_node.end().source_offset()? as usize;

        let fn_name = match q.decorator_name.as_str() {
            "ViewChild" => "viewChild",
            "ViewChildren" => "viewChildren",
            "ContentChild" => "contentChild",
            _ => "contentChildren",
        };
        let is_plural = fn_name.ends_with("Children");
        let req_suffix = if !is_plural && q.has_definite_bang {
            ".required"
        } else {
            ""
        };
        let generic = q
            .type_ann
            .as_deref()
            .filter(|t| !t.is_empty() && Some(*t) != Some(q.locator_arg.as_str()))
            .map(|t| format!("<{t}>"))
            .unwrap_or_default();

        let mut opts = Vec::new();
        if let Some(r) = &q.read_opt {
            opts.push(format!("read: {r}"));
        }
        if let Some(d) = &q.descendants_opt {
            opts.push(format!("descendants: {d}"));
        }
        let args = if opts.is_empty() {
            q.locator_arg.clone()
        } else {
            format!("{}, {{ {} }}", q.locator_arg, opts.join(", "))
        };

        let replacement = format!("readonly {} = {fn_name}{req_suffix}{generic}({args});", q.prop_name);
        edits_by_file
            .entry(ts_file.clone())
            .or_default()
            .push((start, end, replacement));
    }

    append_signal_call_parens_for_members(
        compiler,
        sf,
        class_decl,
        &migrated_names,
        &mut edits_by_file,
    );

    materialize_workspace_edit(&edits_by_file, ts_text, &ts_file, fs)
}

pub(crate) fn append_signal_call_parens_for_members(
    compiler: &mut NgCompiler,
    sf: P<SourceFile>,
    class_decl: &ClassDeclaration,
    names: &HashSet<String>,
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    let ts_file = sf.file_name().to_owned();

    // A. Walk `this.<prop>` in class methods/getters/initializers
    fn visit_ts(
        node: P<TsNode>,
        sf: P<SourceFile>,
        names: &HashSet<String>,
        ts_file: &str,
        edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
    ) {
        if is_property_access_expression(node) {
            let pa = node.as_property_access_expression();
            if pa.expression.kind() == Kind::ThisKeyword && names.contains(pa.name().text()) {
                // Skip if already called `this.prop()` or on LHS of assignment `this.prop = ...`
                let already_called = node.parent().is_some_and(|p| {
                    is_call_expression(p) && p.as_call_expression().expression == node
                });
                let is_lhs_write = node.parent().is_some_and(|p| {
                    is_binary_expression(p)
                        && p.as_binary_expression().left == node
                        && p.as_binary_expression().operator_token.kind() == Kind::EqualsToken
                });
                if !already_called
                    && !is_lhs_write
                    && let Some(end) = pa.name().end().source_offset()
                {
                    edits_by_file.entry(ts_file.to_owned()).or_default().push((
                        end as usize,
                        end as usize,
                        "()".to_owned(),
                    ));
                }
            }
        }
        node.for_each_child(&mut |c| {
            visit_ts(c, sf, names, ts_file, edits_by_file);
            false
        });
    }
    visit_ts(class_decl.node, sf, names, &ts_file, edits_by_file);

    // B. Walk component template (inline or external `.html`) + host bindings!
    if let Some(res) = compiler.get_directive_resources(class_decl) {
        let tpl_file = res
            .template
            .as_ref()
            .and_then(|t| {
                if is_external_resource(t) {
                    t.path.as_ref().map(|p| p.as_str().to_owned())
                } else {
                    Some(ts_file.clone())
                }
            })
            .unwrap_or_else(|| ts_file.clone());

        if let Some(nodes) = compiler
            .get_template_type_checker()
            .get_template(class_decl, OptimizeFor::SingleFile)
        {
            collect_template_signal_call_inserts(&nodes, names, &tpl_file, edits_by_file);
        }
        if let Some(host_el) = compiler
            .get_template_type_checker()
            .get_host_element(class_decl, OptimizeFor::SingleFile)
        {
            collect_template_signal_call_inserts(
                &[Node::HostElement(host_el)],
                names,
                &ts_file,
                edits_by_file,
            );
        }
    }
}

fn collect_template_signal_call_inserts(
    nodes: &[Node],
    names: &HashSet<String>,
    file_path: &str,
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    fn visit_expr_reads(
        expr: &AST,
        parent_is_call_callee: bool,
        names: &HashSet<String>,
        file_path: &str,
        edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
    ) {
        match expr {
            AST::PropertyRead(p) => {
                if matches!(p.receiver.as_ref(), AST::ImplicitReceiver(_) | AST::ThisReceiver(_))
                    && names.contains(&p.name)
                    && !parent_is_call_callee
                {
                    edits_by_file
                        .entry(file_path.to_owned())
                        .or_default()
                        .push((p.name_span.end, p.name_span.end, "()".to_owned()));
                }
                visit_expr_reads(&p.receiver, false, names, file_path, edits_by_file);
            }
            AST::SafePropertyRead(p) => {
                visit_expr_reads(&p.receiver, false, names, file_path, edits_by_file);
            }
            AST::Call(c) => {
                visit_expr_reads(&c.receiver, true, names, file_path, edits_by_file);
                for a in &c.args {
                    visit_expr_reads(a, false, names, file_path, edits_by_file);
                }
            }
            AST::SafeCall(c) => {
                visit_expr_reads(&c.receiver, true, names, file_path, edits_by_file);
                for a in &c.args {
                    visit_expr_reads(a, false, names, file_path, edits_by_file);
                }
            }
            AST::Interpolation(i) => {
                for e in &i.expressions {
                    visit_expr_reads(e, false, names, file_path, edits_by_file);
                }
            }
            AST::BindingPipe(bp) => {
                visit_expr_reads(&bp.exp, false, names, file_path, edits_by_file);
                for a in &bp.args {
                    visit_expr_reads(a, false, names, file_path, edits_by_file);
                }
            }
            AST::Binary(b) => {
                visit_expr_reads(&b.left, false, names, file_path, edits_by_file);
                visit_expr_reads(&b.right, false, names, file_path, edits_by_file);
            }
            AST::Conditional(c) => {
                visit_expr_reads(&c.condition, false, names, file_path, edits_by_file);
                visit_expr_reads(&c.true_exp, false, names, file_path, edits_by_file);
                visit_expr_reads(&c.false_exp, false, names, file_path, edits_by_file);
            }
            AST::PrefixNot(p) => {
                visit_expr_reads(&p.expression, false, names, file_path, edits_by_file)
            }
            AST::NonNullAssert(n) => {
                visit_expr_reads(&n.expression, false, names, file_path, edits_by_file)
            }
            AST::ParenthesizedExpression(p) => {
                visit_expr_reads(&p.expression, false, names, file_path, edits_by_file)
            }
            _ => {}
        }
    }

    for node in nodes {
        match node {
            Node::HostElement(h) => {
                for b in &h.bindings {
                    visit_expr_reads(&b.value.ast, false, names, file_path, edits_by_file);
                }
                for l in &h.listeners {
                    visit_expr_reads(&l.handler.ast, false, names, file_path, edits_by_file);
                }
            }
            Node::BoundText(bt) => {
                visit_expr_reads(&bt.value.ast, false, names, file_path, edits_by_file);
            }
            Node::Element(el) => {
                for inp in &el.inputs {
                    visit_expr_reads(&inp.value.ast, false, names, file_path, edits_by_file);
                }
                for ev in &el.outputs {
                    visit_expr_reads(&ev.handler.ast, false, names, file_path, edits_by_file);
                }
                collect_template_signal_call_inserts(&el.children, names, file_path, edits_by_file);
            }
            Node::ForLoopBlock(fl) => {
                visit_expr_reads(&fl.expression.ast, false, names, file_path, edits_by_file);
                if let Some(tb) = &fl.track_by {
                    visit_expr_reads(&tb.ast, false, names, file_path, edits_by_file);
                }
                collect_template_signal_call_inserts(&fl.children, names, file_path, edits_by_file);
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    if let Some(e) = &br.expression {
                        visit_expr_reads(&e.ast, false, names, file_path, edits_by_file);
                    }
                    collect_template_signal_call_inserts(
                        &br.children,
                        names,
                        file_path,
                        edits_by_file,
                    );
                }
            }
            Node::LetDeclaration(ld) => {
                visit_expr_reads(&ld.value.ast, false, names, file_path, edits_by_file);
            }
            Node::SwitchBlock(sw) => {
                visit_expr_reads(&sw.expression.ast, false, names, file_path, edits_by_file);
                for g in &sw.groups {
                    for c in &g.cases {
                        if let Some(e) = &c.expression {
                            visit_expr_reads(&e.ast, false, names, file_path, edits_by_file);
                        }
                    }
                    collect_template_signal_call_inserts(
                        &g.children,
                        names,
                        file_path,
                        edits_by_file,
                    );
                }
            }
            Node::Template(tpl) => {
                for ta in &tpl.template_attrs {
                    if let TemplateAttr::Bound(b) = ta {
                        visit_expr_reads(&b.value.ast, false, names, file_path, edits_by_file);
                    }
                }
                for inp in &tpl.inputs {
                    visit_expr_reads(&inp.value.ast, false, names, file_path, edits_by_file);
                }
                for ev in &tpl.outputs {
                    visit_expr_reads(&ev.handler.ast, false, names, file_path, edits_by_file);
                }
                collect_template_signal_call_inserts(&tpl.children, names, file_path, edits_by_file);
            }
            _ => {}
        }
    }
}

fn class_has_write_to_this_prop(cls_node: P<TsNode>, prop_name: &str) -> bool {
    let mut found = false;
    fn walk(node: P<TsNode>, prop_name: &str, found: &mut bool) {
        if *found {
            return;
        }
        if is_binary_expression(node) {
            let bin = node.as_binary_expression();
            if matches!(
                bin.operator_token.kind(),
                Kind::EqualsToken
                    | Kind::PlusEqualsToken
                    | Kind::MinusEqualsToken
            ) && is_property_access_expression(bin.left)
            {
                let pa = bin.left.as_property_access_expression();
                if pa.expression.kind() == Kind::ThisKeyword && pa.name().text() == prop_name {
                    *found = true;
                    return;
                }
            }
        }
        node.for_each_child(&mut |c| {
            walk(c, prop_name, found);
            *found
        });
    }
    walk(cls_node, prop_name, &mut found);
    found
}

pub(crate) fn ensure_core_named_import(
    sf: P<SourceFile>,
    symbols_to_add: &[&str],
) -> Option<(usize, usize, String)> {
    let src = sf.text();
    for &stmt in sf.statements().nodes() {
        if stmt.kind() == Kind::ImportDeclaration
            && let Some(spec) = stmt.module_specifier()
            && spec.text() == "@angular/core"
            && let Some(clause) = stmt.as_import_declaration().import_clause
            && let Some(named) = clause.as_import_clause().named_bindings
            && named.kind() == Kind::NamedImports
        {
            let existing: Vec<&str> = named
                .as_named_imports()
                .elements
                .nodes()
                .iter()
                .filter_map(|el| {
                    let n = el.name()?;
                    if is_identifier(n) {
                        Some(n.text())
                    } else {
                        None
                    }
                })
                .collect();
            let missing: Vec<&str> = symbols_to_add
                .iter()
                .copied()
                .filter(|s| !existing.contains(s))
                .collect();
            if missing.is_empty() {
                return None;
            }
            let end = named.end().source_offset()? as usize;
            let insert_at = src[..end].rfind('}')?;
            let prefix = if existing.is_empty() { "" } else { ", " };
            return Some((insert_at, insert_at, format!("{prefix}{}", missing.join(", "))));
        }
    }
    Some((
        0,
        0,
        format!("import {{ {} }} from '@angular/core';\n", symbols_to_add.join(", ")),
    ))
}

fn materialize_workspace_edit(
    edits_by_file: &HashMap<String, Vec<(usize, usize, String)>>,
    primary_ts_text: &str,
    primary_ts_file: &str,
    fs: &OverlayFileSystem,
) -> Option<Value> {
    let mut changes = Map::new();
    for (file, raw_edits) in edits_by_file {
        let mut deduped = raw_edits.clone();
        deduped.sort_by_key(|e| (e.0, e.1));
        deduped.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1 && a.2 == b.2);

        let text_cow = if file == primary_ts_file {
            Some(primary_ts_text.to_owned())
        } else {
            fs.get_text(file)
        };
        let Some(txt) = text_cow else {
            continue;
        };
        let lsp_edits: Vec<Value> = deduped
            .into_iter()
            .map(|(s, e, new_t)| {
                json!({
                    "range": span_to_lsp_range(&txt, s, e),
                    "newText": new_t
                })
            })
            .collect();
        if !lsp_edits.is_empty() {
            changes.insert(fs_path_to_uri(file), Value::Array(lsp_edits));
        }
    }
    (!changes.is_empty()).then(|| json!({ "changes": Value::Object(changes) }))
}
