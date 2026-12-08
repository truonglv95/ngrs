//! Native Rust AST Codemod: Karma / Jasmine -> Vitest & `bun test` (`ngrs migrate unit-test`).
//!
//! Parses all `*.spec.ts` / `*.test.ts` files across the workspace in parallel on Rayon using
//! `tsrs_parser::parse_source_file` and performs exact, non-overlapping AST span rewrites:
//! - `spyOn(obj, 'm').and.returnValue(v)` -> `vi.spyOn(obj, 'm').mockReturnValue(v)`
//! - `.and.callFake(fn)` / `.and.callThrough()` / `.and.resolveTo(v)` / `.and.rejectWith(e)` /
//!   `.and.returnValues(a, b)` / `.and.throwError(e)` / `.and.stub()`
//! - `spyOnProperty(obj, 'prop')` -> `vi.spyOn(obj, 'prop', 'get')`
//! - `jasmine.createSpy(...)` -> `vi.fn()`
//! - `jasmine.createSpyObj<T>('Svc', ['a', 'b'], { p: 1 })` -> `{ a: vi.fn(), b: vi.fn(), p: 1 } as unknown as (T & Record<string, any>)`
//! - `jasmine.SpyObj<T>` / `jasmine.Spy` type annotations
//! - `spy.calls.reset()` / `.count()` / `.any()` / `.mostRecent().args` / `.first().args` / `.argsFor(i)`
//! - `jasmine.any(...)` / `anything()` / `objectContaining(...)` / `arrayContaining(...)` / `stringMatching(...)`
//! - `.toBeTrue()` / `.toBeFalse()` / `.toHaveSize(n)` / `fail(...)`
//! - `jasmine.clock().install()` / `.tick(ms)` / `.uninstall()` / `.mockDate(d)`
//! - `fit` / `fdescribe` / `xit` / `xdescribe` -> `it.only` / `describe.only` / `it.skip` / `describe.skip`
//! - Async `(done: DoneFn) => { ... done(); }` -> `() => new Promise<void>((done, __ngrsReject) => { ... })`
//! - Auto-injects `import { vi } from 'vitest'` (or `'bun:test'`) when `vi` is introduced
//! - Rewrites `@angular-devkit/build-angular:karma` / `@angular/build:karma` in `angular.json` -> `@ngrs/build:unit-test`

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use tsrs_ast::{
    ExternalModuleIndicatorOptions, Kind, ModifierFlags, Node as TsNode, SourceFile,
    SourceFileParseOptions, has_syntactic_modifier, is_array_literal_expression,
    is_arrow_function, is_call_expression, is_function_expression, is_identifier,
    is_object_literal_expression, is_property_access_expression, is_property_assignment,
};
use tsrs_core::{P, ScriptKind, tspath};
use tsrs_parser::parse_source_file;

use crate::util::node_start;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitTestRunnerTarget {
    Vitest,
    Bun,
}

impl UnitTestRunnerTarget {
    pub fn import_module(self) -> &'static str {
        match self {
            Self::Vitest => "vitest",
            Self::Bun => "bun:test",
        }
    }
}

pub fn detect_unit_test_runner(workspace_root: &Path, explicit_schematic: &str) -> UnitTestRunnerTarget {
    if explicit_schematic.ends_with("-bun") {
        return UnitTestRunnerTarget::Bun;
    }
    if explicit_schematic.ends_with("-vitest") {
        return UnitTestRunnerTarget::Vitest;
    }
    if workspace_root.join("bunfig.toml").exists() {
        return UnitTestRunnerTarget::Bun;
    }
    if let Ok(ng_json) = std::fs::read_to_string(workspace_root.join("angular.json"))
        && (ng_json.contains("\"runner\": \"bun\"") || ng_json.contains("\"bundler\": \"bun\""))
    {
        return UnitTestRunnerTarget::Bun;
    }
    UnitTestRunnerTarget::Vitest
}

const IGNORED_SPEC_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".angular",
    ".nx",
    "dist",
    "out-tsc",
    "coverage",
    "target",
    "_submodules",
];

fn collect_spec_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.exists() {
        return;
    }
    if dir.is_file() {
        let name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.ends_with(".spec.ts") || name.ends_with(".test.ts") {
            out.push(dir.to_path_buf());
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|d| d.path())).collect();
    children.sort();
    for path in children {
        if path.is_dir() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if IGNORED_SPEC_DIRS.contains(&name) || name.starts_with('.') {
                continue;
            }
            collect_spec_files(&path, out);
        } else {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.ends_with(".spec.ts") || name.ends_with(".test.ts") {
                out.push(path);
            }
        }
    }
}

pub fn collect_unit_test_migration_edits(
    workspace_root: &Path,
    project_tsconfig: Option<&Path>,
    runner: UnitTestRunnerTarget,
) -> HashMap<String, Vec<(usize, usize, String)>> {
    let search_root = project_tsconfig
        .and_then(|p| {
            let abs = if p.is_absolute() {
                p.to_path_buf()
            } else {
                workspace_root.join(p)
            };
            if abs.is_dir() {
                Some(abs)
            } else {
                abs.parent().map(Path::to_path_buf)
            }
        })
        .unwrap_or_else(|| workspace_root.to_path_buf());

    let mut spec_files = Vec::new();
    collect_spec_files(&search_root, &mut spec_files);
    spec_files.sort();
    spec_files.dedup();

    let per_file: Vec<Option<(String, Vec<(usize, usize, String)>)>> =
        crate::worker_pool().install(|| {
            spec_files
                .par_iter()
                .map(|spec_path| {
                    tsrs_ast::use_id_blocks();
                    let src = std::fs::read_to_string(spec_path).ok()?;
                    let file_str = spec_path.to_string_lossy().replace('\\', "/");
                    let edits = migrate_single_spec_source(&file_str, &src, runner);
                    tsrs_core::ptr::release_own_arena();
                    if edits.is_empty() {
                        None
                    } else {
                        Some((spec_path.to_string_lossy().into_owned(), edits))
                    }
                })
                .collect()
        });

    let mut edits_by_file: HashMap<String, Vec<(usize, usize, String)>> = HashMap::new();
    for item in per_file.into_iter().flatten() {
        edits_by_file.insert(item.0, item.1);
    }

    // Also migrate `@angular-devkit/build-angular:karma` / `@angular/build:karma` in `angular.json`
    let ng_json_path = workspace_root.join("angular.json");
    if let Ok(ng_json_text) = std::fs::read_to_string(&ng_json_path) {
        let ng_edits = collect_angular_json_karma_edits(&ng_json_text);
        if !ng_edits.is_empty() {
            edits_by_file.insert(ng_json_path.to_string_lossy().into_owned(), ng_edits);
        }
    }

    edits_by_file
}

fn collect_angular_json_karma_edits(text: &str) -> Vec<(usize, usize, String)> {
    let mut edits = Vec::new();
    for needle in [
        "\"@angular-devkit/build-angular:karma\"",
        "\"@angular/build:karma\"",
    ] {
        let mut search_from = 0usize;
        while let Some(rel_pos) = text[search_from..].find(needle) {
            let abs_pos = search_from + rel_pos;
            let end_pos = abs_pos + needle.len();
            edits.push((abs_pos, end_pos, "\"@ngrs/build:unit-test\"".to_owned()));
            search_from = end_pos;
        }
    }
    edits
}

struct SpecMigrationCtx<'a> {
    sf: P<SourceFile>,
    src: &'a str,
    edits: Vec<(usize, usize, String)>,
    used_vi: bool,
}

impl<'a> SpecMigrationCtx<'a> {
    fn span(&self, node: P<TsNode>) -> Option<(usize, usize)> {
        let s = node_start(node, Some(self.sf))? as usize;
        let e = node.end().source_offset()? as usize;
        if s <= e && e <= self.src.len() {
            Some((s, e))
        } else {
            None
        }
    }

    fn slice(&self, node: P<TsNode>) -> Option<&'a str> {
        let (s, e) = self.span(node)?;
        self.src.get(s..e)
    }
}

pub fn migrate_single_spec_source(
    file_path: &str,
    src: &str,
    runner: UnitTestRunnerTarget,
) -> Vec<(usize, usize, String)> {
    let parse_opts = SourceFileParseOptions {
        file_name: file_path.to_owned(),
        path: tspath::Path::new(file_path),
        external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
    };
    let sf = parse_source_file(parse_opts, src, ScriptKind::TS);

    let mut ctx = SpecMigrationCtx {
        sf,
        src,
        edits: Vec::new(),
        used_vi: false,
    };

    visit_spec_node(sf.as_node(), &mut ctx, false);

    if ctx.used_vi && !already_declares_or_imports_vi(sf, src) {
        let import_line = format!("import {{ vi }} from '{}';\n", runner.import_module());
        let insert_pos = find_import_insert_offset(src);
        ctx.edits.push((insert_pos, insert_pos, import_line));
    }

    ctx.edits
}

fn find_import_insert_offset(src: &str) -> usize {
    // Skip leading BOM or block license comment if present
    let mut offset = 0usize;
    let bytes = src.as_bytes();
    while offset < bytes.len() && bytes[offset].is_ascii_whitespace() {
        offset += 1;
    }
    if src[offset..].starts_with("/*")
        && let Some(close_rel) = src[offset..].find("*/")
    {
        let after = offset + close_rel + 2;
        if let Some(nl_rel) = src[after..].find('\n') {
            return after + nl_rel + 1;
        }
        return after;
    }
    0
}

fn already_declares_or_imports_vi(sf: P<SourceFile>, src: &str) -> bool {
    for &stmt in sf.statements.nodes() {
        if stmt.kind() == Kind::ImportDeclaration {
            let imp = stmt.as_import_declaration();
            if let Some(clause) = imp.import_clause
                && let Some(named) = clause.as_import_clause().named_bindings
                && named.kind() == Kind::NamedImports
            {
                for &el in named.as_named_imports().elements.nodes() {
                    if el.name().map_or("", |n| n.text()) == "vi" {
                        return true;
                    }
                }
            }
        }
    }
    src.contains("const vi ") || src.contains("let vi ")
}

fn visit_spec_node(node: P<TsNode>, ctx: &mut SpecMigrationCtx<'_>, inside_done_cb: bool) {
    // 1. TypeReference: `jasmine.SpyObj<T>`, `jasmine.Spy`, `DoneFn`, `jasmine.DoneFn`
    if node.kind() == Kind::TypeReference
        && try_rewrite_jasmine_type_ref(node, ctx)
    {
        return;
    }

    // 2. PropertyAccessExpression: `spy.calls.count()`, `spy.calls.mostRecent().args`, `done.fail`
    if is_property_access_expression(node)
        && try_rewrite_property_access(node, ctx, inside_done_cb)
    {
        return;
    }

    // 3. CallExpression: `spyOn(...)`, `jasmine.*`, `expect(...).toBeTrue()`, `it('...', (done) => ...)`, etc.
    if is_call_expression(node) {
        let (handled_completely, next_done_cb) =
            try_rewrite_call_expression(node, ctx, inside_done_cb);
        if handled_completely {
            return;
        }
        if next_done_cb {
            node.for_each_child(&mut |child| {
                visit_spec_node(child, ctx, true);
                false
            });
            return;
        }
    }

    node.for_each_child(&mut |child| {
        visit_spec_node(child, ctx, inside_done_cb);
        false
    });
}

fn try_rewrite_jasmine_type_ref(node: P<TsNode>, ctx: &mut SpecMigrationCtx<'_>) -> bool {
    let Some((s, e)) = ctx.span(node) else {
        return false;
    };
    let Some(raw) = ctx.src.get(s..e) else {
        return false;
    };
    let trimmed = raw.trim();

    if let Some(after) = trimmed.strip_prefix("jasmine.SpyObj<")
        && let Some(inner_type) = after.strip_suffix('>')
    {
        ctx.edits
            .push((s, e, format!("({} & Record<string, any>)", inner_type.trim())));
        return true;
    }
    if trimmed == "jasmine.Spy" {
        ctx.used_vi = true;
        ctx.edits
            .push((s, e, "ReturnType<typeof vi.fn>".to_owned()));
        return true;
    }
    if trimmed == "DoneFn" || trimmed == "jasmine.DoneFn" {
        ctx.edits.push((s, e, "() => void".to_owned()));
        return true;
    }
    false
}

fn try_rewrite_property_access(
    node: P<TsNode>,
    ctx: &mut SpecMigrationCtx<'_>,
    inside_done_cb: bool,
) -> bool {
    let prop = node.as_property_access_expression();
    let prop_name = prop.name.text();

    // `spy.calls.mostRecent().args` -> `spy.mock.lastCall`
    // `spy.calls.first().args` -> `spy.mock.calls[0]`
    if prop_name == "args" && is_call_expression(prop.expression) {
        let inner_call = prop.expression.as_call_expression();
        if inner_call.arguments.nodes().is_empty()
            && is_property_access_expression(inner_call.expression)
        {
            let method_access = inner_call.expression.as_property_access_expression();
            let method_name = method_access.name.text();
            if (method_name == "mostRecent" || method_name == "first")
                && is_property_access_expression(method_access.expression)
            {
                let calls_access = method_access.expression.as_property_access_expression();
                if calls_access.name.text() == "calls"
                    && let (Some((_, spy_end)), Some((_, full_end))) =
                        (ctx.span(calls_access.expression), ctx.span(node))
                {
                    let rep = if method_name == "mostRecent" {
                        ".mock.lastCall"
                    } else {
                        ".mock.calls[0]"
                    };
                    ctx.edits.push((spy_end, full_end, rep.to_owned()));
                    visit_spec_node(calls_access.expression, ctx, inside_done_cb);
                    return true;
                }
            }
        }
    }

    // `done.fail` inside `(done) => ...` callback -> `__ngrsReject`
    if inside_done_cb
        && prop_name == "fail"
        && is_identifier(prop.expression)
        && prop.expression.text() == "done"
        && let Some((s, e)) = ctx.span(node)
    {
        ctx.edits.push((s, e, "__ngrsReject".to_owned()));
        return true;
    }

    false
}

fn try_rewrite_call_expression(
    node: P<TsNode>,
    ctx: &mut SpecMigrationCtx<'_>,
    inside_done_cb: bool,
) -> (bool, bool) {
    let call = node.as_call_expression();
    let callee = call.expression;
    let args = call.arguments.nodes();

    // A. `it` / `test` / `fit` / `xit` / `fdescribe` / `xdescribe` / `beforeEach` / `afterEach`
    if is_identifier(callee) {
        let name = callee.text();
        if let Some((cs, ce)) = ctx.span(callee) {
            match name {
                "fit" => ctx.edits.push((cs, ce, "it.only".to_owned())),
                "fdescribe" => ctx.edits.push((cs, ce, "describe.only".to_owned())),
                "xit" => ctx.edits.push((cs, ce, "it.skip".to_owned())),
                "xdescribe" => ctx.edits.push((cs, ce, "describe.skip".to_owned())),
                "spyOn" => {
                    ctx.used_vi = true;
                    ctx.edits.push((cs, ce, "vi.spyOn".to_owned()));
                }
                "spyOnProperty" => {
                    ctx.used_vi = true;
                    ctx.edits.push((cs, ce, "vi.spyOn".to_owned()));
                    if args.len() == 2
                        && let Some((_, second_end)) = ctx.span(args[1])
                    {
                        ctx.edits.push((second_end, second_end, ", 'get'".to_owned()));
                    }
                }
                "fail" => {
                    ctx.edits.push((cs, ce, "expect.unreachable".to_owned()));
                }
                _ => {}
            }
        }

        // Check for Jasmine `(done)` async callback parameter on `it` / `fit` / `xit` / `test` / `beforeEach` / `afterEach`
        if matches!(
            name,
            "it" | "fit" | "xit" | "test" | "beforeEach" | "afterEach"
        ) {
            let cb_opt = if matches!(name, "beforeEach" | "afterEach") {
                args.first().copied()
            } else {
                args.get(1).copied()
            };
            if let Some(cb) = cb_opt
                && try_wrap_done_callback(cb, ctx)
            {
                return (false, true);
            }
        }
    }

    // B. Property-access callees (`jasmine.*`, `<spy>.and.*`, `<spy>.calls.*`, `expect(...).toBeTrue()`, `jasmine.clock().*`)
    if is_property_access_expression(callee) {
        let prop = callee.as_property_access_expression();
        let method = prop.name.text();
        let receiver = prop.expression;

        // B1. `jasmine.*` direct helpers
        if is_identifier(receiver) && receiver.text() == "jasmine" {
            if method == "createSpy"
                && let Some((s, e)) = ctx.span(node)
            {
                ctx.used_vi = true;
                ctx.edits.push((s, e, "vi.fn()".to_owned()));
                return (true, false);
            }
            if method == "createSpyObj"
                && let Some(rep) = build_create_spy_obj_replacement(node, ctx)
                && let Some((s, e)) = ctx.span(node)
            {
                ctx.used_vi = true;
                ctx.edits.push((s, e, rep));
                return (true, false);
            }
            if let Some((cs, ce)) = ctx.span(callee) {
                let mapped = match method {
                    "any" => Some("expect.any"),
                    "anything" => Some("expect.anything"),
                    "objectContaining" => Some("expect.objectContaining"),
                    "arrayContaining" | "arrayWithExactContents" => Some("expect.arrayContaining"),
                    "stringMatching" => Some("expect.stringMatching"),
                    _ => None,
                };
                if let Some(rep) = mapped {
                    ctx.edits.push((cs, ce, rep.to_owned()));
                }
            }
        }

        // B2. `jasmine.clock().install()` / `uninstall()` / `tick(ms)` / `mockDate(d)`
        if is_call_expression(receiver) {
            let recv_call = receiver.as_call_expression();
            if is_property_access_expression(recv_call.expression) {
                let recv_prop = recv_call.expression.as_property_access_expression();
                if is_identifier(recv_prop.expression)
                    && recv_prop.expression.text() == "jasmine"
                    && recv_prop.name.text() == "clock"
                {
                    match method {
                        "install" if args.is_empty() => {
                            if let Some((s, e)) = ctx.span(node) {
                                ctx.used_vi = true;
                                ctx.edits.push((s, e, "vi.useFakeTimers()".to_owned()));
                                return (true, false);
                            }
                        }
                        "uninstall" if args.is_empty() => {
                            if let Some((s, e)) = ctx.span(node) {
                                ctx.used_vi = true;
                                ctx.edits.push((s, e, "vi.useRealTimers()".to_owned()));
                                return (true, false);
                            }
                        }
                        "tick" => {
                            if let Some((cs, ce)) = ctx.span(callee) {
                                ctx.used_vi = true;
                                ctx.edits.push((cs, ce, "vi.advanceTimersByTime".to_owned()));
                                for &a in args {
                                    visit_spec_node(a, ctx, inside_done_cb);
                                }
                                return (true, false);
                            }
                        }
                        "mockDate" => {
                            if let Some((cs, ce)) = ctx.span(callee) {
                                ctx.used_vi = true;
                                ctx.edits.push((cs, ce, "vi.setSystemTime".to_owned()));
                                for &a in args {
                                    visit_spec_node(a, ctx, inside_done_cb);
                                }
                                return (true, false);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        // B3. `<spy>.and.<strategy>(...)`
        if is_property_access_expression(receiver) {
            let mid = receiver.as_property_access_expression();
            if mid.name.text() == "and"
                && let (Some((_, base_end)), Some((_, callee_end)), Some((_, full_end))) =
                    (ctx.span(mid.expression), ctx.span(callee), ctx.span(node))
            {
                match method {
                    "returnValue" => {
                        ctx.edits
                            .push((base_end, callee_end, ".mockReturnValue".to_owned()));
                    }
                    "callFake" => {
                        ctx.edits
                            .push((base_end, callee_end, ".mockImplementation".to_owned()));
                    }
                    "resolveTo" => {
                        ctx.edits
                            .push((base_end, callee_end, ".mockResolvedValue".to_owned()));
                    }
                    "rejectWith" => {
                        ctx.edits
                            .push((base_end, callee_end, ".mockRejectedValue".to_owned()));
                    }
                    "callThrough" if args.is_empty() => {
                        ctx.edits.push((base_end, full_end, String::new()));
                        visit_spec_node(mid.expression, ctx, inside_done_cb);
                        return (true, false);
                    }
                    "stub" if args.is_empty() => {
                        ctx.edits.push((
                            base_end,
                            full_end,
                            ".mockImplementation(() => {})".to_owned(),
                        ));
                        visit_spec_node(mid.expression, ctx, inside_done_cb);
                        return (true, false);
                    }
                    "returnValues" if !args.is_empty() => {
                        let mut chain = String::new();
                        for &arg in args {
                            if let Some(arg_txt) = ctx.slice(arg) {
                                chain.push_str(".mockReturnValueOnce(");
                                chain.push_str(arg_txt.trim());
                                chain.push(')');
                            }
                        }
                        if !chain.is_empty() {
                            ctx.edits.push((base_end, full_end, chain));
                            visit_spec_node(mid.expression, ctx, inside_done_cb);
                            return (true, false);
                        }
                    }
                    "throwError" => {
                        let thrown_expr = if let Some(&first_arg) = args.first() {
                            let raw_arg = ctx.slice(first_arg).unwrap_or("").trim();
                            if first_arg.kind() == Kind::StringLiteral
                                || first_arg.kind() == Kind::NoSubstitutionTemplateLiteral
                            {
                                format!("new Error({raw_arg})")
                            } else {
                                raw_arg.to_owned()
                            }
                        } else {
                            "new Error()".to_owned()
                        };
                        ctx.edits.push((
                            base_end,
                            full_end,
                            format!(".mockImplementation(() => {{ throw {thrown_expr}; }})"),
                        ));
                        visit_spec_node(mid.expression, ctx, inside_done_cb);
                        return (true, false);
                    }
                    _ => {}
                }
            }

            // B4. `<spy>.calls.<inspector>(...)`
            if mid.name.text() == "calls"
                && let (Some((base_start, base_end)), Some((_, full_end))) =
                    (ctx.span(mid.expression), ctx.span(node))
            {
                let base_txt = ctx.src.get(base_start..base_end).unwrap_or("");
                match method {
                    "reset" if args.is_empty() => {
                        ctx.edits.push((base_end, full_end, ".mockClear()".to_owned()));
                        visit_spec_node(mid.expression, ctx, inside_done_cb);
                        return (true, false);
                    }
                    "count" if args.is_empty() => {
                        ctx.edits
                            .push((base_end, full_end, ".mock.calls.length".to_owned()));
                        visit_spec_node(mid.expression, ctx, inside_done_cb);
                        return (true, false);
                    }
                    "any" if args.is_empty() => {
                        ctx.edits.push((
                            base_start,
                            full_end,
                            format!("({base_txt}.mock.calls.length > 0)"),
                        ));
                        return (true, false);
                    }
                    "allArgs" if args.is_empty() => {
                        ctx.edits.push((base_end, full_end, ".mock.calls".to_owned()));
                        visit_spec_node(mid.expression, ctx, inside_done_cb);
                        return (true, false);
                    }
                    "argsFor" if args.len() == 1 => {
                        if let Some(idx_txt) = ctx.slice(args[0]) {
                            ctx.edits.push((
                                base_end,
                                full_end,
                                format!(".mock.calls[{}]", idx_txt.trim()),
                            ));
                            visit_spec_node(mid.expression, ctx, inside_done_cb);
                            return (true, false);
                        }
                    }
                    _ => {}
                }
            }
        }

        // B5. Jasmine-only `expect(...)` matchers: `.toBeTrue()`, `.toBeFalse()`, `.toHaveSize(n)`
        if let (Some((_, recv_end)), Some((_, callee_end)), Some((_, full_end))) =
            (ctx.span(receiver), ctx.span(callee), ctx.span(node))
        {
            match method {
                "toBeTrue" if args.is_empty() => {
                    ctx.edits.push((recv_end, full_end, ".toBe(true)".to_owned()));
                }
                "toBeFalse" if args.is_empty() => {
                    ctx.edits
                        .push((recv_end, full_end, ".toBe(false)".to_owned()));
                }
                "toHaveSize" if args.len() == 1 => {
                    ctx.edits
                        .push((recv_end, callee_end, ".toHaveLength".to_owned()));
                }
                _ => {}
            }
        }
    }

    (false, false)
}

fn try_wrap_done_callback(cb: P<TsNode>, ctx: &mut SpecMigrationCtx<'_>) -> bool {
    let is_arrow = is_arrow_function(cb);
    let is_fn = is_function_expression(cb);
    if !is_arrow && !is_fn {
        return false;
    }
    if has_syntactic_modifier(cb, ModifierFlags::Async) {
        return false;
    }

    let (params, body) = if is_arrow {
        let af = cb.as_arrow_function();
        let Some(b) = af.body() else {
            return false;
        };
        (af.parameters().map_or(&[][..], |p| p.nodes()), b)
    } else {
        let fe = cb.as_function_expression();
        let Some(b) = fe.body() else {
            return false;
        };
        (fe.parameters().map_or(&[][..], |p| p.nodes()), b)
    };

    if params.len() != 1 {
        return false;
    }
    let param_name_node = params[0].as_parameter_declaration().name();
    if !is_identifier(param_name_node) {
        return false;
    }
    let param_ident = param_name_node.text();
    if param_ident.is_empty() {
        return false;
    }

    let (Some((cb_start, cb_end)), Some((body_start, _))) = (ctx.span(cb), ctx.span(body)) else {
        return false;
    };

    let reject_param = if param_ident == "done" {
        ", __ngrsReject"
    } else {
        ""
    };
    ctx.edits.push((
        cb_start,
        body_start,
        format!("() => new Promise<void>(({param_ident}{reject_param}) => "),
    ));
    ctx.edits.push((cb_end, cb_end, ")".to_owned()));
    true
}

fn build_create_spy_obj_replacement(
    call_node: P<TsNode>,
    ctx: &SpecMigrationCtx<'_>,
) -> Option<String> {
    let call = call_node.as_call_expression();
    let args = call.arguments.nodes();
    if args.is_empty() {
        return None;
    }

    // Optional `<ServiceType>` generic parameter on `jasmine.createSpyObj<ServiceType>(...)`
    let type_arg_text: Option<String> = call
        .type_arguments()
        .and_then(|ta| ta.nodes().first().copied())
        .and_then(|t_node| ctx.slice(t_node))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    // `jasmine.createSpyObj('BaseName', methodsOrMap, props?)` OR `jasmine.createSpyObj(methodsOrMap, props?)`
    let (methods_arg, props_arg) = if args.len() >= 2
        && (args[0].kind() == Kind::StringLiteral
            || args[0].kind() == Kind::NoSubstitutionTemplateLiteral)
    {
        (args[1], args.get(2).copied())
    } else {
        (args[0], args.get(1).copied())
    };

    let mut entries: Vec<String> = Vec::new();

    if is_array_literal_expression(methods_arg) {
        for &el in methods_arg.as_array_literal_expression().elements.nodes() {
            if el.kind() == Kind::StringLiteral
                || el.kind() == Kind::NoSubstitutionTemplateLiteral
            {
                let m_name = el.text();
                if is_valid_js_ident(m_name) {
                    entries.push(format!("{m_name}: vi.fn()"));
                } else {
                    entries.push(format!("'{m_name}': vi.fn()"));
                }
            } else {
                // Dynamic array element — cannot statically expand
                return None;
            }
        }
    } else if is_object_literal_expression(methods_arg) {
        for &prop in methods_arg.as_object_literal_expression().properties.nodes() {
            if is_property_assignment(prop) {
                let pa = prop.as_property_assignment();
                let key_txt = ctx.slice(pa.name())?.trim();
                let val_txt = ctx.slice(pa.initializer.get())?.trim();
                entries.push(format!("{key_txt}: vi.fn().mockReturnValue({val_txt})"));
            } else {
                return None;
            }
        }
    } else {
        return None;
    }

    if let Some(p_arg) = props_arg {
        if is_object_literal_expression(p_arg) {
            for &prop in p_arg.as_object_literal_expression().properties.nodes() {
                let prop_txt = ctx.slice(prop)?.trim();
                entries.push(prop_txt.to_owned());
            }
        } else if is_array_literal_expression(p_arg) {
            for &el in p_arg.as_array_literal_expression().elements.nodes() {
                if el.kind() == Kind::StringLiteral {
                    let p_name = el.text();
                    entries.push(format!("{p_name}: undefined"));
                }
            }
        }
    }

    let obj_literal = if entries.is_empty() {
        "{}".to_owned()
    } else {
        format!("{{ {} }}", entries.join(", "))
    };

    let cast_expr = if let Some(t_name) = type_arg_text {
        format!("({obj_literal} as unknown as ({t_name} & Record<string, any>))")
    } else {
        format!("({obj_literal} as any)")
    };

    Some(cast_expr)
}

fn is_valid_js_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '$') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}
