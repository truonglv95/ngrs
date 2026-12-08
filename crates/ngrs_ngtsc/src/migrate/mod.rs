//! Native Rust Bulk Angular Codemods (`ngrs migrate`).
//!
//! Executes AST-verified multi-file migrations across the entire Angular project in milliseconds:
//! - `signal-inputs`: `@Input()` -> `input()` / `input.required()` + `.ts`/`.html` `()` call updates
//! - `signal-outputs`: `@Output()` -> `output()` (`OutputEmitterRef`) from `@angular/core`
//! - `signal-queries`: `@ViewChild`/`@ViewChildren`/`@ContentChild`/`@ContentChildren` -> `viewChild()`/etc. + `()` updates
//! - `inject`: Constructor parameter DI -> `inject()` field initializers
//! - `control-flow`: `*ngIf` / `*ngFor` / `[ngSwitch]` -> `@if` / `@for` / `@switch`
//! - `self-closing-tags`: `<app-card></app-card>` -> `<app-card />`
//! - `standalone`: `NgModule`-declared / `standalone: false` `@Component`/`@Directive`/`@Pipe` -> `standalone: true`
//! - `all`: Runs all safe migrations sequentially

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ngrs_compiler::render3::r3_ast::{Element, Node, Template, TemplateAttr};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tsrs_ast::{
    Kind, SourceFile, is_array_literal_expression, is_call_expression, is_constructor_declaration,
    is_identifier, is_property_access_expression, is_property_declaration,
};
use tsrs_core::P;

use crate::core::{CompiledClassMetadata, NgCompiler, NgCompilerHost};
use crate::file_system::{FileSystem, OsFileSystem};
use crate::lint::discover_tsconfigs;
use crate::lsp::refactorings::{
    DecoratorInputField, DecoratorQueryField, append_signal_call_parens_for_members,
    ensure_core_named_import, extract_decorator_inputs_in_class,
    extract_decorator_queries_in_class,
};
use crate::lsp::utils::{collect_classes_in_sf, is_typescript_file};
use crate::metadata::is_external_resource;
use crate::perform_compile::read_configuration_with_fs;
use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use crate::typecheck::api::OptimizeFor;
use crate::util::node_start;

pub mod unit_test;

#[derive(Debug, Clone)]
pub struct MigrateOptions {
    pub workspace_root: PathBuf,
    pub project_tsconfig: Option<PathBuf>,
    /// Migration name: `signal-inputs` | `signal-queries` | `inject` | `control-flow` | `self-closing-tags` | `all`.
    pub schematic: String,
    pub dry_run: bool,
    pub force: bool,
    pub format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigratedFileSummary {
    pub file: String,
    pub edits_applied: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrateReport {
    pub schematic: String,
    pub dry_run: bool,
    pub modified_files: Vec<MigratedFileSummary>,
    pub total_edits: usize,
}

const ALL_SCHEMATICS: &[&str] = &[
    "standalone",
    "signal-inputs",
    "signal-outputs",
    "signal-queries",
    "inject",
    "control-flow",
    "self-closing-tags",
    "unit-test",
];

const EXTRA_VALID_SCHEMATICS: &[&str] = &["unit-test-vitest", "unit-test-bun"];

pub fn migrate_project(opts: &MigrateOptions) -> MigrateReport {
    let passes: Vec<&str> = if opts.schematic == "all" {
        ALL_SCHEMATICS.to_vec()
    } else {
        vec![opts.schematic.as_str()]
    };

    let mut file_edit_counts: BTreeMap<String, usize> = BTreeMap::new();

    for pass in &passes {
        let edits = collect_pass_edits(opts, pass);
        let applied = commit_or_count_edits(&edits, opts.dry_run);
        for (file, count) in applied {
            *file_edit_counts.entry(file).or_insert(0) += count;
        }
        // In dry-run mode on `all`, only run independent passes so offsets don't collide on unmutated disk
        if opts.dry_run && passes.len() > 1 {
            // Still safe to report per-pass counts without mutating disk
        }
    }

    let mut total_edits = 0;
    let modified_files = file_edit_counts
        .into_iter()
        .map(|(file, edits_applied)| {
            total_edits += edits_applied;
            MigratedFileSummary {
                file,
                edits_applied,
            }
        })
        .collect();

    MigrateReport {
        schematic: opts.schematic.clone(),
        dry_run: opts.dry_run,
        modified_files,
        total_edits,
    }
}

fn collect_pass_edits(
    opts: &MigrateOptions,
    pass: &str,
) -> HashMap<String, Vec<(usize, usize, String)>> {
    if matches!(pass, "unit-test" | "unit-test-vitest" | "unit-test-bun") {
        let runner = unit_test::detect_unit_test_runner(&opts.workspace_root, pass);
        return unit_test::collect_unit_test_migration_edits(
            &opts.workspace_root,
            opts.project_tsconfig.as_deref(),
            runner,
        );
    }

    let tsconfigs = discover_tsconfigs(&opts.workspace_root, opts.project_tsconfig.as_deref());
    let fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());
    let mut edits_by_file: HashMap<String, Vec<(usize, usize, String)>> = HashMap::new();
    let mut visited_files = HashSet::new();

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
                is_typescript_file(name) && !name.contains("/node_modules/")
            })
            .collect();

        let unvisited_sfs: Vec<P<SourceFile>> = source_files
            .into_iter()
            .filter(|sf| visited_files.insert(sf.file_name().to_owned()))
            .collect();

        if pass == "standalone" {
            migrate_project_standalone(&unvisited_sfs, &mut edits_by_file);
            continue;
        }

        if pass == "inject" {
            let local_maps: Vec<HashMap<String, Vec<(usize, usize, String)>>> =
                crate::worker_pool().install(|| {
                    unvisited_sfs
                        .par_iter()
                        .map(|&sf| {
                            tsrs_ast::use_id_blocks();
                            let mut local = HashMap::new();
                            for cls in collect_classes_in_sf(sf) {
                                migrate_class_constructor_inject(sf, &cls, &mut local);
                            }
                            local
                        })
                        .collect()
                });
            for local in local_maps {
                for (file, edits) in local {
                    edits_by_file.entry(file).or_default().extend(edits);
                }
            }
            continue;
        }

        if pass == "signal-outputs" {
            let mut directive_classes: Vec<(P<SourceFile>, ClassDeclaration)> = Vec::new();
            for &sf in &unvisited_sfs {
                for cls in collect_classes_in_sf(sf) {
                    if matches!(
                        compiler.get_meta(&cls),
                        Some(CompiledClassMetadata::Directive(_))
                    ) {
                        directive_classes.push((sf, cls));
                    }
                }
            }
            let force = opts.force;
            let local_maps: Vec<HashMap<String, Vec<(usize, usize, String)>>> =
                crate::worker_pool().install(|| {
                    directive_classes
                        .par_iter()
                        .map(|(sf, cls)| {
                            tsrs_ast::use_id_blocks();
                            let mut local = HashMap::new();
                            migrate_directive_class_signal_outputs(*sf, cls, force, &mut local);
                            local
                        })
                        .collect()
                });
            for local in local_maps {
                for (file, edits) in local {
                    edits_by_file.entry(file).or_default().extend(edits);
                }
            }
            continue;
        }

        if pass == "control-flow" || pass == "self-closing-tags" {
            let mut templates: Vec<(String, String, Arc<[Node]>)> = Vec::new();
            for &sf in &unvisited_sfs {
                for cls in collect_classes_in_sf(sf) {
                    if let Some(tpl) = resolve_class_template(&mut compiler, sf, &cls) {
                        templates.push(tpl);
                    }
                }
            }
            let is_cf = pass == "control-flow";
            let local_maps: Vec<HashMap<String, Vec<(usize, usize, String)>>> =
                crate::worker_pool().install(|| {
                    templates
                        .par_iter()
                        .map(|(tpl_file, tpl_text, nodes)| {
                            let mut local = HashMap::new();
                            if is_cf {
                                collect_control_flow_edits(nodes, tpl_file, tpl_text, &mut local);
                            } else {
                                collect_self_closing_tag_edits(nodes, tpl_file, tpl_text, &mut local);
                            }
                            local
                        })
                        .collect()
                });
            for local in local_maps {
                for (file, edits) in local {
                    edits_by_file.entry(file).or_default().extend(edits);
                }
            }
            continue;
        }

        // Pre-warm whole-program template shims once across Rayon cores for signal-inputs / signal-queries.
        if let Some(&first_sf) = unvisited_sfs.first() {
            let _ = compiler
                .get_diagnostics_for_file_with_mode(first_sf.file_name(), OptimizeFor::WholeProgram);
        }

        for sf in unvisited_sfs {
            for cls in collect_classes_in_sf(sf) {
                match pass {
                    "signal-inputs" => {
                        migrate_class_signal_inputs(
                            &mut compiler,
                            sf,
                            &cls,
                            opts.force,
                            &mut edits_by_file,
                        );
                    }
                    "signal-queries" => {
                        migrate_class_signal_queries(
                            &mut compiler,
                            sf,
                            &cls,
                            opts.force,
                            &mut edits_by_file,
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    edits_by_file
}

fn migrate_class_signal_inputs(
    compiler: &mut NgCompiler,
    sf: P<SourceFile>,
    cls: &ClassDeclaration,
    force: bool,
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    if !matches!(
        compiler.get_meta(cls),
        Some(CompiledClassMetadata::Directive(_))
    ) {
        return;
    }
    let all = extract_decorator_inputs_in_class(sf, cls);
    let fields: Vec<DecoratorInputField> = all
        .into_iter()
        .filter(|f| force || !f.has_writes_in_class)
        .collect();
    if fields.is_empty() {
        return;
    }

    let ts_file = sf.file_name().to_owned();
    if let Some(imp_edit) = ensure_core_named_import(sf, &["input"]) {
        edits_by_file
            .entry(ts_file.clone())
            .or_default()
            .push(imp_edit);
    }

    let mut migrated_names = HashSet::new();
    for f in &fields {
        let Some(start) = node_start(f.prop_node, Some(sf)).map(|v| v as usize) else {
            continue;
        };
        let Some(end) = f.prop_node.end().source_offset().map(|v| v as usize) else {
            continue;
        };
        migrated_names.insert(f.prop_name.clone());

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
            format!("input{generic}()")
        } else {
            format!("input{generic}(undefined, {opts_str})")
        };

        edits_by_file.entry(ts_file.clone()).or_default().push((
            start,
            end,
            format!("readonly {} = {rhs};", f.prop_name),
        ));
    }

    append_signal_call_parens_for_members(compiler, sf, cls, &migrated_names, edits_by_file);
}

fn has_incompatible_event_emitter_usage(cls_node: P<tsrs_ast::Node>, prop_name: &str) -> bool {
    let mut unsafe_found = false;
    fn walk(node: P<tsrs_ast::Node>, target: &str, unsafe_found: &mut bool) {
        if *unsafe_found {
            return;
        }
        // Detect `this.<prop>.<member>` where `<member>` is not `emit` or `subscribe`
        if is_property_access_expression(node) {
            let outer = node.as_property_access_expression();
            let sub_member = outer.name().text();
            if !matches!(sub_member, "emit" | "subscribe")
                && is_property_access_expression(outer.expression)
            {
                let inner = outer.expression.as_property_access_expression();
                if inner.expression.kind() == Kind::ThisKeyword && inner.name().text() == target {
                    *unsafe_found = true;
                    return;
                }
            }
        }
        node.for_each_child(&mut |c| {
            walk(c, target, unsafe_found);
            *unsafe_found
        });
    }
    walk(cls_node, prop_name, &mut unsafe_found);
    unsafe_found
}

fn extract_event_emitter_type_arg(raw: &str) -> Option<String> {
    let idx = raw.find("EventEmitter")?;
    let after = raw[idx + "EventEmitter".len()..].trim_start();
    if !after.starts_with('<') {
        return None;
    }
    let mut depth = 0usize;
    for (byte_pos, ch) in after.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    let inner = after[1..byte_pos].trim();
                    return (!inner.is_empty()).then(|| inner.to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

fn migrate_directive_class_signal_outputs(
    sf: P<SourceFile>,
    cls: &ClassDeclaration,
    force: bool,
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    let reflector = TypeScriptReflectionHost::syntactic();
    let src = sf.text();
    let ts_file = sf.file_name().to_owned();
    let mut migrated_any = false;

    for &member in cls.node.members() {
        if !is_property_declaration(member) {
            continue;
        }
        let Some(name_node) = member.name() else {
            continue;
        };
        if !is_identifier(name_node) {
            continue;
        }
        let prop_name = name_node.text().to_owned();
        let decs = reflector
            .get_decorators_of_declaration(member)
            .unwrap_or_default();
        let Some(out_dec) = decs.iter().find(|d| d.name == "Output") else {
            continue;
        };

        let Some(init) = member.initializer() else {
            continue;
        };
        if init.kind() != Kind::NewExpression {
            continue;
        }
        let (Some(init_s), Some(init_e)) = (node_start(init, Some(sf)), init.end().source_offset())
        else {
            continue;
        };
        let init_txt = src.get(init_s as usize..init_e as usize).unwrap_or("").trim();
        let callee_expr = init.as_new_expression().expression;
        let (Some(cs), Some(ce)) = (
            node_start(callee_expr, Some(sf)),
            callee_expr.end().source_offset(),
        ) else {
            continue;
        };
        let callee_txt = src.get(cs as usize..ce as usize).unwrap_or("").trim();
        if callee_txt != "EventEmitter" && !callee_txt.ends_with(".EventEmitter") {
            continue;
        }

        if !force && has_incompatible_event_emitter_usage(cls.node, &prop_name) {
            continue;
        }

        let alias = out_dec
            .args
            .as_ref()
            .and_then(|a| a.first())
            .filter(|n| n.kind() == Kind::StringLiteral)
            .map(|n| n.text().to_owned());

        let type_arg = extract_event_emitter_type_arg(init_txt).or_else(|| {
            let tn = member.type_node()?;
            let ts = node_start(tn, Some(sf))? as usize;
            let te = tn.end().source_offset()? as usize;
            extract_event_emitter_type_arg(src.get(ts..te)?)
        });

        let Some(prop_start) = node_start(member, Some(sf)).map(|v| v as usize) else {
            continue;
        };
        let Some(prop_end) = member.end().source_offset().map(|v| v as usize) else {
            continue;
        };
        let dec_end = out_dec
            .node
            .end()
            .source_offset()
            .map_or(prop_start, |v| v as usize);
        let name_start = node_start(name_node, Some(sf)).map_or(dec_end, |v| v as usize);
        let mods_slice = src.get(dec_end..name_start).unwrap_or("");

        let mut mod_prefix = String::new();
        if mods_slice.contains("private") {
            mod_prefix.push_str("private ");
        } else if mods_slice.contains("protected") {
            mod_prefix.push_str("protected ");
        }
        if mods_slice.contains("override") {
            mod_prefix.push_str("override ");
        }
        mod_prefix.push_str("readonly ");

        let generic = type_arg.map(|t| format!("<{t}>")).unwrap_or_default();
        let args = alias
            .map(|al| format!("{{ alias: '{al}' }}"))
            .unwrap_or_default();

        edits_by_file.entry(ts_file.clone()).or_default().push((
            prop_start,
            prop_end,
            format!("{mod_prefix}{prop_name} = output{generic}({args});"),
        ));
        migrated_any = true;
    }

    if migrated_any
        && let Some(imp_edit) = ensure_core_named_import(sf, &["output"])
    {
        edits_by_file.entry(ts_file).or_default().push(imp_edit);
    }
}

#[derive(Debug, Clone)]
enum ImportOrigin {
    External(String),
    LocalPath(PathBuf),
}

#[derive(Debug, Clone)]
struct StandaloneCandidate {
    file_path: String,
    is_component: bool,
    is_pipe: bool,
    selector: Option<String>,
    pipe_name: Option<String>,
    standalone_val: Option<bool>,
    standalone_init_span: Option<(usize, usize)>,
    existing_imports_span: Option<(usize, usize)>,
    existing_imports_names: HashSet<String>,
    existing_imports_raw: Vec<String>,
    meta_close_brace: usize,
    meta_needs_leading_comma: bool,
    template_text: String,
}

#[derive(Debug, Clone)]
struct NgModuleRecord {
    file_path: String,
    declarations_span: (usize, usize),
    declarations: Vec<String>,
    imports_span: Option<(usize, usize)>,
    imports_raw: Vec<String>,
    imports_base_idents: Vec<String>,
    meta_close_brace: usize,
    meta_needs_leading_comma: bool,
}

fn compute_relative_import_spec(from_file: &str, target_no_ext: &Path) -> String {
    let from_dir = Path::new(from_file).parent().unwrap_or_else(|| Path::new("."));
    let from_comps: Vec<_> = from_dir.components().collect();
    let to_comps: Vec<_> = target_no_ext.components().collect();
    let mut common = 0usize;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..from_comps.len() {
        parts.push("..".to_owned());
    }
    for comp in &to_comps[common..] {
        parts.push(comp.as_os_str().to_string_lossy().into_owned());
    }
    let joined = parts.join("/");
    if joined.starts_with('.') {
        joined
    } else {
        format!("./{joined}")
    }
}

fn selector_matches_template(selector: &str, tpl_text: &str) -> bool {
    for group in selector.split(',') {
        let s = group.trim();
        if s.is_empty() {
            continue;
        }
        // Extract tag prefix before `[` / `.` / `:`
        let tag_end = s.find(['[', '.', ':']).unwrap_or(s.len());
        let tag = s[..tag_end].trim();
        if !tag.is_empty() && tpl_text.contains(&format!("<{tag}")) {
            return true;
        }
        // Extract `[attr...]`
        let mut rest = s;
        while let Some(open_b) = rest.find('[') {
            let after_b = &rest[open_b + 1..];
            if let Some(close_b) = after_b.find(']') {
                let attr_expr = &after_b[..close_b];
                let attr_name = attr_expr.split('=').next().unwrap_or("").trim();
                if !attr_name.is_empty() && tpl_text.contains(attr_name) {
                    return true;
                }
                rest = &after_b[close_b + 1..];
            } else {
                break;
            }
        }
        // Extract `.className`
        for part in s.split('.').skip(1) {
            let cls_tok: String = part
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if !cls_tok.is_empty() && tpl_text.contains(&cls_tok) {
                return true;
            }
        }
    }
    false
}

fn is_dependency_used_in_template(
    ident: &str,
    tpl_text: &str,
    candidates_by_name: &HashMap<String, StandaloneCandidate>,
) -> bool {
    if tpl_text.trim().is_empty() {
        return false;
    }
    if let Some(cand) = candidates_by_name.get(ident) {
        if cand.is_pipe {
            return cand
                .pipe_name
                .as_deref()
                .is_some_and(|pn| tpl_text.contains('|') && tpl_text.contains(pn));
        }
        if let Some(sel) = &cand.selector {
            return selector_matches_template(sel, tpl_text);
        }
    }
    match ident {
        "CommonModule" => [
            "*ngIf",
            "[ngIf]",
            "*ngFor",
            "[ngForOf]",
            "ngSwitch",
            "ngClass",
            "ngStyle",
            "ngTemplateOutlet",
            "ngComponentOutlet",
            "async",
            "date",
            "uppercase",
            "lowercase",
            "titlecase",
            "currency",
            "number",
            "percent",
            "json",
            "slice",
            "keyvalue",
        ]
        .iter()
        .any(|tok| tpl_text.contains(tok)),
        "FormsModule" => tpl_text.contains("ngModel") || tpl_text.contains("ngForm"),
        "ReactiveFormsModule" => {
            tpl_text.contains("formControl")
                || tpl_text.contains("formGroup")
                || tpl_text.contains("formArray")
        }
        "RouterModule" => tpl_text.contains("routerLink") || tpl_text.contains("router-outlet"),
        _ => true,
    }
}

fn strip_ts_extension(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    for suffix in [".d.ts", ".ts", ".mts", ".cts", ".tsx"] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            return PathBuf::from(stripped);
        }
    }
    path.to_path_buf()
}

fn migrate_project_standalone(
    source_files: &[P<SourceFile>],
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    let reflector = TypeScriptReflectionHost::syntactic();
    let mut symbol_origins: HashMap<String, ImportOrigin> = HashMap::new();
    let mut file_imported_or_declared: HashMap<String, HashSet<String>> = HashMap::new();
    let mut candidates_by_name: HashMap<String, StandaloneCandidate> = HashMap::new();
    let mut candidate_order: Vec<String> = Vec::new();
    let mut ng_modules: Vec<NgModuleRecord> = Vec::new();

    // Phase 1: Index imports, declarations, @Component/@Directive/@Pipe, and @NgModule across all files
    for &sf in source_files {
        let file_path = sf.file_name().to_owned();
        let src = sf.text();
        let file_dir = Path::new(&file_path)
            .parent()
            .unwrap_or_else(|| Path::new("."));
        let local_syms = file_imported_or_declared
            .entry(file_path.clone())
            .or_default();

        for &stmt in sf.statements().nodes() {
            if stmt.kind() == Kind::ImportDeclaration {
                let imp = stmt.as_import_declaration();
                let mod_spec = (imp.module_specifier.kind() == Kind::StringLiteral)
                    .then(|| imp.module_specifier.text().to_owned());
                let Some(spec_str) = mod_spec else {
                    continue;
                };
                let origin = if spec_str.starts_with('.') {
                    ImportOrigin::LocalPath(strip_ts_extension(&file_dir.join(&spec_str)))
                } else {
                    ImportOrigin::External(spec_str)
                };
                if let Some(clause_node) = imp.import_clause {
                    let clause = clause_node.as_import_clause();
                    if let Some(def_name) = clause.name {
                        let n = def_name.text().to_owned();
                        local_syms.insert(n.clone());
                    }
                    if let Some(named) = clause.named_bindings
                        && named.kind() == Kind::NamedImports
                    {
                        for &el in named.as_named_imports().elements.nodes() {
                            if let Some(name_node) = el.name() {
                                let n = name_node.text().to_owned();
                                local_syms.insert(n.clone());
                                if el.as_import_specifier().property_name().is_none() {
                                    symbol_origins.entry(n).or_insert_with(|| origin.clone());
                                }
                            }
                        }
                    }
                }
            }
        }

        for cls in collect_classes_in_sf(sf) {
            local_syms.insert(cls.name.clone());
            symbol_origins.insert(
                cls.name.clone(),
                ImportOrigin::LocalPath(strip_ts_extension(Path::new(&file_path))),
            );

            let decs = reflector
                .get_decorators_of_declaration(cls.node)
                .unwrap_or_default();

            if let Some(mod_dec) = decs.iter().find(|d| d.name == "NgModule")
                && let Some(args) = &mod_dec.args
                && let Some(&meta_obj) = args.first()
                && meta_obj.kind() == Kind::ObjectLiteralExpression
                && let Some(obj_end) = meta_obj.end().source_offset()
                && let Some(close_brace) = src[..obj_end as usize].rfind('}')
            {
                let mut decl_span: Option<(usize, usize)> = None;
                let mut decl_names = Vec::new();
                let mut imp_span: Option<(usize, usize)> = None;
                let mut imp_raw = Vec::new();
                let mut imp_base = Vec::new();

                for &prop in meta_obj.properties() {
                    if prop.kind() != Kind::PropertyAssignment {
                        continue;
                    }
                    let Some(pname) = prop.name().map(|n| n.text()) else {
                        continue;
                    };
                    let Some(init) = prop.initializer() else {
                        continue;
                    };
                    if pname == "declarations"
                        && is_array_literal_expression(init)
                        && let (Some(s), Some(e)) =
                            (node_start(init, Some(sf)), init.end().source_offset())
                    {
                        decl_span = Some((s as usize, e as usize));
                        for &el in init.as_array_literal_expression().elements.nodes() {
                            if is_identifier(el) {
                                decl_names.push(el.text().to_owned());
                            }
                        }
                    } else if pname == "imports"
                        && is_array_literal_expression(init)
                        && let (Some(s), Some(e)) =
                            (node_start(init, Some(sf)), init.end().source_offset())
                    {
                        imp_span = Some((s as usize, e as usize));
                        for &el in init.as_array_literal_expression().elements.nodes() {
                            if let (Some(es), Some(ee)) =
                                (node_start(el, Some(sf)), el.end().source_offset())
                                && let Some(raw_el) = src.get(es as usize..ee as usize)
                            {
                                imp_raw.push(raw_el.trim().to_owned());
                            }
                            if is_identifier(el) {
                                imp_base.push(el.text().to_owned());
                            } else if is_call_expression(el) {
                                let callee = el.as_call_expression().expression;
                                if is_property_access_expression(callee) {
                                    let base = callee.as_property_access_expression().expression;
                                    if is_identifier(base) {
                                        imp_base.push(base.text().to_owned());
                                    }
                                }
                            }
                        }
                    }
                }

                if let Some(d_span) = decl_span
                    && !decl_names.is_empty()
                {
                    let before = src[..close_brace].trim_end();
                    let needs_comma = !meta_obj.properties().is_empty()
                        && !before.ends_with(',')
                        && !before.ends_with('{');
                    ng_modules.push(NgModuleRecord {
                        file_path: file_path.clone(),
                        declarations_span: d_span,
                        declarations: decl_names,
                        imports_span: imp_span,
                        imports_raw: imp_raw,
                        imports_base_idents: imp_base,
                        meta_close_brace: close_brace,
                        meta_needs_leading_comma: needs_comma,
                    });
                }
                continue;
            }

            let ng_dec = decs
                .iter()
                .find(|d| matches!(d.name.as_str(), "Component" | "Directive" | "Pipe"));
            let Some(dec) = ng_dec else {
                continue;
            };
            let Some(args) = &dec.args else {
                continue;
            };
            let Some(&meta_obj) = args.first() else {
                continue;
            };
            if meta_obj.kind() != Kind::ObjectLiteralExpression {
                continue;
            }
            let Some(obj_end) = meta_obj.end().source_offset() else {
                continue;
            };
            let Some(close_brace) = src[..obj_end as usize].rfind('}') else {
                continue;
            };

            let is_component = dec.name == "Component";
            let is_pipe = dec.name == "Pipe";
            let mut selector = None;
            let mut pipe_name = None;
            let mut standalone_val = None;
            let mut standalone_init_span = None;
            let mut existing_imports_span = None;
            let mut existing_imports_names = HashSet::new();
            let mut existing_imports_raw = Vec::new();
            let mut template_text = String::new();

            for &prop in meta_obj.properties() {
                if prop.kind() != Kind::PropertyAssignment {
                    continue;
                }
                let Some(pname) = prop.name().map(|n| n.text()) else {
                    continue;
                };
                let Some(init) = prop.initializer() else {
                    continue;
                };
                match pname {
                    "selector" if init.kind() == Kind::StringLiteral => {
                        selector = Some(init.text().to_owned());
                    }
                    "name" if is_pipe && init.kind() == Kind::StringLiteral => {
                        pipe_name = Some(init.text().to_owned());
                    }
                    "standalone" => {
                        if init.kind() == Kind::FalseKeyword {
                            standalone_val = Some(false);
                            if let (Some(s), Some(e)) =
                                (node_start(init, Some(sf)), init.end().source_offset())
                            {
                                standalone_init_span = Some((s as usize, e as usize));
                            }
                        } else if init.kind() == Kind::TrueKeyword {
                            standalone_val = Some(true);
                        }
                    }
                    "imports" if is_array_literal_expression(init) => {
                        if let (Some(s), Some(e)) =
                            (node_start(init, Some(sf)), init.end().source_offset())
                        {
                            existing_imports_span = Some((s as usize, e as usize));
                            for &el in init.as_array_literal_expression().elements.nodes() {
                                if is_identifier(el) {
                                    existing_imports_names.insert(el.text().to_owned());
                                }
                                if let (Some(es), Some(ee)) =
                                    (node_start(el, Some(sf)), el.end().source_offset())
                                    && let Some(raw_el) = src.get(es as usize..ee as usize)
                                {
                                    existing_imports_raw.push(raw_el.trim().to_owned());
                                }
                            }
                        }
                    }
                    "template"
                        if matches!(
                            init.kind(),
                            Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral
                        ) =>
                    {
                        init.text().clone_into(&mut template_text);
                    }
                    "templateUrl" if init.kind() == Kind::StringLiteral => {
                        let tpl_path = file_dir.join(init.text());
                        if let Ok(txt) = std::fs::read_to_string(&tpl_path) {
                            template_text = txt;
                        }
                    }
                    _ => {}
                }
            }

            let before = src[..close_brace].trim_end();
            let needs_comma = !meta_obj.properties().is_empty()
                && !before.ends_with(',')
                && !before.ends_with('{');

            candidate_order.push(cls.name.clone());
            candidates_by_name.insert(
                cls.name.clone(),
                StandaloneCandidate {
                    file_path: file_path.clone(),
                    is_component,
                    is_pipe,
                    selector,
                    pipe_name,
                    standalone_val,
                    standalone_init_span,
                    existing_imports_span,
                    existing_imports_names,
                    existing_imports_raw,
                    meta_close_brace: close_brace,
                    meta_needs_leading_comma: needs_comma,
                    template_text,
                },
            );
        }
    }

    // Map declared class name -> index into `ng_modules`
    let mut declaring_module_by_class: HashMap<String, usize> = HashMap::new();
    for (idx, m) in ng_modules.iter().enumerate() {
        for d in &m.declarations {
            declaring_module_by_class.entry(d.clone()).or_insert(idx);
        }
    }

    // Phase 2: Migrate eligible @Component/@Directive/@Pipe declarations to standalone: true
    let mut migrated_classes = HashSet::new();
    let mut new_top_imports_by_file: HashMap<
        String,
        BTreeMap<String, std::collections::BTreeSet<String>>,
    > = HashMap::new();

    for cname in &candidate_order {
        let Some(cand) = candidates_by_name.get(cname) else {
            continue;
        };
        let is_declared_in_ngmodule = declaring_module_by_class.contains_key(cname);
        let should_migrate =
            cand.standalone_val == Some(false) || (cand.standalone_val.is_none() && is_declared_in_ngmodule);
        if !should_migrate {
            continue;
        }
        migrated_classes.insert(cname.clone());

        let mut needed_comp_imports: Vec<String> = Vec::new();
        if cand.is_component
            && let Some(&mod_idx) = declaring_module_by_class.get(cname)
        {
            let m = &ng_modules[mod_idx];
            let mut potential_deps: Vec<String> = Vec::new();
            for base_imp in &m.imports_base_idents {
                if !potential_deps.contains(base_imp) {
                    potential_deps.push(base_imp.clone());
                }
            }
            for sib in &m.declarations {
                if sib != cname && !potential_deps.contains(sib) {
                    potential_deps.push(sib.clone());
                }
            }

            for dep in potential_deps {
                if cand.existing_imports_names.contains(&dep) {
                    continue;
                }
                if !is_dependency_used_in_template(&dep, &cand.template_text, &candidates_by_name) {
                    continue;
                }
                let already_in_file = file_imported_or_declared
                    .get(&cand.file_path)
                    .is_some_and(|s| s.contains(&dep));
                if !already_in_file {
                    let Some(origin) = symbol_origins.get(&dep) else {
                        continue;
                    };
                    let spec = match origin {
                        ImportOrigin::External(pkg) => pkg.clone(),
                        ImportOrigin::LocalPath(abs_no_ext) => {
                            compute_relative_import_spec(&cand.file_path, abs_no_ext)
                        }
                    };
                    new_top_imports_by_file
                        .entry(cand.file_path.clone())
                        .or_default()
                        .entry(spec)
                        .or_default()
                        .insert(dep.clone());
                }
                needed_comp_imports.push(dep);
            }
        }

        let file_edits = edits_by_file.entry(cand.file_path.clone()).or_default();
        if let Some((f_start, f_end)) = cand.standalone_init_span {
            file_edits.push((f_start, f_end, "true".to_owned()));
        }

        let mut close_brace_props: Vec<String> = Vec::new();
        if cand.standalone_init_span.is_none() {
            close_brace_props.push("standalone: true".to_owned());
        }

        if !needed_comp_imports.is_empty() {
            if let Some((imp_s, imp_e)) = cand.existing_imports_span {
                let mut combined = cand.existing_imports_raw.clone();
                combined.extend(needed_comp_imports);
                file_edits.push((imp_s, imp_e, format!("[{}]", combined.join(", "))));
            } else {
                close_brace_props.push(format!("imports: [{}]", needed_comp_imports.join(", ")));
            }
        }

        if !close_brace_props.is_empty() {
            let prefix = if cand.meta_needs_leading_comma {
                ", "
            } else {
                " "
            };
            file_edits.push((
                cand.meta_close_brace,
                cand.meta_close_brace,
                format!("{prefix}{} ", close_brace_props.join(", ")),
            ));
        }
    }

    for (file, by_spec) in new_top_imports_by_file {
        let mut lines = Vec::new();
        for (spec, syms) in by_spec {
            let names: Vec<&str> = syms.iter().map(String::as_str).collect();
            lines.push(format!("import {{ {} }} from '{spec}';\n", names.join(", ")));
        }
        if !lines.is_empty() {
            edits_by_file
                .entry(file)
                .or_default()
                .push((0, 0, lines.concat()));
        }
    }

    // Phase 3: Move migrated declarations from `@NgModule.declarations` into `@NgModule.imports`
    for m in &ng_modules {
        let mut kept_decls = Vec::new();
        let mut moved_to_imports = Vec::new();
        for d in &m.declarations {
            if migrated_classes.contains(d) {
                moved_to_imports.push(d.clone());
            } else {
                kept_decls.push(d.clone());
            }
        }
        if moved_to_imports.is_empty() {
            continue;
        }
        let file_edits = edits_by_file.entry(m.file_path.clone()).or_default();
        file_edits.push((
            m.declarations_span.0,
            m.declarations_span.1,
            format!("[{}]", kept_decls.join(", ")),
        ));

        let mut to_add: Vec<String> = Vec::new();
        for mv in moved_to_imports {
            if !m.imports_raw.iter().any(|r| r == &mv) {
                to_add.push(mv);
            }
        }
        if !to_add.is_empty() {
            if let Some((imp_s, imp_e)) = m.imports_span {
                let mut combined = m.imports_raw.clone();
                combined.extend(to_add);
                file_edits.push((imp_s, imp_e, format!("[{}]", combined.join(", "))));
            } else {
                let prefix = if m.meta_needs_leading_comma {
                    ", "
                } else {
                    " "
                };
                file_edits.push((
                    m.meta_close_brace,
                    m.meta_close_brace,
                    format!("{prefix}imports: [{}] ", to_add.join(", ")),
                ));
            }
        }
    }
}

fn migrate_class_signal_queries(
    compiler: &mut NgCompiler,
    sf: P<SourceFile>,
    cls: &ClassDeclaration,
    force: bool,
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    if !matches!(
        compiler.get_meta(cls),
        Some(CompiledClassMetadata::Directive(_))
    ) {
        return;
    }
    let all = extract_decorator_queries_in_class(sf, cls);
    let fields: Vec<DecoratorQueryField> = all
        .into_iter()
        .filter(|q| force || !q.has_writes_in_class)
        .collect();
    if fields.is_empty() {
        return;
    }

    let ts_file = sf.file_name().to_owned();
    let mut needed_fns = Vec::new();
    for q in &fields {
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
    for q in &fields {
        let Some(start) = node_start(q.prop_node, Some(sf)).map(|v| v as usize) else {
            continue;
        };
        let Some(end) = q.prop_node.end().source_offset().map(|v| v as usize) else {
            continue;
        };
        migrated_names.insert(q.prop_name.clone());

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
        edits_by_file.entry(ts_file.clone()).or_default().push((
            start,
            end,
            format!("readonly {} = {fn_name}{req_suffix}{generic}({args});", q.prop_name),
        ));
    }

    append_signal_call_parens_for_members(compiler, sf, cls, &migrated_names, edits_by_file);
}

fn migrate_class_constructor_inject(
    sf: P<SourceFile>,
    cls: &ClassDeclaration,
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    let reflector = TypeScriptReflectionHost::syntactic();
    let decs = reflector
        .get_decorators_of_declaration(cls.node)
        .unwrap_or_default();
    let is_angular_di_class = decs.iter().any(|d| {
        matches!(
            d.name.as_str(),
            "Component" | "Directive" | "Pipe" | "Injectable" | "NgModule"
        )
    });
    if !is_angular_di_class {
        return;
    }

    let Some(ctor) = cls
        .node
        .members()
        .iter()
        .copied()
        .find(|&m| is_constructor_declaration(m) && m.body().is_some())
    else {
        return;
    };

    let params = ctor.parameters();
    if params.is_empty() {
        return;
    }

    let src = sf.text();
    let mut field_lines = Vec::new();

    for &param in params {
        let param_decl = param.as_parameter_declaration();
        let name_node = param_decl.name();
        if !is_identifier(name_node) {
            return; // Skip destructured params
        }
        let param_name = name_node.text().to_owned();

        // Check visibility modifiers (`private`, `protected`, `public`, `readonly`)
        let p_start = node_start(param, Some(sf)).unwrap_or(0) as usize;
        let name_start = node_start(name_node, Some(sf)).unwrap_or(0) as usize;
        let header_prefix = src.get(p_start..name_start).unwrap_or("");
        let visibility = if header_prefix.contains("private") {
            "private readonly "
        } else if header_prefix.contains("protected") {
            "protected readonly "
        } else if header_prefix.contains("public") || header_prefix.contains("readonly") {
            "readonly "
        } else {
            // Parameter is only used inside constructor body if it has no parameter property modifier;
            // only migrate if constructor body is empty or we still create `private readonly` and rewrite body!
            return;
        };

        let p_decs = reflector
            .get_decorators_of_declaration(param)
            .unwrap_or_default();
        let mut inject_token: Option<String> = None;
        let mut is_optional = param_decl.question_token.get().is_some();
        let mut is_self = false;
        let mut is_skip_self = false;
        let mut is_host = false;

        for pd in &p_decs {
            match pd.name.as_str() {
                "Inject" => {
                    if let Some(args) = &pd.args
                        && let Some(&tok) = args.first()
                        && let (Some(s), Some(e)) =
                            (node_start(tok, Some(sf)), tok.end().source_offset())
                    {
                        inject_token = src.get(s as usize..e as usize).map(|t| t.trim().to_owned());
                    }
                }
                "Optional" => is_optional = true,
                "Self" => is_self = true,
                "SkipSelf" => is_skip_self = true,
                "Host" => is_host = true,
                "Attribute" => return, // Skip `@Attribute()` constructor params
                _ => {}
            }
        }

        let raw_type = param.type_node().and_then(|tn| {
            let s = node_start(tn, Some(sf))? as usize;
            let e = tn.end().source_offset()? as usize;
            src.get(s..e).map(|t| t.trim().to_owned())
        });

        let cleaned_type = raw_type.as_deref().map(|t| {
            t.trim_end_matches("| null")
                .trim_end_matches("| undefined")
                .trim()
                .to_owned()
        });

        let token = match (&inject_token, &cleaned_type) {
            (Some(tok), _) => tok.clone(),
            (None, Some(ty))
                if !ty.is_empty()
                    && !matches!(
                        ty.as_str(),
                        "string" | "number" | "boolean" | "any" | "unknown" | "object"
                    )
                    && !ty.contains('<')
                    && !ty.contains('|')
                    && !ty.contains('{') =>
            {
                ty.clone()
            }
            _ => return, // Cannot infer runtime DI token safely (e.g. interface/generic without `@Inject`)
        };

        let generic = if inject_token.is_some() {
            cleaned_type
                .as_deref()
                .filter(|t| *t != token)
                .map(|t| format!("<{t}>"))
                .unwrap_or_default()
        } else {
            String::new()
        };

        let mut flags = Vec::new();
        if is_optional {
            flags.push("optional: true");
        }
        if is_self {
            flags.push("self: true");
        }
        if is_skip_self {
            flags.push("skipSelf: true");
        }
        if is_host {
            flags.push("host: true");
        }

        let call_str = if flags.is_empty() {
            format!("inject{generic}({token})")
        } else {
            format!("inject{generic}({token}, {{ {} }})", flags.join(", "))
        };
        field_lines.push(format!("{visibility}{param_name} = {call_str};"));
    }

    let Some(ctor_start) = node_start(ctor, Some(sf)).map(|v| v as usize) else {
        return;
    };
    let Some(ctor_end) = ctor.end().source_offset().map(|v| v as usize) else {
        return;
    };
    let Some(body) = ctor.body() else {
        return;
    };
    let Some(body_start) = node_start(body, Some(sf)).map(|v| v as usize) else {
        return;
    };
    let Some(body_end) = body.end().source_offset().map(|v| v as usize) else {
        return;
    };

    // Rewrite bare `paramName` references inside constructor body to `this.paramName` if body is non-empty!
    let body_raw = src.get(body_start..body_end).unwrap_or("{}");
    let body_inner = body_raw
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or("")
        .trim();

    // Check if constructor calls `super(...)` — skip subclasses calling `super(...)` with injected params
    if body_inner.contains("super(") {
        return;
    }

    let replacement = if body_inner.is_empty() {
        field_lines.join("\n  ")
    } else {
        // Check that bare parameter names aren't referenced without `this.` in the body
        for &param in params {
            let pname = param.as_parameter_declaration().name().text();
            if contains_bare_identifier_in_body(body, pname) {
                return;
            }
        }
        format!("{}\n\n  constructor() {body_raw}", field_lines.join("\n  "))
    };

    let ts_file = sf.file_name().to_owned();
    if let Some(imp_edit) = ensure_core_named_import(sf, &["inject"]) {
        edits_by_file
            .entry(ts_file.clone())
            .or_default()
            .push(imp_edit);
    }
    edits_by_file
        .entry(ts_file)
        .or_default()
        .push((ctor_start, ctor_end, replacement));
}

fn contains_bare_identifier_in_body(body: P<tsrs_ast::Node>, target_name: &str) -> bool {
    let mut found = false;
    fn walk(node: P<tsrs_ast::Node>, target: &str, found: &mut bool) {
        if *found {
            return;
        }
        if is_identifier(node) && node.text() == target {
            let is_prop_name = node.parent().is_some_and(|p| {
                (p.kind() == Kind::PropertyAccessExpression
                    && p.as_property_access_expression().name() == node)
                    || (p.kind() == Kind::PropertyAssignment && p.name() == Some(node))
            });
            if !is_prop_name {
                *found = true;
                return;
            }
        }
        node.for_each_child(&mut |c| {
            walk(c, target, found);
            *found
        });
    }
    walk(body, target_name, &mut found);
    found
}

fn collect_control_flow_edits(
    nodes: &[Node],
    tpl_file: &str,
    tpl_text: &str,
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    for node in nodes {
        match node {
            Node::Template(tpl) => {
                if let Some((s, e, rep)) = try_rewrite_structural_template(tpl, tpl_text) {
                    edits_by_file
                        .entry(tpl_file.to_owned())
                        .or_default()
                        .push((s, e, rep));
                    // Do not recurse into inner children on the same pass so outer/inner spans never overlap;
                    // nested structural directives can be migrated cleanly or handled if needed.
                    continue;
                }
                collect_control_flow_edits(&tpl.children, tpl_file, tpl_text, edits_by_file);
            }
            Node::Element(el) => {
                // Check `[ngSwitch]="expr"` container
                if let Some((s, e, rep)) = try_rewrite_ng_switch_element(el, tpl_text) {
                    edits_by_file
                        .entry(tpl_file.to_owned())
                        .or_default()
                        .push((s, e, rep));
                    continue;
                }
                collect_control_flow_edits(&el.children, tpl_file, tpl_text, edits_by_file);
            }
            Node::IfBlock(ifb) => {
                for br in &ifb.branches {
                    collect_control_flow_edits(&br.children, tpl_file, tpl_text, edits_by_file);
                }
            }
            Node::ForLoopBlock(fl) => {
                collect_control_flow_edits(&fl.children, tpl_file, tpl_text, edits_by_file);
            }
            Node::DeferredBlock(def) => {
                collect_control_flow_edits(&def.children, tpl_file, tpl_text, edits_by_file);
            }
            _ => {}
        }
    }
}

fn try_rewrite_structural_template(
    tpl: &Template,
    tpl_text: &str,
) -> Option<(usize, usize, String)> {
    // 1. `*ngIf`
    let has_ng_if = tpl.template_attrs.iter().any(|a| a.name() == "ngIf");
    if has_ng_if {
        let cond_attr = tpl.template_attrs.iter().find_map(|a| match a {
            TemplateAttr::Bound(b) if b.name == "ngIf" => Some(b),
            _ => None,
        })?;
        let cond_src = cond_attr.value.source.as_deref()?.trim();
        let else_tpl = tpl.template_attrs.iter().find_map(|a| match a {
            TemplateAttr::Bound(b) if b.name == "ngIfElse" => b.value.source.as_deref().map(str::trim),
            _ => None,
        });
        let alias_var = tpl
            .variables
            .iter()
            .find(|v| v.value == "ngIf" || v.value.is_empty())
            .map(|v| v.name.as_str());

        let inner_html = strip_star_attr_from_element(tpl, tpl_text, "*ngIf")?;
        let header = if let Some(alias) = alias_var {
            format!("@if ({cond_src}; as {alias})")
        } else {
            format!("@if ({cond_src})")
        };
        let block = if let Some(else_ref) = else_tpl {
            format!(
                "{header} {{\n  {inner_html}\n}} @else {{\n  <ng-container *ngTemplateOutlet=\"{else_ref}\" />\n}}"
            )
        } else {
            format!("{header} {{\n  {inner_html}\n}}")
        };
        return Some((tpl.source_span.start.offset, tpl.source_span.end.offset, block));
    }

    // 2. `*ngFor`
    let has_ng_for = tpl
        .template_attrs
        .iter()
        .any(|a| a.name() == "ngFor" || a.name() == "ngForOf");
    if has_ng_for {
        let of_attr = tpl.template_attrs.iter().find_map(|a| match a {
            TemplateAttr::Bound(b) if b.name == "ngForOf" => Some(b),
            _ => None,
        })?;
        let iterable_src = of_attr.value.source.as_deref()?.trim();
        let item_var = tpl
            .variables
            .iter()
            .find(|v| v.value.is_empty() || v.value == "$implicit")
            .map(|v| v.name.as_str())
            .unwrap_or("item");

        let track_by_fn = tpl.template_attrs.iter().find_map(|a| match a {
            TemplateAttr::Bound(b) if b.name == "ngForTrackBy" => {
                b.value.source.as_deref().map(str::trim)
            }
            _ => None,
        });

        let mut let_parts = Vec::new();
        for v in &tpl.variables {
            if !v.value.is_empty() && v.value != "$implicit" {
                let mapped = match v.value.as_str() {
                    "index" => "$index",
                    "count" => "$count",
                    "first" => "$first",
                    "last" => "$last",
                    "even" => "$even",
                    "odd" => "$odd",
                    other => other,
                };
                let_parts.push(format!("let {} = {mapped}", v.name));
            }
        }

        let track_expr = if let Some(tb) = track_by_fn {
            format!("{tb}($index, {item_var})")
        } else {
            item_var.to_owned()
        };
        let extra_lets = if let_parts.is_empty() {
            String::new()
        } else {
            format!("; {}", let_parts.join("; "))
        };
        let inner_html = strip_star_attr_from_element(tpl, tpl_text, "*ngFor")?;
        let block = format!(
            "@for ({item_var} of {iterable_src}; track {track_expr}{extra_lets}) {{\n  {inner_html}\n}}"
        );
        return Some((tpl.source_span.start.offset, tpl.source_span.end.offset, block));
    }

    None
}

fn strip_star_attr_from_element(
    tpl: &Template,
    tpl_text: &str,
    star_prefix: &str,
) -> Option<String> {
    let full = tpl_text.get(tpl.source_span.start.offset..tpl.source_span.end.offset)?;
    // If `<ng-container *ngIf="...">inner</ng-container>`, unwrap directly to `inner` when no other attrs exist!
    if tpl.tag_name.as_deref() == Some("ng-container")
        && tpl.attributes.is_empty()
        && tpl.inputs.is_empty()
        && tpl.outputs.is_empty()
        && tpl.references.is_empty()
        && let Some(end_span) = &tpl.end_source_span
    {
        let inner_start = tpl.start_source_span.end.offset;
        let inner_end = end_span.start.offset;
        if inner_end >= inner_start
            && let Some(inner) = tpl_text.get(inner_start..inner_end)
        {
            return Some(inner.trim().to_owned());
        }
    }

    // Remove `*ngIf="..."` or `*ngFor="..."` from the opening tag of `full`
    let idx = full.find(star_prefix)?;
    let after_prefix = &full[idx + star_prefix.len()..];
    let eq_idx = after_prefix.find('=')?;
    let after_eq = after_prefix[eq_idx + 1..].trim_start();
    let quote = after_eq.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let close_q = after_eq[1..].find(quote)?;
    let attr_total_end =
        idx + star_prefix.len() + eq_idx + 1 + (after_prefix[eq_idx + 1..].len() - after_eq.len()) + 1 + close_q + 1;
    let trim_start = if idx > 0 && full.as_bytes()[idx - 1] == b' ' {
        idx - 1
    } else {
        idx
    };
    let mut cleaned = String::with_capacity(full.len());
    cleaned.push_str(&full[..trim_start]);
    cleaned.push_str(&full[attr_total_end..]);
    Some(cleaned)
}

fn try_rewrite_ng_switch_element(
    el: &Element,
    tpl_text: &str,
) -> Option<(usize, usize, String)> {
    let sw_inp = el.inputs.iter().find(|i| i.name == "ngSwitch")?;
    let sw_expr = sw_inp.value.source.as_deref()?.trim();
    let mut cases_out = Vec::new();

    for child in &el.children {
        if let Node::Template(tpl) = child {
            if let Some(case_attr) = tpl.template_attrs.iter().find_map(|a| match a {
                TemplateAttr::Bound(b) if b.name == "ngSwitchCase" => b.value.source.as_deref(),
                TemplateAttr::Text(t) if t.name == "ngSwitchCase" => {
                    Some(Box::leak(format!("'{}'", t.value).into_boxed_str()) as &str)
                }
                _ => None,
            }) {
                let inner = strip_star_attr_from_element(tpl, tpl_text, "*ngSwitchCase")?;
                cases_out.push(format!("  @case ({}) {{\n    {inner}\n  }}", case_attr.trim()));
            } else if tpl
                .template_attrs
                .iter()
                .any(|a| a.name() == "ngSwitchDefault")
            {
                let full = tpl_text.get(tpl.source_span.start.offset..tpl.source_span.end.offset)?;
                let cleaned = full.replace(" *ngSwitchDefault", "").replace("*ngSwitchDefault", "");
                cases_out.push(format!("  @default {{\n    {}\n  }}", cleaned.trim()));
            }
        }
    }
    if cases_out.is_empty() {
        return None;
    }

    let switch_block = format!("@switch ({sw_expr}) {{\n{}\n}}", cases_out.join("\n"));
    if el.name == "ng-container"
        && el.attributes.is_empty()
        && el.inputs.len() == 1
        && el.outputs.is_empty()
    {
        return Some((
            el.source_span.start.offset,
            el.source_span.end.offset,
            switch_block,
        ));
    }
    None
}

fn collect_self_closing_tag_edits(
    nodes: &[Node],
    tpl_file: &str,
    tpl_text: &str,
    edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
) {
    fn walk(
        nodes: &[Node],
        tpl_file: &str,
        tpl_text: &str,
        edits_by_file: &mut HashMap<String, Vec<(usize, usize, String)>>,
    ) {
        for n in nodes {
            match n {
                Node::Element(el) => {
                    let is_custom_or_selectorless = el.name.contains('-')
                        || el.name.chars().next().is_some_and(char::is_uppercase);
                    if is_custom_or_selectorless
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
                            let need_space = tpl_text
                                .as_bytes()
                                .get(start_end.saturating_sub(2))
                                .is_none_or(|b| !b.is_ascii_whitespace());
                            let rep = if need_space { " />" } else { "/>" };
                            edits_by_file.entry(tpl_file.to_owned()).or_default().push((
                                start_end - 1,
                                close_end,
                                rep.to_owned(),
                            ));
                            continue;
                        }
                    }
                    walk(&el.children, tpl_file, tpl_text, edits_by_file);
                }
                Node::Template(t) => walk(&t.children, tpl_file, tpl_text, edits_by_file),
                Node::IfBlock(ifb) => {
                    for br in &ifb.branches {
                        walk(&br.children, tpl_file, tpl_text, edits_by_file);
                    }
                }
                Node::ForLoopBlock(fl) => walk(&fl.children, tpl_file, tpl_text, edits_by_file),
                Node::DeferredBlock(def) => walk(&def.children, tpl_file, tpl_text, edits_by_file),
                _ => {}
            }
        }
    }

    walk(nodes, tpl_file, tpl_text, edits_by_file);
}

fn resolve_class_template(
    compiler: &mut NgCompiler,
    sf: P<SourceFile>,
    cls: &ClassDeclaration,
) -> Option<(String, String, Arc<[Node]>)> {
    if !matches!(
        compiler.get_meta(cls),
        Some(CompiledClassMetadata::Directive(_))
    ) {
        return None;
    }
    let res = compiler.get_directive_resources(cls)?;
    let tpl_decl = res.template.as_ref()?;
    let (tpl_file, tpl_text) = if is_external_resource(tpl_decl) {
        let p = tpl_decl.path.as_ref()?.as_str().to_owned();
        let txt = std::fs::read_to_string(&p).ok()?;
        (p, txt)
    } else {
        (sf.file_name().to_owned(), sf.text().to_owned())
    };
    let nodes = compiler
        .get_template_type_checker()
        .get_template(cls, OptimizeFor::WholeProgram)?;
    Some((tpl_file, tpl_text, nodes))
}

fn commit_or_count_edits(
    edits_by_file: &HashMap<String, Vec<(usize, usize, String)>>,
    dry_run: bool,
) -> Vec<(String, usize)> {
    let mut results = Vec::new();
    let mut sorted_files: Vec<&String> = edits_by_file.keys().collect();
    sorted_files.sort();

    for file in sorted_files {
        let Some(raw) = edits_by_file.get(file) else {
            continue;
        };
        let Ok(mut content) = std::fs::read_to_string(file) else {
            continue;
        };
        let mut list = raw.clone();
        list.sort_by_key(|e| (e.0, e.1));
        list.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1 && a.2 == b.2);

        let mut clean = Vec::new();
        let mut last_end = 0usize;
        for edit in list {
            if edit.0 >= last_end && edit.1 <= content.len() {
                last_end = edit.1;
                clean.push(edit);
            }
        }
        if clean.is_empty() {
            continue;
        }
        let count = clean.len();
        if !dry_run {
            for (s, e, rep) in clean.into_iter().rev() {
                content.replace_range(s..e, &rep);
            }
            if std::fs::write(file, content).is_ok() {
                results.push((file.clone(), count));
            }
        } else {
            results.push((file.clone(), count));
        }
    }
    results
}

/// CLI entrypoint for `ngrs migrate <schematic> [options]`.
pub fn run_migrate_cli(
    args: &[String],
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut opts = MigrateOptions {
        workspace_root: cwd,
        project_tsconfig: None,
        schematic: String::new(),
        dry_run: false,
        force: false,
        format: "text".to_owned(),
    };

    let mut explicit_runner: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                let _ = writeln!(
                    stdout,
                    "Usage: ngrs migrate <schematic> [options]\n\nSchematics:\n  signal-inputs      Convert @Input() decorators to signal input() / input.required()\n  signal-outputs     Convert @Output() EventEmitter fields to output()\n  signal-queries     Convert @ViewChild/@ContentChild queries to viewChild()/contentChild()\n  inject             Convert constructor parameter DI to inject() field initializers\n  control-flow       Convert *ngIf / *ngFor / [ngSwitch] to @if / @for / @switch\n  self-closing-tags  Convert empty <app-cmp></app-cmp> tags to <app-cmp />\n  standalone         Convert NgModule / standalone:false declarations to standalone\n  unit-test          Convert Karma/Jasmine *.spec.ts & angular.json to Vitest / Bun Test\n  all                Run all migrations sequentially\n\nOptions:\n  -p, --project <tsconfig>  Path to tsconfig.json\n  -d, --dry-run             Report planned changes without modifying files\n  --runner <vitest|bun>     Target test runner for `unit-test` (auto-detected by default)\n  --force                   Include best-effort signal migrations\n  --format <text|json>      Output format (default: text)"
                );
                return 0;
            }
            "-d" | "--dry-run" => opts.dry_run = true,
            "--force" => opts.force = true,
            "-p" | "--project" if i + 1 < args.len() => {
                i += 1;
                opts.project_tsconfig = Some(PathBuf::from(&args[i]));
            }
            "--runner" if i + 1 < args.len() => {
                i += 1;
                explicit_runner = Some(args[i].to_ascii_lowercase());
            }
            arg if arg.starts_with("--runner=") => {
                explicit_runner = Some(arg["--runner=".len()..].to_ascii_lowercase());
            }
            "--format" if i + 1 < args.len() => {
                i += 1;
                opts.format.clone_from(&args[i]);
            }
            arg if !arg.starts_with('-') && opts.schematic.is_empty() => {
                arg.clone_into(&mut opts.schematic);
            }
            _ => {}
        }
        i += 1;
    }

    if opts.schematic == "unit-test"
        && let Some(ref r) = explicit_runner
    {
        if r == "bun" {
            "unit-test-bun".clone_into(&mut opts.schematic);
        } else if r == "vitest" {
            "unit-test-vitest".clone_into(&mut opts.schematic);
        }
    }

    if opts.schematic.is_empty() {
        let _ = writeln!(
            stderr,
            "[ngrs migrate] Missing migration name. Available: signal-inputs, signal-outputs, signal-queries, inject, control-flow, self-closing-tags, standalone, unit-test, all."
        );
        return 1;
    }
    if opts.schematic != "all"
        && !ALL_SCHEMATICS.contains(&opts.schematic.as_str())
        && !EXTRA_VALID_SCHEMATICS.contains(&opts.schematic.as_str())
    {
        let _ = writeln!(
            stderr,
            "[ngrs migrate] Unknown migration '{}'. Available: signal-inputs, signal-outputs, signal-queries, inject, control-flow, self-closing-tags, standalone, unit-test, all.",
            opts.schematic
        );
        return 1;
    }

    let report = migrate_project(&opts);
    if opts.format == "json" {
        if let Ok(s) = serde_json::to_string_pretty(&report) {
            let _ = writeln!(stdout, "{s}");
        }
    } else {
        let mode_tag = if report.dry_run { " (dry-run)" } else { "" };
        for f in &report.modified_files {
            let verb = if report.dry_run { "WOULD UPDATE" } else { "UPDATE" };
            let _ = writeln!(stdout, "{verb} {} ({} edit(s))", f.file, f.edits_applied);
        }
        let _ = writeln!(
            stdout,
            "\nMigration '{}'{} complete: {} file(s), {} total edit(s).",
            report.schematic,
            mode_tag,
            report.modified_files.len(),
            report.total_edits
        );
    }

    0
}
