//! Native Rust Angular Component & Template Linter (`ngrs lint`).
//!
//! Runs directly on `NgCompiler` + `r3_ast` + TypeScript AST in a single pass with zero JS parser
//! overhead, checking both `@angular-eslint` TypeScript component rules, `@angular-eslint/template`
//! Best Practices & Accessibility (A11y) rules, and Angular Extended Template Diagnostics (`NG81xx`),
//! with safe non-overlapping `--fix` auto-repairs.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::{Element, Node, Template};
use serde::{Deserialize, Serialize};
use tsrs_ast::{
    Kind, SourceFile, is_call_expression, is_method_declaration, is_property_declaration,
};
use tsrs_core::P;

use crate::core::{CompiledClassMetadata, NgCompiler, NgCompilerHost};
use crate::diagnostics::NgDiagnosticCategory;
use crate::file_system::{FileSystem, OsFileSystem};
use crate::lsp::overlay_fs::offset_to_lsp_position;
use crate::lsp::refactorings::ensure_core_named_import;
use crate::lsp::utils::{collect_classes_in_sf, is_typescript_file};
use crate::metadata::is_external_resource;
use crate::perform_compile::read_configuration_with_fs;
use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use crate::typecheck::api::OptimizeFor;
use crate::util::node_start;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSeverity {
    Off,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintDiagnostic {
    pub file: String,
    /// 1-based line number.
    pub line: u32,
    /// 1-based column number.
    pub column: u32,
    pub severity: RuleSeverity,
    pub rule: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixable: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct LintOptions {
    pub workspace_root: PathBuf,
    pub project_tsconfig: Option<PathBuf>,
    pub fix: bool,
    pub max_warnings: Option<usize>,
    pub format: String,
    pub rule_overrides: HashMap<String, RuleSeverity>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintReport {
    pub diagnostics: Vec<LintDiagnostic>,
    pub error_count: usize,
    pub warning_count: usize,
    pub fixed_files: Vec<String>,
    pub checked_files: usize,
}

#[derive(Debug, Clone)]
struct RawByteFix {
    file: String,
    start: usize,
    end: usize,
    replacement: String,
}

const NATIVE_DOM_EVENTS: &[&str] = &[
    "abort", "blur", "cancel", "change", "click", "close", "contextmenu", "copy", "cut",
    "dblclick", "drag", "dragend", "dragenter", "dragleave", "dragover", "dragstart", "drop",
    "error", "focus", "focusin", "focusout", "input", "invalid", "keydown", "keypress", "keyup",
    "load", "mousedown", "mouseenter", "mouseleave", "mousemove", "mouseout", "mouseover",
    "mouseup", "paste", "pointerdown", "pointermove", "pointerup", "reset", "resize", "scroll",
    "search", "select", "submit", "toggle", "touchcancel", "touchend", "touchmove", "touchstart",
    "wheel",
];

const DIRECTIVE_LIFECYCLE_HOOKS: &[&str] = &[
    "ngOnChanges",
    "ngOnInit",
    "ngDoCheck",
    "ngAfterContentInit",
    "ngAfterContentChecked",
    "ngAfterViewInit",
    "ngAfterViewChecked",
    "ngOnDestroy",
];

const NON_INTERACTIVE_HTML_TAGS: &[&str] = &[
    "div", "span", "p", "section", "article", "header", "footer", "main", "aside", "nav", "li",
    "ul", "ol", "td", "tr", "img",
];

fn default_rule_severity(rule: &str) -> RuleSeverity {
    match rule {
        "prefer-on-push-component-change-detection" => RuleSeverity::Warn,
        "prefer-standalone" => RuleSeverity::Warn,
        "contextual-lifecycle" => RuleSeverity::Error,
        "no-output-native" => RuleSeverity::Error,
        "no-empty-lifecycle-method" => RuleSeverity::Warn,
        "template/prefer-control-flow" => RuleSeverity::Warn,
        "template/prefer-self-closing-tags" => RuleSeverity::Warn,
        "template/no-negated-async" => RuleSeverity::Warn,
        "template/alt-text" => RuleSeverity::Error,
        "template/elements-content" => RuleSeverity::Error,
        "template/click-events-have-key-events" => RuleSeverity::Warn,
        "template/label-has-associated-control" => RuleSeverity::Warn,
        "unused-standalone-imports" => RuleSeverity::Warn,
        _ => RuleSeverity::Warn,
    }
}

fn effective_severity(rule: &str, overrides: &HashMap<String, RuleSeverity>) -> RuleSeverity {
    let short = rule.strip_prefix("@angular-eslint/").unwrap_or(rule);
    let prefixed = format!("@angular-eslint/{short}");
    overrides
        .get(rule)
        .or_else(|| overrides.get(short))
        .or_else(|| overrides.get(&prefixed))
        .copied()
        .unwrap_or_else(|| default_rule_severity(short))
}

pub fn discover_tsconfigs(workspace_root: &Path, explicit: Option<&Path>) -> Vec<PathBuf> {
    if let Some(exp) = explicit {
        let resolved = if exp.is_absolute() {
            exp.to_path_buf()
        } else {
            workspace_root.join(exp)
        };
        if resolved.exists() {
            return vec![resolved];
        }
    }

    let mut found = Vec::new();
    for candidate in ["tsconfig.app.json", "tsconfig.lib.json", "tsconfig.json"] {
        let p = workspace_root.join(candidate);
        if p.is_file() {
            found.push(p);
            break;
        }
    }

    // Also scan immediate workspace subprojects (`projects/*`, `apps/*`, `libs/*`, `packages/*`)
    if found.is_empty() || workspace_root.join("nx.json").is_file() || workspace_root.join("angular.json").is_file() {
        for container in ["projects", "apps", "libs"] {
            let dir = workspace_root.join(container);
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for ent in entries.flatten() {
                    let sub = ent.path();
                    if sub.is_dir() {
                        for name in ["tsconfig.app.json", "tsconfig.lib.json", "tsconfig.json"] {
                            let c = sub.join(name);
                            if c.is_file() {
                                if !found.contains(&c) {
                                    found.push(c);
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    found
}

/// Runs the native Rust Angular linter across the workspace/project.
pub fn lint_project(opts: &LintOptions) -> LintReport {
    let tsconfigs = discover_tsconfigs(&opts.workspace_root, opts.project_tsconfig.as_deref());
    let fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());

    let mut diagnostics = Vec::new();
    let mut pending_fixes: Vec<RawByteFix> = Vec::new();
    let mut checked_files_set = std::collections::HashSet::new();

    for tsconfig in tsconfigs {
        let tsconfig_str = tsconfig.to_string_lossy().replace('\\', "/");
        let parsed = read_configuration_with_fs(&tsconfig_str, None, None, &fs);
        if !parsed.errors.is_empty() {
            continue;
        }

        let mut ng_opts = parsed.ng_options.clone();
        ng_opts.enable_template_type_checker = true;
        ng_opts.use_poisoned_data = true;

        let host = NgCompilerHost::wrap(fs.clone(), parsed.root_names.clone(), &ng_opts);
        let mut compiler = NgCompiler::from_host(&host, ng_opts);
        compiler.set_one_shot_mode(false);

        let prog = compiler.get_current_program();
        let source_files: Vec<P<SourceFile>> = prog
            .get_source_files()
            .iter()
            .copied()
            .filter(|sf| {
                let name = sf.file_name();
                is_typescript_file(name)
                    && !name.contains("/node_modules/")
                    && !name.ends_with(".spec.ts")
                    && !name.ends_with(".test.ts")
            })
            .collect();

        for sf in source_files {
            let file_path = sf.file_name().to_owned();
            if !checked_files_set.insert(file_path.clone()) {
                continue;
            }

            // 1. Check compiler extended template diagnostics (e.g. NG8113 unused standalone imports)
            let unused_sev = effective_severity("unused-standalone-imports", &opts.rule_overrides);
            if unused_sev != RuleSeverity::Off {
                for ng_diag in compiler.get_diagnostics_for_file_with_mode(&file_path, OptimizeFor::SingleFile) {
                    if ng_diag.code == -998113 || ng_diag.code == 8113 || ng_diag.category == NgDiagnosticCategory::Warning {
                        let diag_file = ng_diag
                            .file
                            .map(|sf_d| sf_d.file_name().to_owned())
                            .or_else(|| ng_diag.file_name.clone())
                            .unwrap_or_else(|| file_path.clone());
                        let text = std::fs::read_to_string(&diag_file).unwrap_or_else(|_| sf.text().to_owned());
                        let pos = offset_to_lsp_position(&text, ng_diag.start.unwrap_or(0) as usize);
                        diagnostics.push(LintDiagnostic {
                            file: diag_file,
                            line: pos.0 + 1,
                            column: pos.1 + 1,
                            severity: unused_sev,
                            rule: "@angular-eslint/unused-standalone-imports".to_owned(),
                            message: ng_diag.message_text.to_string(),
                            fixable: None,
                        });
                    }
                }
            }

            // 2. Check TypeScript classes & templates
            for cls in collect_classes_in_sf(sf) {
                lint_class_and_template(
                    &mut compiler,
                    sf,
                    &cls,
                    opts,
                    &mut diagnostics,
                    &mut pending_fixes,
                    &mut checked_files_set,
                );
            }
        }
    }

    let mut fixed_files = Vec::new();
    if opts.fix && !pending_fixes.is_empty() {
        fixed_files = apply_non_overlapping_fixes(&pending_fixes);
        // Re-run lint without fixes so reported diagnostics reflect post-fix state!
        let mut verify_opts = opts.clone();
        verify_opts.fix = false;
        let mut post = lint_project(&verify_opts);
        post.fixed_files = fixed_files;
        return post;
    }

    diagnostics.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then(a.line.cmp(&b.line))
            .then(a.column.cmp(&b.column))
    });

    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == RuleSeverity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == RuleSeverity::Warn)
        .count();

    LintReport {
        diagnostics,
        error_count,
        warning_count,
        fixed_files,
        checked_files: checked_files_set.len(),
    }
}

fn lint_class_and_template(
    compiler: &mut NgCompiler,
    sf: P<SourceFile>,
    cls: &ClassDeclaration,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
    fixes: &mut Vec<RawByteFix>,
    checked_files: &mut std::collections::HashSet<String>,
) {
    let reflector = TypeScriptReflectionHost::syntactic();
    let file_path = sf.file_name().to_owned();
    let src = sf.text();
    let decs = reflector
        .get_decorators_of_declaration(cls.node)
        .unwrap_or_default();

    let comp_dec = decs.iter().find(|d| d.name == "Component");
    let dir_dec = decs.iter().find(|d| d.name == "Directive");
    let pipe_dec = decs.iter().find(|d| d.name == "Pipe");
    let inj_dec = decs.iter().find(|d| d.name == "Injectable");
    let is_directive_or_component = comp_dec.is_some() || dir_dec.is_some();

    // Rule 1: `prefer-on-push-component-change-detection`
    let on_push_sev = effective_severity(
        "prefer-on-push-component-change-detection",
        &opts.rule_overrides,
    );
    if on_push_sev != RuleSeverity::Off
        && let Some(cdec) = comp_dec
        && let Some(args) = &cdec.args
        && let Some(&meta_obj) = args.first()
        && meta_obj.kind() == Kind::ObjectLiteralExpression
    {
        let mut has_on_push = false;
        let mut has_cd_prop = false;
        for &prop in meta_obj.properties() {
            if prop.kind() == Kind::PropertyAssignment
                && prop.name().map(|n| n.text()) == Some("changeDetection")
            {
                has_cd_prop = true;
                if let Some(init) = prop.initializer()
                    && let (Some(s), Some(e)) = (node_start(init, Some(sf)), init.end().source_offset())
                {
                    let val_txt = src.get(s as usize..e as usize).unwrap_or("");
                    if val_txt.contains("OnPush") {
                        has_on_push = true;
                    }
                }
            }
        }
        if !has_on_push {
            let off = node_start(cls.node, Some(sf)).unwrap_or(0) as usize;
            let pos = offset_to_lsp_position(src, off);
            let can_autofix = !has_cd_prop;
            if opts.fix
                && can_autofix
                && let Some(obj_end) = meta_obj.end().source_offset()
                && let Some(close_brace) = src[..obj_end as usize].rfind('}')
            {
                let props = meta_obj.properties();
                let needs_comma = !props.is_empty() && {
                    let before = src[..close_brace].trim_end();
                    !before.ends_with(',') && !before.ends_with('{')
                };
                let insert_txt = if needs_comma {
                    ", changeDetection: ChangeDetectionStrategy.OnPush "
                } else {
                    " changeDetection: ChangeDetectionStrategy.OnPush "
                };
                fixes.push(RawByteFix {
                    file: file_path.clone(),
                    start: close_brace,
                    end: close_brace,
                    replacement: insert_txt.to_owned(),
                });
                if let Some((is, ie, itxt)) =
                    ensure_core_named_import(sf, &["ChangeDetectionStrategy"])
                {
                    fixes.push(RawByteFix {
                        file: file_path.clone(),
                        start: is,
                        end: ie,
                        replacement: itxt,
                    });
                }
            }
            diagnostics.push(LintDiagnostic {
                file: file_path.clone(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: on_push_sev,
                rule: "@angular-eslint/prefer-on-push-component-change-detection".to_owned(),
                message: format!(
                    "Component '{}' should use ChangeDetectionStrategy.OnPush.",
                    cls.name
                ),
                fixable: Some(can_autofix),
            });
        }
    }

    // Rule 2: `prefer-standalone`
    let standalone_sev = effective_severity("prefer-standalone", &opts.rule_overrides);
    if standalone_sev != RuleSeverity::Off {
        for ng_dec in [comp_dec, dir_dec, pipe_dec].into_iter().flatten() {
            if let Some(args) = &ng_dec.args
                && let Some(&meta_obj) = args.first()
                && meta_obj.kind() == Kind::ObjectLiteralExpression
            {
                for &prop in meta_obj.properties() {
                    if prop.kind() == Kind::PropertyAssignment
                        && prop.name().map(|n| n.text()) == Some("standalone")
                        && prop
                            .initializer()
                            .is_some_and(|i| i.kind() == Kind::FalseKeyword)
                    {
                        let off = node_start(prop, Some(sf)).unwrap_or(0) as usize;
                        let pos = offset_to_lsp_position(src, off);
                        diagnostics.push(LintDiagnostic {
                            file: file_path.clone(),
                            line: pos.0 + 1,
                            column: pos.1 + 1,
                            severity: standalone_sev,
                            rule: "@angular-eslint/prefer-standalone".to_owned(),
                            message: format!(
                                "'{}' sets `standalone: false`; prefer standalone Angular declarations.",
                                cls.name
                            ),
                            fixable: None,
                        });
                    }
                }
            }
        }
    }

    // Class member rules: `contextual-lifecycle`, `no-empty-lifecycle-method`, `no-output-native`
    let ctx_lifecycle_sev = effective_severity("contextual-lifecycle", &opts.rule_overrides);
    let empty_lifecycle_sev = effective_severity("no-empty-lifecycle-method", &opts.rule_overrides);
    let no_output_native_sev = effective_severity("no-output-native", &opts.rule_overrides);

    for &member in cls.node.members() {
        if is_method_declaration(member) {
            let Some(name_node) = member.name() else {
                continue;
            };
            let m_name = name_node.text();
            if DIRECTIVE_LIFECYCLE_HOOKS.contains(&m_name) {
                let allowed = if m_name == "ngOnDestroy" {
                    is_directive_or_component || pipe_dec.is_some() || inj_dec.is_some()
                } else {
                    is_directive_or_component
                };
                if !allowed && ctx_lifecycle_sev != RuleSeverity::Off {
                    let off = node_start(name_node, Some(sf)).unwrap_or(0) as usize;
                    let pos = offset_to_lsp_position(src, off);
                    diagnostics.push(LintDiagnostic {
                        file: file_path.clone(),
                        line: pos.0 + 1,
                        column: pos.1 + 1,
                        severity: ctx_lifecycle_sev,
                        rule: "@angular-eslint/contextual-lifecycle".to_owned(),
                        message: format!(
                            "Lifecycle hook '{m_name}' is never invoked by Angular on class '{}'.",
                            cls.name
                        ),
                        fixable: None,
                    });
                } else if empty_lifecycle_sev != RuleSeverity::Off
                    && let Some(body) = member.body()
                    && body.kind() == Kind::Block
                    && body.as_block().statements.nodes().is_empty()
                {
                    let m_start = node_start(member, Some(sf)).unwrap_or(0) as usize;
                    let m_end = member.end().source_offset().unwrap_or(0) as usize;
                    // Check there are no comments inside `{ ... }`
                    let b_start = node_start(body, Some(sf)).unwrap_or(0) as usize;
                    let b_end = body.end().source_offset().unwrap_or(0) as usize;
                    let body_inner = src
                        .get(b_start.saturating_add(1)..b_end.saturating_sub(1))
                        .unwrap_or("")
                        .trim();
                    if body_inner.is_empty() {
                        let pos = offset_to_lsp_position(src, m_start);
                        if opts.fix && m_end > m_start {
                            fixes.push(RawByteFix {
                                file: file_path.clone(),
                                start: m_start,
                                end: m_end,
                                replacement: String::new(),
                            });
                        }
                        diagnostics.push(LintDiagnostic {
                            file: file_path.clone(),
                            line: pos.0 + 1,
                            column: pos.1 + 1,
                            severity: empty_lifecycle_sev,
                            rule: "@angular-eslint/no-empty-lifecycle-method".to_owned(),
                            message: format!("Lifecycle method '{m_name}' should not be empty."),
                            fixable: Some(true),
                        });
                    }
                }
            }
        } else if is_property_declaration(member) && no_output_native_sev != RuleSeverity::Off {
            let Some(name_node) = member.name() else {
                continue;
            };
            let prop_name = name_node.text();
            let member_decs = reflector
                .get_decorators_of_declaration(member)
                .unwrap_or_default();
            let mut output_public_name: Option<String> = None;

            if let Some(out_dec) = member_decs.iter().find(|d| d.name == "Output") {
                let alias = out_dec
                    .args
                    .as_ref()
                    .and_then(|a| a.first())
                    .filter(|n| n.kind() == Kind::StringLiteral)
                    .map(|n| n.text().to_owned());
                output_public_name = Some(alias.unwrap_or_else(|| prop_name.to_owned()));
            } else if let Some(init) = member.initializer()
                && is_call_expression(init)
            {
                let callee = init.as_call_expression().expression;
                let s = node_start(callee, Some(sf)).unwrap_or(0) as usize;
                let e = callee.end().source_offset().unwrap_or(0) as usize;
                let callee_txt = src.get(s..e).unwrap_or("").trim();
                if callee_txt == "output" || callee_txt == "outputFromObservable" {
                    output_public_name = Some(prop_name.to_owned());
                }
            }

            if let Some(pub_name) = output_public_name
                && NATIVE_DOM_EVENTS.contains(&pub_name.as_str())
            {
                let off = node_start(name_node, Some(sf)).unwrap_or(0) as usize;
                let pos = offset_to_lsp_position(src, off);
                diagnostics.push(LintDiagnostic {
                    file: file_path.clone(),
                    line: pos.0 + 1,
                    column: pos.1 + 1,
                    severity: no_output_native_sev,
                    rule: "@angular-eslint/no-output-native".to_owned(),
                    message: format!(
                        "Output '{pub_name}' collides with standard native DOM event '{pub_name}'.",
                    ),
                    fixable: None,
                });
            }
        }
    }

    // 3. Template rules (inline + external `.html`)
    if !matches!(
        compiler.get_meta(cls),
        Some(CompiledClassMetadata::Directive(_))
    ) {
        return;
    }

    let Some(res) = compiler.get_directive_resources(cls) else {
        return;
    };
    let Some(tpl_decl) = res.template.as_ref() else {
        return;
    };

    let (tpl_file, tpl_text) = if is_external_resource(tpl_decl) {
        let Some(p) = tpl_decl.path.as_ref() else {
            return;
        };
        let path_str = p.as_str().to_owned();
        checked_files.insert(path_str.clone());
        let Ok(txt) = std::fs::read_to_string(&path_str) else {
            return;
        };
        (path_str, txt)
    } else {
        (file_path.clone(), src.to_owned())
    };

    let Some(nodes) = compiler
        .get_template_type_checker()
        .get_template(cls, OptimizeFor::SingleFile)
    else {
        return;
    };

    lint_template_nodes(&nodes, &tpl_file, &tpl_text, opts, diagnostics, fixes);
}

fn lint_template_nodes(
    nodes: &[Node],
    tpl_file: &str,
    tpl_text: &str,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
    fixes: &mut Vec<RawByteFix>,
) {
    for node in nodes {
        match node {
            Node::Template(tpl) => {
                check_structural_control_flow(tpl, tpl_file, tpl_text, opts, diagnostics);
                for inp in &tpl.inputs {
                    check_expr_rules(&inp.value.ast, inp.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                }
                lint_template_nodes(&tpl.children, tpl_file, tpl_text, opts, diagnostics, fixes);
            }
            Node::Element(el) => {
                check_element_rules(el, tpl_file, tpl_text, opts, diagnostics, fixes);
                for inp in &el.inputs {
                    check_expr_rules(&inp.value.ast, inp.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                }
                for out in &el.outputs {
                    check_expr_rules(&out.handler.ast, out.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                }
                lint_template_nodes(&el.children, tpl_file, tpl_text, opts, diagnostics, fixes);
            }
            Node::BoundText(bt) => {
                check_expr_rules(&bt.value.ast, bt.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    if let Some(e) = &br.expression {
                        check_expr_rules(&e.ast, br.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                    }
                    lint_template_nodes(&br.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
            }
            Node::ForLoopBlock(fl) => {
                check_expr_rules(&fl.expression.ast, fl.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                lint_template_nodes(&fl.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                if let Some(emp) = &fl.empty {
                    lint_template_nodes(&emp.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
            }
            Node::SwitchBlock(sw) => {
                check_expr_rules(&sw.expression.ast, sw.source_span.start.offset, tpl_file, tpl_text, opts, diagnostics);
                for grp in &sw.groups {
                    lint_template_nodes(&grp.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
            }
            Node::DeferredBlock(def) => {
                lint_template_nodes(&def.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                if let Some(ph) = &def.placeholder {
                    lint_template_nodes(&ph.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
                if let Some(ld) = &def.loading {
                    lint_template_nodes(&ld.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
                if let Some(er) = &def.error {
                    lint_template_nodes(&er.children, tpl_file, tpl_text, opts, diagnostics, fixes);
                }
            }
            _ => {}
        }
    }
}

fn check_structural_control_flow(
    tpl: &Template,
    tpl_file: &str,
    tpl_text: &str,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
) {
    let sev = effective_severity("template/prefer-control-flow", &opts.rule_overrides);
    if sev == RuleSeverity::Off {
        return;
    }
    for attr in &tpl.template_attrs {
        let name = attr.name();
        let replacement_hint = match name {
            "ngIf" => Some("@if"),
            "ngFor" | "ngForOf" => Some("@for"),
            "ngSwitchCase" | "ngSwitchDefault" => Some("@switch / @case"),
            _ => None,
        };
        if let Some(modern) = replacement_hint {
            let pos = offset_to_lsp_position(tpl_text, attr.source_span().start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: sev,
                rule: "@angular-eslint/template/prefer-control-flow".to_owned(),
                message: format!(
                    "Prefer built-in `{modern}` block syntax over legacy structural directive `*{name}` (run `ngrs migrate control-flow`)."
                ),
                fixable: None,
            });
            break;
        }
    }
}

fn check_element_rules(
    el: &Element,
    tpl_file: &str,
    tpl_text: &str,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
    fixes: &mut Vec<RawByteFix>,
) {
    let tag = el.name.as_str();
    let lower_tag = tag.to_ascii_lowercase();

    // 1. `template/prefer-self-closing-tags` on custom/component elements (`-` in tag name)
    let self_close_sev = effective_severity("template/prefer-self-closing-tags", &opts.rule_overrides);
    if self_close_sev != RuleSeverity::Off
        && tag.contains('-')
        && !el.is_void
        && !el.is_self_closing
        && el.children.is_empty()
        && let Some(end_span) = &el.end_source_span
    {
        let start_end = el.start_source_span.end.offset;
        let close_end = end_span.end.offset;
        if start_end > el.start_source_span.start.offset
            && close_end >= start_end
            && tpl_text.as_bytes().get(start_end - 1) == Some(&b'>')
        {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            if opts.fix {
                let need_space = tpl_text
                    .as_bytes()
                    .get(start_end.saturating_sub(2))
                    .is_none_or(|b| !b.is_ascii_whitespace());
                let rep = if need_space { " />" } else { "/>" };
                fixes.push(RawByteFix {
                    file: tpl_file.to_owned(),
                    start: start_end - 1,
                    end: close_end,
                    replacement: rep.to_owned(),
                });
            }
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: self_close_sev,
                rule: "@angular-eslint/template/prefer-self-closing-tags".to_owned(),
                message: format!("Empty component element `<{tag}></{tag}>` should be self-closing `<{tag} />`."),
                fixable: Some(true),
            });
        }
    }

    // 2. `template/alt-text` on `<img>`
    let alt_sev = effective_severity("template/alt-text", &opts.rule_overrides);
    if alt_sev != RuleSeverity::Off && lower_tag == "img" {
        let has_alt = has_attr_or_input(el, &["alt", "attr.alt", "aria-label", "aria-labelledby"])
            || el
                .attributes
                .iter()
                .any(|a| a.name == "role" && a.value == "presentation");
        if !has_alt {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: alt_sev,
                rule: "@angular-eslint/template/alt-text".to_owned(),
                message: "`<img>` element must have an `alt` attribute for screen-reader accessibility.".to_owned(),
                fixable: None,
            });
        }
    }

    // 3. `template/elements-content` on `<a>`, `<button>`, `<h1>`..`<h6>`
    let content_sev = effective_severity("template/elements-content", &opts.rule_overrides);
    if content_sev != RuleSeverity::Off
        && matches!(
            lower_tag.as_str(),
            "a" | "button" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        )
    {
        let has_accessible_label = has_attr_or_input(
            el,
            &[
                "aria-label",
                "attr.aria-label",
                "aria-labelledby",
                "attr.aria-labelledby",
                "title",
                "innerHTML",
                "innerText",
                "textContent",
            ],
        );
        let has_non_empty_child = el.children.iter().any(|c| match c {
            Node::Text(t) => !t.value.trim().is_empty(),
            Node::Comment(_) => false,
            _ => true,
        });
        if !has_accessible_label && !has_non_empty_child {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: content_sev,
                rule: "@angular-eslint/template/elements-content".to_owned(),
                message: format!("`<{tag}>` element must have accessible text content or `aria-label`."),
                fixable: None,
            });
        }
    }

    // 4. `template/click-events-have-key-events`
    let click_key_sev = effective_severity("template/click-events-have-key-events", &opts.rule_overrides);
    if click_key_sev != RuleSeverity::Off && NON_INTERACTIVE_HTML_TAGS.contains(&lower_tag.as_str()) {
        let has_click = el.outputs.iter().any(|o| o.name == "click");
        let has_key = el.outputs.iter().any(|o| {
            o.name.starts_with("keyup")
                || o.name.starts_with("keydown")
                || o.name.starts_with("keypress")
        });
        let is_hidden_or_presentational = el.attributes.iter().any(|a| {
            (a.name == "aria-hidden" && a.value == "true")
                || (a.name == "role" && matches!(a.value.as_str(), "presentation" | "none"))
        });
        if has_click && !has_key && !is_hidden_or_presentational {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: click_key_sev,
                rule: "@angular-eslint/template/click-events-have-key-events".to_owned(),
                message: format!(
                    "Non-interactive `<{tag}>` with `(click)` must also bind `(keydown)` or `(keyup)` (or use `<button>`)."
                ),
                fixable: None,
            });
        }
    }

    // 5. `template/label-has-associated-control`
    let label_sev = effective_severity("template/label-has-associated-control", &opts.rule_overrides);
    if label_sev != RuleSeverity::Off && lower_tag == "label" {
        let has_for = has_attr_or_input(el, &["for", "htmlFor", "attr.for"]);
        let wraps_control = contains_form_control(&el.children);
        if !has_for && !wraps_control {
            let pos = offset_to_lsp_position(tpl_text, el.start_source_span.start.offset);
            diagnostics.push(LintDiagnostic {
                file: tpl_file.to_owned(),
                line: pos.0 + 1,
                column: pos.1 + 1,
                severity: label_sev,
                rule: "@angular-eslint/template/label-has-associated-control".to_owned(),
                message: "`<label>` must either specify `for` or wrap a form control element.".to_owned(),
                fixable: None,
            });
        }
    }
}

fn has_attr_or_input(el: &Element, names: &[&str]) -> bool {
    el.attributes.iter().any(|a| names.contains(&a.name.as_str()))
        || el.inputs.iter().any(|i| names.contains(&i.name.as_str()))
}

fn contains_form_control(children: &[Node]) -> bool {
    for c in children {
        match c {
            Node::Element(el) => {
                let t = el.name.to_ascii_lowercase();
                if matches!(t.as_str(), "input" | "select" | "textarea") || t.contains('-') {
                    return true;
                }
                if contains_form_control(&el.children) {
                    return true;
                }
            }
            Node::Template(tpl) => {
                if contains_form_control(&tpl.children) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn check_expr_rules(
    ast: &AST,
    fallback_offset: usize,
    tpl_file: &str,
    tpl_text: &str,
    opts: &LintOptions,
    diagnostics: &mut Vec<LintDiagnostic>,
) {
    let neg_async_sev = effective_severity("template/no-negated-async", &opts.rule_overrides);
    if neg_async_sev == RuleSeverity::Off {
        return;
    }

    fn walk(
        ast: &AST,
        fallback_offset: usize,
        tpl_file: &str,
        tpl_text: &str,
        sev: RuleSeverity,
        diagnostics: &mut Vec<LintDiagnostic>,
    ) {
        match ast {
            AST::PrefixNot(pn) => {
                // Unwrap parentheses `!(obs$ | async)`
                let mut inner = pn.expression.as_ref();
                while let AST::ParenthesizedExpression(p) = inner {
                    inner = p.expression.as_ref();
                }
                if let AST::BindingPipe(bp) = inner
                    && bp.name == "async"
                {
                    let off = pn.source_span.start.max(fallback_offset);
                    let pos = offset_to_lsp_position(tpl_text, off);
                    diagnostics.push(LintDiagnostic {
                        file: tpl_file.to_owned(),
                        line: pos.0 + 1,
                        column: pos.1 + 1,
                        severity: sev,
                        rule: "@angular-eslint/template/no-negated-async".to_owned(),
                        message: "Avoid negating the `async` pipe `!(x$ | async)`; compare explicitly `(x$ | async) === false` so initial `null` emission is not treated as falsy.".to_owned(),
                        fixable: None,
                    });
                }
                walk(&pn.expression, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
            }
            AST::Interpolation(i) => {
                for e in &i.expressions {
                    walk(e, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
                }
            }
            AST::Binary(b) => {
                walk(&b.left, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
                walk(&b.right, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
            }
            AST::Conditional(c) => {
                walk(&c.condition, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
                walk(&c.true_exp, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
                walk(&c.false_exp, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
            }
            AST::ParenthesizedExpression(p) => {
                walk(&p.expression, fallback_offset, tpl_file, tpl_text, sev, diagnostics);
            }
            _ => {}
        }
    }

    walk(ast, fallback_offset, tpl_file, tpl_text, neg_async_sev, diagnostics);
}

fn apply_non_overlapping_fixes(fixes: &[RawByteFix]) -> Vec<String> {
    let mut by_file: BTreeMap<String, Vec<RawByteFix>> = BTreeMap::new();
    for f in fixes {
        by_file.entry(f.file.clone()).or_default().push(f.clone());
    }

    let mut modified = Vec::new();
    for (file, mut list) in by_file {
        let Ok(mut content) = std::fs::read_to_string(&file) else {
            continue;
        };
        list.sort_by_key(|e| (e.start, e.end));
        list.dedup_by(|a, b| a.start == b.start && a.end == b.end && a.replacement == b.replacement);

        // Filter out overlapping spans
        let mut clean = Vec::new();
        let mut last_end = 0usize;
        for edit in list {
            if edit.start >= last_end && edit.end <= content.len() {
                last_end = edit.end;
                clean.push(edit);
            }
        }
        if clean.is_empty() {
            continue;
        }
        // Apply from back to front so byte offsets stay valid
        for edit in clean.into_iter().rev() {
            content.replace_range(edit.start..edit.end, &edit.replacement);
        }
        if std::fs::write(&file, content).is_ok() {
            modified.push(file);
        }
    }
    modified
}

/// CLI entrypoint for `ngrs lint [options]`.
pub fn run_lint_cli(
    args: &[String],
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut opts = LintOptions {
        workspace_root: cwd,
        project_tsconfig: None,
        fix: false,
        max_warnings: None,
        format: "stylish".to_owned(),
        rule_overrides: HashMap::new(),
    };

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                let _ = writeln!(
                    stdout,
                    "Usage: ngrs lint [options]\n\nOptions:\n  -p, --project <tsconfig>   Path to tsconfig.json\n  --fix                      Automatically fix safe lint issues\n  --format <stylish|json>    Output format (default: stylish)\n  --max-warnings <n>         Fail if warning count exceeds <n>\n  --rule <name=off|warn|error> Override rule severity"
                );
                return 0;
            }
            "--fix" => opts.fix = true,
            "-p" | "--project" if i + 1 < args.len() => {
                i += 1;
                opts.project_tsconfig = Some(PathBuf::from(&args[i]));
            }
            "--format" if i + 1 < args.len() => {
                i += 1;
                opts.format = args[i].clone();
            }
            "--max-warnings" if i + 1 < args.len() => {
                i += 1;
                opts.max_warnings = args[i].parse().ok();
            }
            "--rule" if i + 1 < args.len() => {
                i += 1;
                if let Some((k, v)) = args[i].split_once('=') {
                    let sev = match v {
                        "off" | "0" => RuleSeverity::Off,
                        "error" | "2" => RuleSeverity::Error,
                        _ => RuleSeverity::Warn,
                    };
                    opts.rule_overrides.insert(k.trim().to_owned(), sev);
                }
            }
            _ => {}
        }
        i += 1;
    }

    let report = lint_project(&opts);
    if opts.format == "json" {
        if let Ok(s) = serde_json::to_string_pretty(&report) {
            let _ = writeln!(stdout, "{s}");
        }
    } else {
        let mut current_file = String::new();
        for d in &report.diagnostics {
            if d.file != current_file {
                if !current_file.is_empty() {
                    let _ = writeln!(stdout);
                }
                let _ = writeln!(stdout, "{}", d.file);
                current_file = d.file.clone();
            }
            let badge = match d.severity {
                RuleSeverity::Error => "error",
                RuleSeverity::Warn => "warning",
                RuleSeverity::Off => "off",
            };
            let _ = writeln!(
                stdout,
                "  {}:{}  {:7}  {}  {}",
                d.line, d.column, badge, d.message, d.rule
            );
        }
        if !report.fixed_files.is_empty() {
            let _ = writeln!(
                stdout,
                "\nFixed {} file(s) automatically.",
                report.fixed_files.len()
            );
        }
        let _ = writeln!(
            stdout,
            "\nChecked {} file(s): {} error(s), {} warning(s).",
            report.checked_files, report.error_count, report.warning_count
        );
    }

    if report.error_count > 0 {
        return 1;
    }
    if let Some(max_w) = opts.max_warnings
        && report.warning_count > max_w
    {
        let _ = writeln!(
            stderr,
            "[ngrs lint] Warning count ({}) exceeded --max-warnings ({max_w}).",
            report.warning_count
        );
        return 1;
    }
    0
}
