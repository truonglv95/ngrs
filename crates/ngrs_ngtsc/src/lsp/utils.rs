//! Shared TypeScript AST, `NgCompiler`, `TemplateTypeChecker`, JSDoc, and type-formatting utilities
//! for `ngrs lsp` (mirrors `@angular/language-service/src/utils/`).

use std::sync::Arc;

use ngrs_compiler::render3::r3_ast;
use tsrs_ast::{
    Kind, Node, SourceFile, Symbol as TsSymbol, get_source_file_of_node, is_class_declaration,
};
use tsrs_checker::{Checker, Signature, SignatureKind, Type as TsType};
use tsrs_compiler::{Context as TsCompilerContext, Program};
use tsrs_core::P;

use crate::core::NgCompiler;
use crate::docs::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags};
use crate::docs::type_extractor::{
    BASE_DOC_TYPE_FORMAT_FLAGS, extract_resolved_type_string, format_type_no_truncation,
};
use crate::metadata::is_external_resource;
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{OptimizeFor, TcbLocation};
use crate::util::{get_token_at_position, node_start};

/// Component/directive declaration paired with its active template or host-binding AST nodes.
///
/// Mirrors `TypeCheckInfo` in `@angular/language-service/src/utils/index.ts`.
#[derive(Clone)]
pub struct TypeCheckInfo {
    pub nodes: Arc<[r3_ast::Node]>,
    pub declaration: ClassDeclaration,
    pub is_host: bool,
}

/// Identifies an external `templateUrl`, `styleUrl`, or `styleUrls` string literal under the cursor.
#[derive(Debug, Clone)]
pub struct ResourceUrlTarget {
    pub literal_start: usize,
    pub literal_end: usize,
    pub raw_specifier: String,
    pub resolved_path: Option<String>,
    pub is_template: bool,
}

#[inline]
#[allow(clippy::case_sensitive_file_extension_comparisons)]
pub fn is_typescript_file(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    (lower.ends_with(".ts") || lower.ends_with(".mts") || lower.ends_with(".cts"))
        && !lower.ends_with(".d.ts")
}

/// Finds the tightest TypeScript AST node containing `position` (`0`-based byte offset).
///
/// Mirrors `findTightestNode` in `@angular/language-service/src/utils/ts_utils.ts`.
pub fn find_tightest_node(sf: P<SourceFile>, position: u32) -> Option<P<Node>> {
    fn walk(node: P<Node>, sf: P<SourceFile>, position: u32) -> Option<P<Node>> {
        let start = node_start(node, Some(sf)).or_else(|| node.pos().source_offset())?;
        let end = node.end().source_offset()?;
        if position < start || position > end {
            return None;
        }
        let mut child_match = None;
        node.for_each_child(&mut |child| {
            if let Some(m) = walk(child, sf, position) {
                child_match = Some(m);
                return true;
            }
            false
        });
        Some(child_match.unwrap_or(node))
    }

    walk(sf.as_node(), sf, position)
}

/// Walks parent pointers from `node` to find the enclosing named `ClassDeclaration`.
///
/// Mirrors `getParentClassDeclaration` in `@angular/language-service/src/utils/ts_utils.ts`.
pub fn get_parent_class_declaration(mut node: P<Node>) -> Option<ClassDeclaration> {
    loop {
        if is_class_declaration(node)
            && let Some(cls) = ClassDeclaration::try_from_node(node)
        {
            return Some(cls);
        }
        node = node.parent()?;
    }
}

/// Collects all named `ClassDeclaration`s inside `sf` in source order.
pub fn collect_classes_in_sf(sf: P<SourceFile>) -> Vec<ClassDeclaration> {
    let mut out = Vec::new();
    fn visit(node: P<Node>, out: &mut Vec<ClassDeclaration>) {
        if is_class_declaration(node)
            && let Some(cls) = ClassDeclaration::try_from_node(node)
        {
            out.push(cls);
        }
        node.for_each_child(&mut |child| {
            visit(child, out);
            false
        });
    }
    visit(sf.as_node(), &mut out);
    out
}

/// Resolves `(nodes, ClassDeclaration)` at `position` (`0`-based byte offset in `file_name`)
/// for external `.html` templates, inline `.ts` templates, AND `@Directive`/`@Component` host
/// bindings (`host: { ... }`, `@HostBinding`, `@HostListener`).
///
/// Mirrors `getTypeCheckInfoAtPosition` in `@angular/language-service/src/utils/index.ts`.
pub fn get_type_check_info_at_position(
    compiler: &mut NgCompiler,
    file_name: &str,
    position: usize,
) -> Option<TypeCheckInfo> {
    let norm = file_name.replace('\\', "/");
    if is_typescript_file(&norm) {
        let prog = compiler.get_current_program();
        let sf = prog
            .get_source_file(&norm)
            .or_else(|| prog.get_source_file(file_name))?;
        let tightest = find_tightest_node(sf, position as u32)?;
        let class_decl = get_parent_class_declaration(tightest)?;
        let resources = compiler.get_directive_resources(&class_decl)?;

        if let Some(tpl_res) = &resources.template
            && !is_external_resource(tpl_res)
        {
            let tpl_start =
                node_start(tpl_res.node, Some(sf)).or_else(|| tpl_res.node.pos().source_offset())?
                    as usize;
            let tpl_end = tpl_res.node.end().source_offset()? as usize;
            if position >= tpl_start && position <= tpl_end {
                let nodes = compiler
                    .get_template_type_checker()
                    .get_template(&class_decl, OptimizeFor::SingleFile)?;
                return Some(TypeCheckInfo {
                    nodes,
                    declaration: class_decl,
                    is_host: false,
                });
            }
        }

        if let Some(host_bindings) = &resources.host_bindings {
            let expr_start =
                node_start(tightest, Some(sf)).or_else(|| tightest.pos().source_offset())?;
            let expr_end = tightest.end().source_offset()?;
            for binding in host_bindings {
                if !is_external_resource(binding) {
                    let b_start = node_start(binding.node, Some(sf))
                        .or_else(|| binding.node.pos().source_offset())
                        .unwrap_or(0);
                    let b_end = binding.node.end().source_offset().unwrap_or(0);
                    if expr_start >= b_start && expr_end <= b_end {
                        let host_el = compiler
                            .get_template_type_checker()
                            .get_host_element(&class_decl, OptimizeFor::SingleFile)?;
                        let nodes: Arc<[r3_ast::Node]> =
                            Arc::from(vec![r3_ast::Node::HostElement(host_el)]);
                        return Some(TypeCheckInfo {
                            nodes,
                            declaration: class_decl,
                            is_host: true,
                        });
                    }
                }
            }
        }

        None
    } else {
        get_first_component_for_template_file(compiler, &norm)
            .or_else(|| get_first_component_for_template_file(compiler, file_name))
    }
}

/// Returns the deterministic primary component referencing external `template_file`.
///
/// Mirrors `getFirstComponentForTemplateFile` in `@angular/language-service/src/utils/index.ts`.
pub fn get_first_component_for_template_file(
    compiler: &mut NgCompiler,
    template_file: &str,
) -> Option<TypeCheckInfo> {
    let decl_nodes = compiler.get_components_with_template_file(template_file);
    let mut classes: Vec<ClassDeclaration> = decl_nodes
        .into_iter()
        .filter_map(ClassDeclaration::try_from_node)
        .collect();

    classes.sort_by(|a, b| {
        let a_file = get_source_file_of_node(a.node)
            .map(|sf| sf.file_name().to_owned())
            .unwrap_or_else(|| a.source_file_path.clone());
        let b_file = get_source_file_of_node(b.node)
            .map(|sf| sf.file_name().to_owned())
            .unwrap_or_else(|| b.source_file_path.clone());
        match a_file.cmp(&b_file) {
            std::cmp::Ordering::Equal => {
                let a_pos = a.node.pos().source_offset().unwrap_or(0);
                let b_pos = b.node.pos().source_offset().unwrap_or(0);
                b_pos.cmp(&a_pos)
            }
            ord => ord,
        }
    });

    let ttc = compiler.get_template_type_checker();
    for cls in classes {
        if let Some(nodes) = ttc.get_template(&cls, OptimizeFor::SingleFile) {
            return Some(TypeCheckInfo {
                nodes,
                declaration: cls,
                is_host: false,
            });
        }
    }
    None
}

/// Returns all `TypeCheckInfo`s (inline templates + host elements for `.ts`, or external template
/// component for `.html`) in `file_name` — supporting multiple `@Component`/`@Directive` classes
/// in a single `.ts` file!
pub fn get_all_type_check_infos_for_file(
    compiler: &mut NgCompiler,
    file_name: &str,
) -> Vec<TypeCheckInfo> {
    let norm = file_name.replace('\\', "/");
    let mut out = Vec::new();
    if is_typescript_file(&norm) {
        let prog = compiler.get_current_program();
        let Some(sf) = prog
            .get_source_file(&norm)
            .or_else(|| prog.get_source_file(file_name))
        else {
            return out;
        };
        let classes = collect_classes_in_sf(sf);
        for cls in classes {
            let Some(resources) = compiler.get_directive_resources(&cls) else {
                continue;
            };
            if let Some(tpl_res) = &resources.template
                && !is_external_resource(tpl_res)
                && let Some(nodes) = compiler
                    .get_template_type_checker()
                    .get_template(&cls, OptimizeFor::SingleFile)
            {
                out.push(TypeCheckInfo {
                    nodes,
                    declaration: cls.clone(),
                    is_host: false,
                });
            }
            if resources.host_bindings.is_some()
                && let Some(host_el) = compiler
                    .get_template_type_checker()
                    .get_host_element(&cls, OptimizeFor::SingleFile)
            {
                out.push(TypeCheckInfo {
                    nodes: Arc::from(vec![r3_ast::Node::HostElement(host_el)]),
                    declaration: cls,
                    is_host: true,
                });
            }
        }
    } else if let Some(info) = get_first_component_for_template_file(compiler, &norm)
        .or_else(|| get_first_component_for_template_file(compiler, file_name))
    {
        out.push(info);
    }
    out
}

/// Checks if `position` inside a `.ts` file lands on a `templateUrl`, `styleUrl`, or `styleUrls`
/// string literal in `@Component`.
pub fn get_resource_url_target_at_position(
    compiler: &mut NgCompiler,
    file_name: &str,
    position: usize,
) -> Option<ResourceUrlTarget> {
    if !is_typescript_file(file_name) {
        return None;
    }
    let norm = file_name.replace('\\', "/");
    let prog = compiler.get_current_program();
    let sf = prog
        .get_source_file(&norm)
        .or_else(|| prog.get_source_file(file_name))?;
    let tightest = find_tightest_node(sf, position as u32)?;
    let class_decl = get_parent_class_declaration(tightest)?;
    let resources = compiler.get_directive_resources(&class_decl)?;

    if let Some(tpl_res) = &resources.template
        && let Some(ext) = tpl_res.as_external()
        && let Some(target) = match_resource_node(sf, ext.node, Some(ext.path.as_str()), position, true)
    {
        return Some(target);
    }

    if let Some(styles) = &resources.styles {
        for style_res in styles {
            if let Some(ext) = style_res.as_external()
                && let Some(target) =
                    match_resource_node(sf, ext.node, Some(ext.path.as_str()), position, false)
            {
                return Some(target);
            }
        }
    }

    // Fallback even if target file does not exist on disk yet (e.g. while autocompleting `templateUrl: './|'`)
    if matches!(
        tightest.kind(),
        Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral
    ) {
        let mut p = tightest.parent();
        while let Some(anc) = p {
            if anc.kind() == Kind::PropertyAssignment {
                let prop_name = anc.name().map(|n| n.text().to_owned()).unwrap_or_default();
                if prop_name == "templateUrl" || prop_name == "styleUrl" || prop_name == "styleUrls"
                {
                    return match_resource_node(
                        sf,
                        tightest,
                        None,
                        position,
                        prop_name == "templateUrl",
                    );
                }
                break;
            }
            p = anc.parent();
        }
    }

    None
}

fn match_resource_node(
    sf: P<SourceFile>,
    node: P<Node>,
    resolved_path: Option<&str>,
    position: usize,
    is_template: bool,
) -> Option<ResourceUrlTarget> {
    let start = node_start(node, Some(sf)).or_else(|| node.pos().source_offset())? as usize;
    let end = node.end().source_offset()? as usize;
    if position < start || position > end {
        return None;
    }
    let inner_start = (start + 1).min(end);
    let inner_end = end.saturating_sub(1).max(inner_start);
    let raw_specifier = sf
        .text()
        .get(inner_start..inner_end)
        .unwrap_or("")
        .to_owned();
    let resolved = resolved_path.map(str::to_owned).or_else(|| {
        let dir = std::path::Path::new(sf.file_name()).parent()?;
        Some(dir.join(&raw_specifier).to_string_lossy().into_owned())
    });
    Some(ResourceUrlTarget {
        literal_start: inner_start,
        literal_end: inner_end,
        raw_specifier,
        resolved_path: resolved,
        is_template,
    })
}

/// Resolves the TypeScript AST node inside `tc_program` corresponding to `location`.
pub fn resolve_tcb_node(tc_program: &'static Program, location: &TcbLocation) -> Option<P<Node>> {
    if let Some(resolved) = location.resolved_node {
        return Some(resolved);
    }
    let sf = tc_program.get_source_file(location.tcb_path.as_str())?;
    let mut node = get_token_at_position(sf, location.position_in_file);
    let mut best_match = node;

    if let Some(end_in_file) = location.end_in_file {
        while let Some(n_end) = node.end().source_offset() {
            if n_end > end_in_file {
                break;
            }
            if let Some(n_start) = node_start(node, Some(sf))
                && n_start >= location.position_in_file
            {
                best_match = node;
                if n_start == location.position_in_file && n_end == end_in_file {
                    break;
                }
            }
            let Some(parent) = node.parent() else {
                break;
            };
            node = parent;
        }
    }
    Some(best_match)
}

/// Runs `f` with a `tsrs_checker::Checker` scoped to `file_path` (or the program default checker).
pub fn with_program_checker<R>(
    program: &'static Program,
    file_path: Option<&str>,
    f: impl FnOnce(&mut Checker) -> R,
) -> R {
    let ctx = TsCompilerContext::default();
    let mut checker = if let Some(fp) = file_path
        && let Some(sf) = program
            .get_source_file(fp)
            .and_then(|s| program.get_source_file_by_path(s.path()))
    {
        program.get_type_checker_for_file(&ctx, sf)
    } else {
        program.get_type_checker(&ctx)
    };
    f(&mut checker)
}

/// Formats `ts_type` in `tc_program` without truncation.
pub fn format_ts_type(
    tc_program: &'static Program,
    tcb_file: Option<&str>,
    ts_type: P<TsType>,
) -> String {
    with_program_checker(tc_program, tcb_file, |checker| {
        format_type_no_truncation(ts_type, checker)
    })
}

/// Formats a `Signature` into `(param1: T1, param2?: T2): ReturnType` and extracts parameter labels.
pub fn format_signature(
    sig: P<Signature>,
    checker: &mut Checker,
) -> (Vec<(String, Option<String>)>, String) {
    let mut params = Vec::new();
    for &param_sym in sig.parameters() {
        let p_name = param_sym.name().to_owned();
        let mut p_type = "any".to_owned();
        let mut is_optional = false;
        let mut is_rest = false;
        let mut p_doc = None;

        if let Some(decl) = param_sym
            .value_declaration()
            .or_else(|| param_sym.declarations().first().copied())
        {
            p_type = extract_resolved_type_string(decl, checker);
            if decl.kind() == Kind::Parameter {
                let pd = decl.as_parameter_declaration();
                is_optional = pd.question_token().is_some() || pd.initializer().is_some();
                is_rest = pd.dot_dot_dot_token().is_some();
            }
            let desc = extract_jsdoc_description(decl);
            if !desc.is_empty() {
                p_doc = Some(desc);
            }
        }
        let prefix = if is_rest { "..." } else { "" };
        let opt = if is_optional && !is_rest { "?" } else { "" };
        params.push((format!("{prefix}{p_name}{opt}: {p_type}"), p_doc));
    }

    let ret_ty = checker.get_return_type_of_signature_exported(sig);
    let ret_str = checker.type_to_string_ex_exported(ret_ty, None, BASE_DOC_TYPE_FORMAT_FLAGS, None);
    let clean_ret = ret_str
        .replace("any /*unresolved*/", "any")
        .replace("/*unresolved*/ ", "")
        .replace("/*unresolved*/", "");
    (params, clean_ret)
}

/// Resolves call signatures on `callee_type` (handling overloaded functions, methods, and signals).
pub fn get_call_signatures_of_type(
    tc_program: &'static Program,
    tcb_file: Option<&str>,
    callee_type: P<TsType>,
) -> Vec<(Vec<(String, Option<String>)>, String, Option<String>)> {
    with_program_checker(tc_program, tcb_file, |checker| {
        let sigs = checker.get_signatures_of_type_exported(callee_type, SignatureKind::Call);
        sigs.iter()
            .copied()
            .map(|sig| {
                let (params, ret) = format_signature(sig, checker);
                let doc = sig.declaration().and_then(|d| {
                    let desc = extract_jsdoc_description(d);
                    (!desc.is_empty()).then_some(desc)
                });
                (params, ret, doc)
            })
            .collect()
    })
}

/// Extracts Markdown JSDoc documentation and `@deprecated` status from a `TsSymbol`'s declarations.
pub fn extract_symbol_docs_and_deprecated(sym: P<TsSymbol>) -> (Option<String>, Option<String>) {
    let mut docs = Vec::new();
    let mut deprecated_reason: Option<String> = None;

    for &decl in sym.declarations() {
        let desc = extract_jsdoc_description(decl);
        if !desc.is_empty() && !docs.contains(&desc) {
            docs.push(desc);
        }
        for tag in extract_jsdoc_tags(decl) {
            if tag.name == "deprecated" && deprecated_reason.is_none() {
                deprecated_reason = Some(if tag.comment.trim().is_empty() {
                    "Deprecated.".to_owned()
                } else {
                    tag.comment.trim().to_owned()
                });
            }
        }
    }

    let doc_md = if docs.is_empty() {
        None
    } else {
        Some(docs.join("\n\n"))
    };
    (doc_md, deprecated_reason)
}

/// Resolves the primary user-authored declaration `(file_path, start_byte, end_byte)` of a `TsSymbol`.
pub fn get_primary_declaration_span(sym: P<TsSymbol>) -> Option<(String, usize, usize)> {
    let decl = sym
        .value_declaration()
        .or_else(|| sym.declarations().first().copied())?;
    let sf = get_source_file_of_node(decl)?;
    let target_node = decl.name().unwrap_or(decl);
    let start = node_start(target_node, Some(sf))
        .or_else(|| target_node.pos().source_offset())? as usize;
    let end = target_node.end().source_offset()? as usize;
    Some((sf.file_name().to_owned(), start, end.max(start)))
}

/// Resolves all declaration spans `(file_path, start_byte, end_byte)` of a `TsSymbol`.
pub fn get_all_declaration_spans(sym: P<TsSymbol>) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    for &decl in sym.declarations() {
        let Some(sf) = get_source_file_of_node(decl) else {
            continue;
        };
        if sf.file_name().ends_with(".ngtypecheck.ts") {
            continue;
        }
        let target_node = decl.name().unwrap_or(decl);
        let Some(start) =
            node_start(target_node, Some(sf)).or_else(|| target_node.pos().source_offset())
        else {
            continue;
        };
        let Some(end) = target_node.end().source_offset() else {
            continue;
        };
        let entry = (
            sf.file_name().to_owned(),
            start as usize,
            (end as usize).max(start as usize),
        );
        if !out.contains(&entry) {
            out.push(entry);
        }
    }
    out
}
