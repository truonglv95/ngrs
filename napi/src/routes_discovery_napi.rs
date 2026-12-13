//! Native Rust `tsrs_parser` AST Route & `RenderMode` / `redirectTo` Discovery for SSG Prerendering.

use super::*;
use tsrs_ast::{
    Kind, Node, SourceFile, is_array_literal_expression, is_call_expression, is_identifier,
    is_object_literal_expression, is_property_access_expression, is_property_assignment,
    is_string_literal_like,
};
use tsrs_core::ScriptKind;
use tsrs_parser::parse_source_file;

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiStaticRedirect {
    pub from: String,
    pub to: String,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiRouteHeaderEntry {
    pub route: String,
    pub headers: HashMap<String, String>,
}

#[napi(object)]
#[derive(Debug, Clone)]
pub struct NapiDiscoveredRoutes {
    pub discovered: Vec<String>,
    pub excluded_non_prerender: Vec<String>,
    pub static_redirects: Vec<NapiStaticRedirect>,
    pub route_headers: Vec<NapiRouteHeaderEntry>,
}

fn join_route_paths(prefix: &str, segment: &str) -> String {
    let p = prefix.trim_matches('/');
    let s = segment.trim().trim_matches('/');
    match (p.is_empty(), s.is_empty()) {
        (true, true) => "/".to_owned(),
        (true, false) => format!("/{s}"),
        (false, true) => format!("/{p}"),
        (false, false) => format!("/{p}/{s}"),
    }
}

fn resolve_route_ts_file(from_file: &Path, import_spec: &str) -> Option<PathBuf> {
    if !import_spec.starts_with('.') {
        return None;
    }
    let parent = from_file.parent()?;
    let base = parent.join(import_spec);
    let stripped_js = import_spec
        .strip_suffix(".mjs")
        .or_else(|| import_spec.strip_suffix(".cjs"))
        .or_else(|| import_spec.strip_suffix(".js"))
        .map(|s| parent.join(format!("{s}.ts")));

    let mut cands = vec![
        base.clone(),
        PathBuf::from(format!("{}.ts", base.display())),
        PathBuf::from(format!("{}.mts", base.display())),
    ];
    if let Some(sj) = stripped_js {
        cands.push(sj);
    }
    cands.push(base.join("index.ts"));

    for cand in cands {
        if cand.is_file() {
            return Some(std::fs::canonicalize(&cand).unwrap_or(cand));
        }
    }
    None
}

fn walk_route_files_on_disk(
    dir: &Path,
    client_files: &mut Vec<PathBuf>,
    server_files: &mut Vec<PathBuf>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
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
            if matches!(name.as_str(), "node_modules" | "dist" | ".git" | ".angular") {
                continue;
            }
            walk_route_files_on_disk(&full, client_files, server_files);
        } else if ft.is_file()
            && let Some(fname) = full.file_name().and_then(|s| s.to_str())
        {
            if fname.ends_with(".routes.server.ts") {
                server_files.push(std::fs::canonicalize(&full).unwrap_or(full));
            } else if fname.ends_with(".routes.ts") {
                client_files.push(std::fs::canonicalize(&full).unwrap_or(full));
            }
        }
    }
}

fn parse_route_sf(file_path: &Path, text: &str) -> P<SourceFile> {
    let posix = file_path.to_string_lossy().replace('\\', "/");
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

fn prop_name_text(prop: P<Node>) -> Option<&'static str> {
    let name = prop.name()?;
    if is_identifier(name) || is_string_literal_like(name) {
        Some(name.text())
    } else {
        None
    }
}

fn find_first_dynamic_import_spec(node: P<Node>) -> Option<String> {
    let mut found: Option<String> = None;
    fn walk(n: P<Node>, found: &mut Option<String>) {
        if found.is_some() {
            return;
        }
        if is_call_expression(n) {
            let call = n.as_call_expression();
            if call.expression().kind() == Kind::ImportKeyword
                && let Some(&arg0) = call.arguments().nodes().first()
                && is_string_literal_like(arg0)
            {
                *found = Some(arg0.text().to_owned());
                return;
            }
        }
        n.for_each_child(&mut |c| {
            walk(c, found);
            found.is_some()
        });
    }
    walk(node, &mut found);
    found
}

fn collect_top_level_route_arrays(sf: P<SourceFile>) -> Vec<P<Node>> {
    let mut arrays = Vec::new();
    // Collect outer-most array literals whose elements contain route objects with `path: ...`
    // without descending inside already-collected route arrays (so `children: [...]` isn't mounted at `/`!).
    fn walk(n: P<Node>, arrays: &mut Vec<P<Node>>) {
        if is_array_literal_expression(n) {
            let elems = n.as_array_literal_expression().elements().nodes();
            let looks_like_routes = elems.iter().any(|&el| {
                is_object_literal_expression(el)
                    && el
                        .as_object_literal_expression()
                        .properties()
                        .nodes()
                        .iter()
                        .any(|&p| is_property_assignment(p) && prop_name_text(p) == Some("path"))
            });
            if looks_like_routes {
                arrays.push(n);
                return;
            }
        }
        n.for_each_child(&mut |c| {
            walk(c, arrays);
            false
        });
    }
    for &stmt in sf.statements().nodes() {
        walk(stmt, &mut arrays);
    }
    arrays
}

fn collect_all_load_children_specs(sf: P<SourceFile>, out: &mut Vec<String>) {
    fn walk(n: P<Node>, out: &mut Vec<String>) {
        if is_property_assignment(n) && prop_name_text(n) == Some("loadChildren") {
            let pa = n.as_property_assignment();
            if let Some(spec) = find_first_dynamic_import_spec(pa.initializer()) {
                out.push(spec);
            }
        }
        n.for_each_child(&mut |c| {
            walk(c, out);
            false
        });
    }
    for &stmt in sf.statements().nodes() {
        walk(stmt, out);
    }
}

struct RouteWalkCtx {
    file_sfs: FxHashMap<PathBuf, P<SourceFile>>,
    discovered: IndexSet<String>,
    static_redirects: IndexMap<String, String>,
}

fn parse_client_routes_array(
    arr_node: P<Node>,
    from_file: &Path,
    prefix: &str,
    visited_stack: &mut FxHashSet<PathBuf>,
    ctx: &mut RouteWalkCtx,
) {
    for &elem in arr_node.as_array_literal_expression().elements().nodes() {
        if !is_object_literal_expression(elem) {
            continue;
        }
        let props = elem.as_object_literal_expression().properties().nodes();
        let mut path_val: Option<&str> = None;
        let mut has_component = false;
        let mut has_redirect_prop = false;
        let mut redirect_str: Option<&str> = None;
        let mut children_arr: Option<P<Node>> = None;
        let mut load_children_spec: Option<String> = None;

        for &prop in props {
            let Some(pname) = prop_name_text(prop) else {
                continue;
            };
            if is_property_assignment(prop) {
                let init = prop.as_property_assignment().initializer();
                match pname {
                    "path" if is_string_literal_like(init) => {
                        path_val = Some(init.text());
                    }
                    "component" | "loadComponent" => {
                        has_component = true;
                    }
                    "redirectTo" => {
                        has_redirect_prop = true;
                        if is_string_literal_like(init) {
                            redirect_str = Some(init.text());
                        }
                    }
                    "children" if is_array_literal_expression(init) => {
                        children_arr = Some(init);
                    }
                    "loadChildren" => {
                        load_children_spec = find_first_dynamic_import_spec(init);
                    }
                    _ => {}
                }
            } else if matches!(pname, "component" | "loadComponent") {
                has_component = true;
            } else if pname == "loadChildren" {
                load_children_spec = find_first_dynamic_import_spec(prop);
            }
        }

        let Some(raw_seg) = path_val.map(str::trim) else {
            continue;
        };
        if raw_seg.contains(':') || raw_seg.contains('*') {
            continue;
        }

        let full_route = join_route_paths(prefix, raw_seg);

        if let Some(raw_target) = redirect_str {
            let t = raw_target.trim();
            let target_url = if t.starts_with("http://")
                || t.starts_with("https://")
                || t.starts_with('/')
            {
                if t.is_empty() { "/".to_owned() } else { t.to_owned() }
            } else {
                join_route_paths(prefix, t)
            };
            ctx.discovered.insert(full_route.clone());
            ctx.static_redirects.insert(full_route.clone(), target_url);
        } else if has_component
            || (children_arr.is_none() && load_children_spec.is_none() && !has_redirect_prop)
        {
            ctx.discovered.insert(full_route.clone());
        }

        if let Some(ch_arr) = children_arr {
            parse_client_routes_array(ch_arr, from_file, &full_route, visited_stack, ctx);
        }

        if let Some(spec) = load_children_spec
            && let Some(child_file) = resolve_route_ts_file(from_file, &spec)
            && !visited_stack.contains(&child_file)
        {
            if !ctx.file_sfs.contains_key(&child_file)
                && let Ok(txt) = std::fs::read_to_string(&child_file)
            {
                ctx.file_sfs
                    .insert(child_file.clone(), parse_route_sf(&child_file, &txt));
            }
            if let Some(&child_sf) = ctx.file_sfs.get(&child_file) {
                visited_stack.insert(child_file.clone());
                let child_arrays = collect_top_level_route_arrays(child_sf);
                for carr in child_arrays {
                    parse_client_routes_array(
                        carr,
                        &child_file,
                        &full_route,
                        visited_stack,
                        ctx,
                    );
                }
                visited_stack.remove(&child_file);
            }
        }
    }
}

fn discover_routes_inner(source_root: &Path) -> NapiDiscoveredRoutes {
    if !source_root.is_dir() {
        return NapiDiscoveredRoutes {
            discovered: Vec::new(),
            excluded_non_prerender: Vec::new(),
            static_redirects: Vec::new(),
            route_headers: Vec::new(),
        };
    }

    let mut client_files = Vec::new();
    let mut server_files = Vec::new();
    walk_route_files_on_disk(source_root, &mut client_files, &mut server_files);
    client_files.sort();
    server_files.sort();

    let mut ctx = RouteWalkCtx {
        file_sfs: FxHashMap::default(),
        discovered: IndexSet::new(),
        static_redirects: IndexMap::new(),
    };
    let mut referenced_children = FxHashSet::default();

    for file in &client_files {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let sf = parse_route_sf(file, &text);
        let mut specs = Vec::new();
        collect_all_load_children_specs(sf, &mut specs);
        for sp in specs {
            if let Some(target) = resolve_route_ts_file(file, &sp) {
                referenced_children.insert(target);
            }
        }
        ctx.file_sfs.insert(file.clone(), sf);
    }

    let root_files: Vec<PathBuf> = client_files
        .iter()
        .filter(|f| !referenced_children.contains(*f))
        .cloned()
        .collect();
    let entry_files = if root_files.is_empty() {
        client_files
    } else {
        root_files
    };

    for root_file in entry_files {
        let Some(&sf) = ctx.file_sfs.get(&root_file) else {
            continue;
        };
        let top_arrays = collect_top_level_route_arrays(sf);
        let mut stack = FxHashSet::default();
        stack.insert(root_file.clone());
        for arr in top_arrays {
            parse_client_routes_array(arr, &root_file, "", &mut stack, &mut ctx);
        }
    }

    let mut excluded_exact = IndexSet::new();
    let mut excluded_prefixes: Vec<String> = Vec::new();
    let mut route_headers: IndexMap<String, HashMap<String, String>> = IndexMap::new();

    for s_file in &server_files {
        let Ok(text) = std::fs::read_to_string(s_file) else {
            continue;
        };
        let sf = parse_route_sf(s_file, &text);
        for arr in collect_top_level_route_arrays(sf) {
            for &elem in arr.as_array_literal_expression().elements().nodes() {
                if !is_object_literal_expression(elem) {
                    continue;
                }
                let mut raw_path_opt: Option<&str> = None;
                let mut mode_opt: Option<&str> = None;
                let mut hdrs_map: HashMap<String, String> = HashMap::new();

                for &prop in elem.as_object_literal_expression().properties.nodes() {
                    if !is_property_assignment(prop) {
                        continue;
                    }
                    let Some(pname) = prop_name_text(prop) else {
                        continue;
                    };
                    let init = prop.as_property_assignment().initializer();
                    match pname {
                        "path" if is_string_literal_like(init) => {
                            raw_path_opt = Some(init.text());
                        }
                        "renderMode" if is_property_access_expression(init) => {
                            let pae = init.as_property_access_expression();
                            if is_identifier(pae.expression())
                                && pae.expression().text() == "RenderMode"
                                && is_identifier(pae.name())
                            {
                                mode_opt = Some(pae.name().text());
                            }
                        }
                        "headers" if is_object_literal_expression(init) => {
                            for &hp in init.as_object_literal_expression().properties().nodes() {
                                if is_property_assignment(hp)
                                    && let Some(hk) = prop_name_text(hp)
                                {
                                    let hv = hp.as_property_assignment().initializer();
                                    if is_string_literal_like(hv) {
                                        hdrs_map.insert(hk.to_owned(), hv.text().to_owned());
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }

                let (Some(raw_p), Some(mode)) = (raw_path_opt, mode_opt) else {
                    continue;
                };
                let clean_p = raw_p.trim().trim_matches('/');
                if let Some(base_pref) = clean_p.strip_suffix("/**")
                    && matches!(mode, "Server" | "Client")
                {
                    let bp = base_pref.trim_matches('/');
                    if !bp.is_empty() {
                        excluded_exact.insert(format!("/{bp}"));
                        excluded_prefixes.push(format!("/{bp}/"));
                    }
                    continue;
                }
                if clean_p.contains(':') || clean_p.contains('*') {
                    continue;
                }
                let route = if clean_p.is_empty() {
                    "/".to_owned()
                } else {
                    format!("/{clean_p}")
                };
                match mode {
                    "Prerender" => {
                        ctx.discovered.insert(route.clone());
                        if !hdrs_map.is_empty() {
                            route_headers.insert(route, hdrs_map);
                        }
                    }
                    "Server" | "Client" => {
                        excluded_exact.insert(route);
                    }
                    _ => {}
                }
            }
        }
    }

    for r in &ctx.discovered {
        if excluded_prefixes.iter().any(|pref| r.starts_with(pref)) {
            excluded_exact.insert(r.clone());
        }
    }

    let is_excluded = |r: &str| {
        excluded_exact.contains(r) || excluded_prefixes.iter().any(|pref| r.starts_with(pref))
    };

    let discovered: Vec<String> = ctx
        .discovered
        .into_iter()
        .filter(|r| !is_excluded(r))
        .collect();
    let static_redirects: Vec<NapiStaticRedirect> = ctx
        .static_redirects
        .into_iter()
        .filter(|(from, _)| !is_excluded(from))
        .map(|(from, to)| NapiStaticRedirect { from, to })
        .collect();
    let route_headers_vec: Vec<NapiRouteHeaderEntry> = route_headers
        .into_iter()
        .map(|(route, headers)| NapiRouteHeaderEntry { route, headers })
        .collect();

    NapiDiscoveredRoutes {
        discovered,
        excluded_non_prerender: excluded_exact.into_iter().collect(),
        static_redirects,
        route_headers: route_headers_vec,
    }
}

/// Discovers static Angular routes, `redirectTo` targets, `RenderMode` exclusions, and `ServerRoute`
/// headers across `*.routes.ts` and `*.routes.server.ts` using `tsrs_parser` AST traversal.
#[napi(js_name = "discoverAngularStaticRoutes")]
#[allow(clippy::needless_pass_by_value)]
pub fn discover_angular_static_routes(source_root: String) -> NapiDiscoveredRoutes {
    tsrs_ast::use_id_blocks();
    let res = discover_routes_inner(Path::new(&source_root));
    tsrs_core::ptr::release_own_arena();
    res
}
