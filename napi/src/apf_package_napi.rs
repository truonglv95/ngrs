//! AST-Exact Rust APF `.d.ts` Rollup, Secondary `ng-package.json` Scanner & Entry-Point DAG Engine.

use super::*;
use tsrs_ast::{
    Kind, Node, NodeFlags, SourceFile, is_call_expression, is_identifier, is_string_literal_like,
};
use tsrs_core::ScriptKind;
use tsrs_parser::parse_source_file;

const IGNORE_SCAN_DIRS: [&str; 7] = [
    "node_modules",
    "dist",
    ".git",
    ".angular",
    ".nx",
    "coverage",
    "out-tsc",
];

fn is_ignored_dir_name(name: &str) -> bool {
    name.starts_with('.') || IGNORE_SCAN_DIRS.contains(&name)
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiSecondaryNgPackage {
    pub sub_path: String,
    pub dir: String,
    pub ng_pkg_path: String,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiApfEntryPointDep {
    pub module_name: String,
    pub deps: Vec<String>,
}

fn walk_secondary_ng_packages(root_dir: &Path, cur_dir: &Path, out: &mut Vec<NapiSecondaryNgPackage>) {
    let Ok(entries) = std::fs::read_dir(cur_dir) else {
        return;
    };
    for ent in entries.flatten() {
        if !ent.file_type().is_ok_and(|ft| ft.is_dir()) {
            continue;
        }
        let Ok(name) = ent.file_name().into_string() else {
            continue;
        };
        if is_ignored_dir_name(&name) {
            continue;
        }
        let sub_abs = ent.path();
        let cand_pkg = sub_abs.join("ng-package.json");
        if cand_pkg.is_file()
            && let Ok(rel) = sub_abs.strip_prefix(root_dir)
        {
            let sub_path = rel.to_string_lossy().replace('\\', "/");
            out.push(NapiSecondaryNgPackage {
                sub_path,
                dir: sub_abs.to_string_lossy().into_owned(),
                ng_pkg_path: cand_pkg.to_string_lossy().into_owned(),
            });
        }
        walk_secondary_ng_packages(root_dir, &sub_abs, out);
    }
}

/// Recursively discovers nested secondary `ng-package.json` entry points under `root_dir`.
#[napi(js_name = "discoverSecondaryNgPackages")]
#[allow(clippy::needless_pass_by_value)]
pub fn discover_secondary_ng_packages(root_dir: String) -> Vec<NapiSecondaryNgPackage> {
    let root = PathBuf::from(&root_dir);
    let mut found = Vec::new();
    walk_secondary_ng_packages(&root, &root, &mut found);
    found.sort_by(|a, b| a.sub_path.cmp(&b.sub_path));
    found
}

fn parse_ts_ast(file_name: &str, text: &str) -> P<SourceFile> {
    let posix = file_name.replace('\\', "/");
    let norm = tspath::normalize_path(&posix);
    let abs_name = if norm.starts_with('/') || (norm.len() >= 2 && norm.as_bytes()[1] == b':') {
        norm
    } else {
        format!("/{norm}")
    };
    let path = tspath::Path::new(abs_name.clone());
    parse_source_file(
        SourceFileParseOptions {
            file_name: abs_name,
            path,
            ..SourceFileParseOptions::default()
        },
        text,
        ScriptKind::TS,
    )
}

fn collect_module_specifiers_from_ast(sf: P<SourceFile>, out: &mut IndexSet<String>) {
    fn visit(node: P<Node>, out: &mut IndexSet<String>) {
        match node.kind() {
            Kind::ImportDeclaration | Kind::ExportDeclaration => {
                if let Some(ms) = node.module_specifier()
                    && is_string_literal_like(ms)
                {
                    out.insert(ms.text().to_owned());
                }
            }
            _ if is_call_expression(node) => {
                let call = node.as_call_expression();
                if call.expression().kind() == Kind::ImportKeyword
                    && let Some(&first_arg) = call.arguments().nodes().first()
                    && is_string_literal_like(first_arg)
                {
                    out.insert(first_arg.text().to_owned());
                }
                node.for_each_child(&mut |child| {
                    visit(child, out);
                    false
                });
            }
            _ => {
                node.for_each_child(&mut |child| {
                    visit(child, out);
                    false
                });
            }
        }
    }

    for &stmt in sf.statements().nodes() {
        visit(stmt, out);
    }
}

fn collect_non_spec_ts_files(
    cur_dir: &Path,
    exclude_set: &FxHashSet<PathBuf>,
    files_out: &mut Vec<PathBuf>,
) {
    let Ok(entries) = std::fs::read_dir(cur_dir) else {
        return;
    };
    for ent in entries.flatten() {
        let full = ent.path();
        let Ok(ft) = ent.file_type() else {
            continue;
        };
        if ft.is_dir() {
            let Ok(name) = ent.file_name().into_string() else {
                continue;
            };
            let canon = std::fs::canonicalize(&full).unwrap_or_else(|_| full.clone());
            if is_ignored_dir_name(&name)
                || exclude_set.contains(&full)
                || exclude_set.contains(&canon)
            {
                continue;
            }
            collect_non_spec_ts_files(&full, exclude_set, files_out);
        } else if ft.is_file()
            && let Some(fname) = full.file_name().and_then(|s| s.to_str())
            && Path::new(fname)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ts"))
            && !fname.ends_with(".spec.ts")
            && !fname.ends_with(".test.ts")
        {
            files_out.push(full);
        }
    }
}

/// Scans all non-spec `.ts` files under `dir` (excluding `exclude_subdirs`) in parallel via Rayon
/// and extracts real AST module specifiers using `tsrs_parser`.
#[napi(js_name = "collectTsImportsInDir")]
#[allow(clippy::needless_pass_by_value)]
pub fn collect_ts_imports_in_dir(dir: String, exclude_subdirs: Vec<String>) -> Vec<String> {
    use rayon::prelude::*;

    let mut exclude_set = FxHashSet::default();
    for raw in exclude_subdirs {
        let p = PathBuf::from(&raw);
        if let Ok(c) = std::fs::canonicalize(&p) {
            exclude_set.insert(c);
        }
        exclude_set.insert(p);
    }

    let mut ts_files = Vec::new();
    collect_non_spec_ts_files(Path::new(&dir), &exclude_set, &mut ts_files);
    if ts_files.is_empty() {
        return Vec::new();
    }

    let per_file: Vec<IndexSet<String>> = ts_files
        .par_iter()
        .map(|file_path| {
            let mut set = IndexSet::new();
            if let Ok(text) = std::fs::read_to_string(file_path) {
                tsrs_ast::use_id_blocks();
                let fname = file_path.to_string_lossy();
                let sf = parse_ts_ast(&fname, &text);
                collect_module_specifiers_from_ast(sf, &mut set);
                tsrs_core::ptr::release_own_arena();
            }
            set
        })
        .collect();

    let mut merged = IndexSet::new();
    for s in per_file {
        merged.extend(s);
    }
    merged.into_iter().collect()
}

/// Topologically sorts APF entry points, detects circular dependencies, and groups independent
/// entry points into parallel DAG execution waves (`Vec<Vec<moduleName>>`).
#[napi(js_name = "groupApfEntryPointsByTopoWave")]
#[allow(clippy::needless_pass_by_value)]
pub fn group_apf_entry_points_by_topo_wave(
    entries: Vec<NapiApfEntryPointDep>,
) -> napi::Result<Vec<Vec<String>>> {
    let by_name: IndexMap<String, &NapiApfEntryPointDep> = entries
        .iter()
        .map(|e| (e.module_name.clone(), e))
        .collect();
    let mut visited = FxHashSet::default();
    let mut visiting = FxHashSet::default();
    let mut sorted: Vec<&NapiApfEntryPointDep> = Vec::with_capacity(entries.len());

    fn visit<'a>(
        entry: &'a NapiApfEntryPointDep,
        by_name: &IndexMap<String, &'a NapiApfEntryPointDep>,
        visited: &mut FxHashSet<String>,
        visiting: &mut FxHashSet<String>,
        sorted: &mut Vec<&'a NapiApfEntryPointDep>,
    ) -> Result<(), String> {
        if visited.contains(&entry.module_name) {
            return Ok(());
        }
        if !visiting.insert(entry.module_name.clone()) {
            return Err(format!(
                "Circular dependency detected between library entry points involving \"{}\".",
                entry.module_name
            ));
        }
        for dep in &entry.deps {
            if let Some(&dep_entry) = by_name.get(dep) {
                visit(dep_entry, by_name, visited, visiting, sorted)?;
            }
        }
        visiting.remove(&entry.module_name);
        visited.insert(entry.module_name.clone());
        sorted.push(entry);
        Ok(())
    }

    for e in &entries {
        visit(e, &by_name, &mut visited, &mut visiting, &mut sorted)
            .map_err(napi::Error::from_reason)?;
    }

    let mut wave_of: FxHashMap<String, usize> = FxHashMap::default();
    let mut waves: Vec<Vec<String>> = Vec::new();
    for ep in sorted {
        let mut level = 0usize;
        for dep in &ep.deps {
            if by_name.contains_key(dep) {
                level = level.max(wave_of.get(dep).copied().unwrap_or(0) + 1);
            }
        }
        wave_of.insert(ep.module_name.clone(), level);
        while waves.len() <= level {
            waves.push(Vec::new());
        }
        waves[level].push(ep.module_name.clone());
    }

    Ok(waves)
}

fn normalize_posix_rel(path_str: &str) -> String {
    let normalized_in = path_str.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in normalized_in.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|&last| last != "..") {
                    parts.pop();
                } else {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn resolve_local_dts_rel(
    from_rel: &str,
    spec: &str,
    dts_map: &IndexMap<String, String>,
) -> Option<String> {
    if !spec.starts_with('.') {
        return None;
    }
    let from_dir = match from_rel.rfind('/') {
        Some(idx) => &from_rel[..idx],
        None => "",
    };
    let clean_spec = spec
        .strip_suffix(".d.ts")
        .or_else(|| spec.strip_suffix(".d.mts"))
        .or_else(|| spec.strip_suffix(".d.cts"))
        .or_else(|| spec.strip_suffix(".mjs"))
        .or_else(|| spec.strip_suffix(".cjs"))
        .or_else(|| spec.strip_suffix(".mts"))
        .or_else(|| spec.strip_suffix(".cts"))
        .or_else(|| spec.strip_suffix(".js"))
        .or_else(|| spec.strip_suffix(".ts"))
        .unwrap_or(spec);

    let joined_base = if from_dir.is_empty() {
        normalize_posix_rel(clean_spec)
    } else {
        normalize_posix_rel(&format!("{from_dir}/{clean_spec}"))
    };
    let joined_raw = if from_dir.is_empty() {
        normalize_posix_rel(spec)
    } else {
        normalize_posix_rel(&format!("{from_dir}/{spec}"))
    };

    [
        format!("{joined_base}.d.ts"),
        format!("{joined_base}/index.d.ts"),
        joined_raw,
    ]
    .into_iter()
    .find(|cand| dts_map.contains_key(cand))
}

fn node_full_trimmed_slice(sf: P<SourceFile>, node: P<Node>, raw: &str) -> &str {
    let pos = (node.pos().source_offset().unwrap_or(0) as usize).min(raw.len());
    let end = (node.end().source_offset().unwrap_or(0) as usize).min(raw.len());
    let _ = sf;
    let slice = &raw[pos..end];
    // Strip leading `//# sourceMappingURL=...` or blank lines while preserving JSDoc comments!
    let mut lines: Vec<&str> = Vec::new();
    let mut started = false;
    for line in slice.lines() {
        let t = line.trim();
        if !started && t.is_empty() {
            continue;
        }
        if t.starts_with("//# sourceMappingURL=") {
            continue;
        }
        started = true;
        lines.push(line);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        ""
    } else {
        let first_ptr = lines.first().unwrap().as_ptr() as usize - raw.as_ptr() as usize;
        let last_line = lines.last().unwrap();
        let last_end = (last_line.as_ptr() as usize - raw.as_ptr() as usize) + last_line.len();
        &raw[first_ptr..last_end]
    }
}

fn extract_top_level_decl_names(stmt: P<Node>) -> Vec<String> {
    match stmt.kind() {
        Kind::ClassDeclaration
        | Kind::InterfaceDeclaration
        | Kind::TypeAliasDeclaration
        | Kind::FunctionDeclaration
        | Kind::EnumDeclaration
        | Kind::ModuleDeclaration => stmt
            .name()
            .filter(|n| is_identifier(*n))
            .map(|n| vec![n.text().to_owned()])
            .unwrap_or_default(),
        Kind::VariableStatement => {
            let mut names = Vec::new();
            let decls = stmt
                .as_variable_statement()
                .declaration_list()
                .as_variable_declaration_list()
                .declarations()
                .nodes();
            for &vd in decls {
                if let Some(n) = vd.name()
                    && is_identifier(n)
                {
                    names.push(n.text().to_owned());
                }
            }
            names
        }
        _ => Vec::new(),
    }
}

fn strip_leading_export_modifier_on_decl(stmt_text: &str) -> String {
    let mut out_lines = Vec::new();
    let mut stripped = false;
    for line in stmt_text.lines() {
        let trimmed = line.trim_start();
        if !stripped
            && !trimmed.is_empty()
            && !trimmed.starts_with("//")
            && !trimmed.starts_with("/*")
            && !trimmed.starts_with('*')
        {
            if let Some(after_exp) = trimmed.strip_prefix("export ") {
                let indent_len = line.len() - trimmed.len();
                let indent = &line[..indent_len];
                let rest = after_exp.trim_start();
                let needs_declare = [
                    "class ",
                    "const ",
                    "let ",
                    "var ",
                    "function ",
                    "enum ",
                    "abstract class ",
                ]
                .iter()
                .any(|kw| rest.starts_with(kw));
                if needs_declare {
                    out_lines.push(format!("{indent}declare {rest}"));
                } else {
                    out_lines.push(format!("{indent}{rest}"));
                }
                stripped = true;
                continue;
            }
            stripped = true;
        }
        out_lines.push(line.to_owned());
    }
    out_lines.join("\n")
}

fn remap_namespace_identifiers(chunk: &str, remap: &FxHashMap<String, String>) -> String {
    if remap.is_empty() {
        return chunk.to_owned();
    }
    let bytes = chunk.as_bytes();
    let mut out = String::with_capacity(chunk.len());
    let mut i = 0usize;
    let mut cursor = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        // Skip string literals & comments so we never rewrite namespace aliases inside strings/comments!
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if b == b'\'' || b == b'"' || b == b'`' {
            let q = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            let prev_is_dot = i > 0 && bytes[i - 1] == b'.';
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$')
            {
                i += 1;
            }
            if !prev_is_dot {
                let ident = &chunk[start..i];
                if let Some(canon) = remap.get(ident) {
                    out.push_str(&chunk[cursor..start]);
                    out.push_str(canon);
                    cursor = i;
                }
            }
            continue;
        }
        i += 1;
    }

    if cursor == 0 {
        chunk.to_owned()
    } else {
        out.push_str(&chunk[cursor..]);
        out
    }
}

fn rollup_apf_dts_inner(
    entry_dts_rel: &str,
    dts_map: &IndexMap<String, String>,
) -> Option<String> {
    if !dts_map.contains_key(entry_dts_rel) {
        return None;
    }

    let mut parsed_files: FxHashMap<String, P<SourceFile>> = FxHashMap::default();
    let get_parsed = |rel: &str,
                      cache: &mut FxHashMap<String, P<SourceFile>>|
     -> Option<P<SourceFile>> {
        if let Some(&sf) = cache.get(rel) {
            return Some(sf);
        }
        let raw = dts_map.get(rel)?;
        let sf = parse_ts_ast(rel, raw);
        sf.is_declaration_file.set(true);
        cache.insert(rel.to_owned(), sf);
        Some(sf)
    };

    // 1. Discover transitive `export * from './...'` star-exported files
    let mut star_exported = FxHashSet::default();
    star_exported.insert(entry_dts_rel.to_owned());
    let mut star_queue = vec![entry_dts_rel.to_owned()];
    while let Some(cur) = star_queue.pop() {
        let sf = get_parsed(&cur, &mut parsed_files)?;
        for &stmt in sf.statements().nodes() {
            if stmt.kind() == Kind::ExportDeclaration {
                let exp = stmt.as_export_declaration();
                if exp.export_clause().is_none()
                    && let Some(ms) = exp.module_specifier()
                    && is_string_literal_like(ms)
                    && let Some(target) = resolve_local_dts_rel(&cur, ms.text(), dts_map)
                    && star_exported.insert(target.clone())
                {
                    star_queue.push(target);
                }
            }
        }
    }

    // 2. Topological post-order walk of all reachable local `.d.ts` files
    let mut ordered_files = Vec::new();
    let mut visited = FxHashSet::default();

    fn visit_file(
        rel: &str,
        dts_map: &IndexMap<String, String>,
        parsed_files: &mut FxHashMap<String, P<SourceFile>>,
        visited: &mut FxHashSet<String>,
        ordered_files: &mut Vec<String>,
    ) {
        if !visited.insert(rel.to_owned()) {
            return;
        }
        let Some(raw) = dts_map.get(rel) else {
            return;
        };
        let sf = *parsed_files.entry(rel.to_owned()).or_insert_with(|| {
            let s = parse_ts_ast(rel, raw);
            s.is_declaration_file.set(true);
            s
        });
        for &stmt in sf.statements().nodes() {
            if matches!(stmt.kind(), Kind::ImportDeclaration | Kind::ExportDeclaration)
                && let Some(ms) = stmt.module_specifier()
                && is_string_literal_like(ms)
                && ms.text().starts_with('.')
                && let Some(target) = resolve_local_dts_rel(rel, ms.text(), dts_map)
            {
                visit_file(&target, dts_map, parsed_files, visited, ordered_files);
            }
        }
        ordered_files.push(rel.to_owned());
    }

    visit_file(
        entry_dts_rel,
        dts_map,
        &mut parsed_files,
        &mut visited,
        &mut ordered_files,
    );

    let mut canonical_ns_by_pkg: IndexMap<String, String> = IndexMap::new();
    let mut next_ns_idx = 0usize;
    let mut external_named_by_pkg: IndexMap<String, IndexSet<String>> = IndexMap::new();
    let mut seen_local_import_owner: FxHashMap<String, String> = FxHashMap::default();
    let mut external_default_by_pkg: IndexMap<String, String> = IndexMap::new();
    let mut side_effect_imports: IndexSet<String> = IndexSet::new();
    let mut deferred_exports: IndexSet<String> = IndexSet::new();
    let mut declared_top_level_idents: FxHashSet<String> = FxHashSet::default();
    let mut body_chunks: Vec<String> = Vec::new();

    for rel in &ordered_files {
        let raw = dts_map.get(rel)?;
        let sf = parsed_files.get(rel).copied()?;
        let is_star_exported = star_exported.contains(rel);
        let mut local_ns_remap: FxHashMap<String, String> = FxHashMap::default();
        let mut kept_stmts: Vec<String> = Vec::new();

        for &stmt in sf.statements().nodes() {
            match stmt.kind() {
                Kind::ImportDeclaration => {
                    let imp = stmt.as_import_declaration();
                    let ms = imp.module_specifier();
                    if !is_string_literal_like(ms) {
                        continue;
                    }
                    let mod_spec = ms.text();
                    let Some(clause_node) = imp.import_clause() else {
                        if !mod_spec.starts_with('.') {
                            side_effect_imports.insert(mod_spec.to_owned());
                        }
                        continue;
                    };
                    let clause = clause_node.as_import_clause();
                    let clause_is_type = clause.phase_modifier() == Kind::TypeKeyword;
                    let target_local = resolve_local_dts_rel(rel, mod_spec, dts_map);

                    if let Some(def_name) = clause.name().filter(|n| is_identifier(*n)) {
                        if mod_spec.starts_with('.') || target_local.is_some() {
                            return None;
                        }
                        let ident = def_name.text().to_owned();
                        if let Some(prev) = external_default_by_pkg.get(mod_spec)
                            && prev != &ident
                        {
                            return None;
                        }
                        if let Some(prev_owner) = seen_local_import_owner.get(&ident)
                            && prev_owner != mod_spec
                        {
                            return None;
                        }
                        seen_local_import_owner.insert(ident.clone(), mod_spec.to_owned());
                        external_default_by_pkg.insert(mod_spec.to_owned(), ident);
                    }

                    if let Some(bindings) = clause.named_bindings() {
                        match bindings.kind() {
                            Kind::NamespaceImport => {
                                if mod_spec.starts_with('.') || target_local.is_some() {
                                    return None;
                                }
                                let alias = bindings.as_namespace_import().name().text();
                                let canon = canonical_ns_by_pkg
                                    .entry(mod_spec.to_owned())
                                    .or_insert_with(|| {
                                        let name = format!("i{next_ns_idx}");
                                        next_ns_idx += 1;
                                        name
                                    })
                                    .clone();
                                if alias != canon {
                                    local_ns_remap.insert(alias.to_owned(), canon);
                                }
                            }
                            Kind::NamedImports => {
                                let elements = bindings.as_named_imports().elements().nodes();
                                if target_local.is_some() {
                                    for &el in elements {
                                        if el.as_import_specifier().property_name().is_some() {
                                            return None;
                                        }
                                    }
                                    continue;
                                }
                                let pkg_set = external_named_by_pkg
                                    .entry(mod_spec.to_owned())
                                    .or_default();
                                for &el in elements {
                                    let sp = el.as_import_specifier();
                                    let local_ident = sp.name().text();
                                    if let Some(prev_pkg) = seen_local_import_owner.get(local_ident)
                                        && prev_pkg != mod_spec
                                    {
                                        return None;
                                    }
                                    seen_local_import_owner
                                        .insert(local_ident.to_owned(), mod_spec.to_owned());
                                    let is_type = clause_is_type || sp.is_type_only();
                                    let spec_str = if let Some(prop) = sp.property_name() {
                                        format!("{} as {local_ident}", prop.text())
                                    } else {
                                        local_ident.to_owned()
                                    };
                                    pkg_set.insert(if is_type {
                                        format!("type {spec_str}")
                                    } else {
                                        spec_str
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Kind::ExportDeclaration => {
                    let exp = stmt.as_export_declaration();
                    let type_prefix = if exp.is_type_only() { "type " } else { "" };
                    let mod_spec_opt = exp
                        .module_specifier()
                        .filter(|n| is_string_literal_like(*n))
                        .map(|n| n.text());

                    if let Some(clause) = exp.export_clause() {
                        if clause.kind() == Kind::NamedExports {
                            let elems = clause.as_named_exports().elements().nodes();
                            let formatted_items: Vec<(String, bool)> = elems
                                .iter()
                                .map(|&el| {
                                    let sp = el.as_export_specifier();
                                    let item_type = if sp.is_type_only() && !exp.is_type_only() {
                                        "type "
                                    } else {
                                        ""
                                    };
                                    if let Some(prop) = sp.property_name() {
                                        (
                                            format!(
                                                "{item_type}{} as {}",
                                                prop.text(),
                                                sp.name().text()
                                            ),
                                            true,
                                        )
                                    } else {
                                        (format!("{item_type}{}", sp.name().text()), false)
                                    }
                                })
                                .collect();

                            if let Some(mod_spec) = mod_spec_opt {
                                if let Some(target_local) =
                                    resolve_local_dts_rel(rel, mod_spec, dts_map)
                                {
                                    if is_star_exported {
                                        let target_already_star =
                                            star_exported.contains(&target_local);
                                        let needed: Vec<String> = formatted_items
                                            .into_iter()
                                            .filter(|(_, has_alias)| {
                                                !target_already_star || *has_alias
                                            })
                                            .map(|(s, _)| s)
                                            .collect();
                                        if !needed.is_empty() {
                                            deferred_exports.insert(format!(
                                                "export {type_prefix}{{ {} }};",
                                                needed.join(", ")
                                            ));
                                        }
                                    }
                                } else if is_star_exported && !formatted_items.is_empty() {
                                    let all_items: Vec<String> =
                                        formatted_items.into_iter().map(|(s, _)| s).collect();
                                    deferred_exports.insert(format!(
                                        "export {type_prefix}{{ {} }} from '{mod_spec}';",
                                        all_items.join(", ")
                                    ));
                                }
                            } else if is_star_exported && !formatted_items.is_empty() {
                                let all_items: Vec<String> =
                                    formatted_items.into_iter().map(|(s, _)| s).collect();
                                deferred_exports.insert(format!(
                                    "export {type_prefix}{{ {} }};",
                                    all_items.join(", ")
                                ));
                            }
                        } else if clause.kind() == Kind::NamespaceExport
                            && let Some(mod_spec) = mod_spec_opt
                        {
                            if resolve_local_dts_rel(rel, mod_spec, dts_map).is_some() {
                                return None;
                            }
                            if is_star_exported {
                                let ns_name = clause.as_namespace_export().name().text();
                                deferred_exports.insert(format!(
                                    "export * as {ns_name} from '{mod_spec}';"
                                ));
                            }
                        }
                    } else if let Some(mod_spec) = mod_spec_opt
                        && resolve_local_dts_rel(rel, mod_spec, dts_map).is_none()
                        && is_star_exported
                    {
                        deferred_exports.insert(format!("export * from '{mod_spec}';"));
                    }
                }
                _ => {
                    for ident in extract_top_level_decl_names(stmt) {
                        if !declared_top_level_idents.insert(ident.clone())
                            || seen_local_import_owner.contains_key(&ident)
                        {
                            return None;
                        }
                    }
                    let stmt_text = node_full_trimmed_slice(sf, stmt, raw);
                    if stmt_text.is_empty() {
                        continue;
                    }
                    let has_export_mod = stmt
                        .modifier_flags()
                        .intersects(tsrs_ast::ModifierFlags::Export);
                    let _ = NodeFlags::None;
                    let final_stmt = if !is_star_exported && has_export_mod {
                        strip_leading_export_modifier_on_decl(stmt_text)
                    } else {
                        stmt_text.to_owned()
                    };
                    kept_stmts.push(final_stmt);
                }
            }
        }

        if !kept_stmts.is_empty() {
            let joined = kept_stmts.join("\n");
            body_chunks.push(remap_namespace_identifiers(&joined, &local_ns_remap));
        }
    }

    let mut header_lines = Vec::new();
    for (pkg, canon) in &canonical_ns_by_pkg {
        header_lines.push(format!("import * as {canon} from '{pkg}';"));
    }
    for (pkg, ident) in &external_default_by_pkg {
        header_lines.push(format!("import {ident} from '{pkg}';"));
    }
    for (pkg, spec_set) in &external_named_by_pkg {
        if !spec_set.is_empty() {
            let list: Vec<&str> = spec_set.iter().map(String::as_str).collect();
            header_lines.push(format!("import {{ {} }} from '{pkg}';", list.join(", ")));
        }
    }
    for pkg in &side_effect_imports {
        header_lines.push(format!("import '{pkg}';"));
    }

    let mut sections = Vec::new();
    if !header_lines.is_empty() {
        sections.push(header_lines.join("\n"));
    }
    if !body_chunks.is_empty() {
        sections.push(body_chunks.join("\n\n"));
    }
    if !deferred_exports.is_empty() {
        let def_list: Vec<&str> = deferred_exports.iter().map(String::as_str).collect();
        sections.push(def_list.join("\n"));
    }

    Some(format!("{}\n", sections.join("\n\n")))
}

/// AST-exact `.d.ts` declaration bundler powered by `tsrs_parser` for Angular Package Format
/// (`types/<flatName>.d.ts`), deduplicating Ivy `import * as i0` namespace aliases and keeping
/// internal non-re-exported symbols private.
#[napi(js_name = "rollupApfEntryPointDts")]
#[allow(clippy::needless_pass_by_value)]
pub fn rollup_apf_entry_point_dts(
    entry_dts_rel: String,
    emitted_dts: Vec<EmittedDtsFile>,
) -> Option<String> {
    let mut dts_map = IndexMap::with_capacity(emitted_dts.len());
    for item in emitted_dts {
        dts_map.insert(item.path.replace('\\', "/"), item.dts);
    }
    tsrs_ast::use_id_blocks();
    let result = rollup_apf_dts_inner(&entry_dts_rel.replace('\\', "/"), &dts_map);
    tsrs_core::ptr::release_own_arena();
    result
}
