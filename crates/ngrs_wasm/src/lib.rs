//! WebAssembly bindings (`wasm32-unknown-unknown`) for running `ngrs` directly in the browser.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub mod lang_service;
pub mod pkg;
pub mod preview;
pub mod shell;
pub mod vfs;

use ngrs_ngtsc::core::{
    DEFAULT_ANGULAR_CORE_DTS, NgCompiler, NgCompilerHost, NgCompilerOptions,
};
use ngrs_ngtsc::diagnostics::NgDiagnostic;
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{FileSystem, set_file_system};
use ngrs_ngtsc::fmt::{FormatOptions, format_angular_template};
use ngrs_ngtsc::linker::{LinkerPluginOptions, link_file, needs_linking};
use ngrs_ngtsc::transform::CompilationMode;
use serde::{Deserialize, Serialize};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
};
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaygroundCompileInput {
    ts: String,
    #[serde(default)]
    html: Option<String>,
    #[serde(default)]
    scss: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaygroundDiagnostic {
    code: i32,
    category: String,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaygroundCompileOutput {
    js: String,
    css: String,
    diagnostics: Vec<PlaygroundDiagnostic>,
}

/// Compiles a playground Angular component (`ts`, optional `html`, optional `scss`) into Ivy JS,
/// compiled CSS, and diagnostics in-memory on `wasm32`.
#[wasm_bindgen]
pub fn compile_playground(input_json: &str) -> String {
    let input: PlaygroundCompileInput = match serde_json::from_str(input_json) {
        Ok(v) => v,
        Err(err) => {
            return serde_json::to_string(&PlaygroundCompileOutput {
                js: String::new(),
                css: String::new(),
                diagnostics: vec![PlaygroundDiagnostic {
                    code: -1,
                    category: "error".to_owned(),
                    message: format!("Invalid playground input JSON: {err}"),
                }],
            })
            .unwrap_or_default();
        }
    };

    let mut diagnostics: Vec<PlaygroundDiagnostic> = Vec::new();
    let mut compiled_css = String::new();
    if let Some(scss_src) = input.scss.as_deref().filter(|s| !s.trim().is_empty()) {
        match grass_compiler::from_string(
            scss_src.to_owned(),
            &grass_compiler::Options::default(),
        ) {
            Ok(css) => compiled_css = css,
            Err(err) => diagnostics.push(PlaygroundDiagnostic {
                code: 9901,
                category: "error".to_owned(),
                message: format!("SCSS error: {err}"),
            }),
        }
    }

    let ts_options = P::new(CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict: Tristate::True,
        declaration: Tristate::False,
        source_map: Tristate::False,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        root_dirs: Some(vec!["/".to_owned()]),
        ..CompilerOptions::default()
    });

    let mut ng_options = NgCompilerOptions::with_ts_options(ts_options);
    ng_options.compilation_mode = CompilationMode::Local;
    ng_options.strict_templates = false;
    ng_options.strict_injection_parameters = false;

    let mock_fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
    set_file_system(Arc::clone(&mock_fs));

    let core_dir = mock_fs.resolve(&["/node_modules/@angular/core"]);
    let _ = mock_fs.ensure_dir(&core_dir);
    let core_dts = mock_fs.resolve(&["/node_modules/@angular/core/index.d.ts"]);
    let _ = mock_fs.write_file(&core_dts, DEFAULT_ANGULAR_CORE_DTS.as_bytes(), false);

    let src_dir = mock_fs.resolve(&["/src"]);
    let _ = mock_fs.ensure_dir(&src_dir);

    let ts_abs = mock_fs.resolve(&["/src/app.component.ts"]);
    let _ = mock_fs.write_file(&ts_abs, input.ts.as_bytes(), false);

    if let Some(html_src) = input.html.as_deref() {
        let html_abs = mock_fs.resolve(&["/src/app.component.html"]);
        let _ = mock_fs.write_file(&html_abs, html_src.as_bytes(), false);
    }
    if !compiled_css.is_empty() {
        let css_abs = mock_fs.resolve(&["/src/app.component.css"]);
        let _ = mock_fs.write_file(&css_abs, compiled_css.as_bytes(), false);
        let scss_abs = mock_fs.resolve(&["/src/app.component.scss"]);
        let _ = mock_fs.write_file(&scss_abs, compiled_css.as_bytes(), false);
    }

    let root_files = vec![ts_abs.as_str().to_owned()];
    let host = NgCompilerHost::wrap(Arc::clone(&mock_fs), root_files, &ng_options);
    let program = host.create_single_threaded_program(ng_options.ts_options);
    let adapter = host.create_adapter(program, &ng_options);
    let mut compiler = NgCompiler::new(program, Box::new(adapter), ng_options);

    for diag in compiler.get_diagnostics() {
        diagnostics.push(PlaygroundDiagnostic {
            code: diag.code,
            category: format!("{:?}", diag.category).to_lowercase(),
            message: diag.message_text.to_string(),
        });
    }

    let _ = compiler.emit();
    let js_abs = mock_fs.resolve(&["/src/app.component.js"]);
    let js = mock_fs.read_file(&js_abs).unwrap_or_default();

    serde_json::to_string(&PlaygroundCompileOutput {
        js,
        css: compiled_css,
        diagnostics,
    })
    .unwrap_or_default()
}

const BUILTIN_COMMON_DTS: &str = r#"
export declare class CommonModule {}
export declare class NgIf<T = unknown> { ngIf: T; }
export declare class NgFor<T = unknown> { ngForOf: Iterable<T> | null | undefined; }
export declare class NgClass { ngClass: string | string[] | Set<string> | Record<string, any> | null | undefined; }
export declare class NgStyle { ngStyle: Record<string, any> | null | undefined; }
export declare class AsyncPipe { transform<T>(obj: Promise<T> | { subscribe(fn: (v: T) => void): any } | null | undefined): T | null; }
export declare class JsonPipe { transform(value: unknown): string; }
export declare class DatePipe { transform(value: Date | string | number | null | undefined, format?: string): string | null; }
export declare class UpperCasePipe { transform(value: string | null | undefined): string | null; }
export declare class LowerCasePipe { transform(value: string | null | undefined): string | null; }
export declare class DecimalPipe { transform(value: number | string | null | undefined, digitsInfo?: string): string | null; }
export declare class CurrencyPipe { transform(value: number | string | null | undefined, currencyCode?: string): string | null; }
export declare class PercentPipe { transform(value: number | string | null | undefined, digitsInfo?: string): string | null; }
export declare const DOCUMENT: unknown;
export declare function isPlatformBrowser(platformId: Object): boolean;
export declare function isPlatformServer(platformId: Object): boolean;
"#;

const BUILTIN_COMMON_HTTP_DTS: &str = r#"
export declare class HttpClient {
  get<T = unknown>(url: string, options?: Record<string, unknown>): { subscribe(next: (v: T) => void): unknown };
  post<T = unknown>(url: string, body: unknown, options?: Record<string, unknown>): { subscribe(next: (v: T) => void): unknown };
}
export declare function provideHttpClient(...features: unknown[]): unknown;
"#;

const BUILTIN_ROUTER_DTS: &str = r#"
export interface Route { path?: string; component?: unknown; redirectTo?: string; pathMatch?: 'full' | 'prefix'; children?: Route[]; }
export type Routes = Route[];
export declare class RouterOutlet {}
export declare class RouterLink { routerLink: string | readonly any[] | null | undefined; }
export declare class RouterLinkActive { routerLinkActive: string | string[]; routerLinkActiveOptions: { exact: boolean }; }
export declare class Router { navigate(commands: readonly any[], extras?: unknown): Promise<boolean>; readonly url: string; }
export declare class ActivatedRoute { readonly snapshot: Record<string, unknown>; }
export declare function provideRouter(routes: Routes, ...features: unknown[]): unknown;
export declare function withHashLocation(): unknown;
"#;

const BUILTIN_FORMS_DTS: &str = r#"
export declare class FormsModule {}
export declare class ReactiveFormsModule {}
export declare class FormControl<T = any> {
  constructor(value?: T, validatorOrOpts?: unknown);
  readonly value: T;
  setValue(value: T): void;
  reset(value?: T): void;
}
export declare class FormGroup<T = Record<string, any>> {
  constructor(controls: T);
  readonly value: Record<string, unknown>;
  readonly valid: boolean;
}
export declare class Validators {
  static required(control: unknown): Record<string, unknown> | null;
  static minLength(minLength: number): (control: unknown) => Record<string, unknown> | null;
}
export declare class NgModel { ngModel: unknown; }
"#;

const BUILTIN_PLATFORM_BROWSER_DTS: &str = r#"
export declare function bootstrapApplication(rootComponent: unknown, options?: { providers?: unknown[] }): Promise<unknown>;
export interface SafeHtml {}
export interface SafeResourceUrl {}
export declare class DomSanitizer {
  bypassSecurityTrustHtml(value: string): SafeHtml;
  bypassSecurityTrustResourceUrl(value: string): SafeResourceUrl;
}
"#;

/// Returns a JSON map of built-in `@angular/*` `.d.ts` files for Monaco Editor IntelliSense.
#[wasm_bindgen]
pub fn get_builtin_angular_dts() -> String {
    let mut map: BTreeMap<&str, &str> = BTreeMap::new();
    map.insert("/node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
    map.insert("/node_modules/@angular/common/index.d.ts", BUILTIN_COMMON_DTS);
    map.insert("/node_modules/@angular/common/http/index.d.ts", BUILTIN_COMMON_HTTP_DTS);
    map.insert("/node_modules/@angular/router/index.d.ts", BUILTIN_ROUTER_DTS);
    map.insert("/node_modules/@angular/forms/index.d.ts", BUILTIN_FORMS_DTS);
    map.insert("/node_modules/@angular/platform-browser/index.d.ts", BUILTIN_PLATFORM_BROWSER_DTS);
    serde_json::to_string(&map).unwrap_or_default()
}

#[derive(Debug)]
struct VfsGrassFs<'a> {
    files: &'a BTreeMap<String, String>,
}

impl VfsGrassFs<'_> {
    fn norm(path: &Path) -> String {
        let mut stack: Vec<&str> = Vec::new();
        let raw = path.to_string_lossy().replace('\\', "/");
        for seg in raw.split('/') {
            match seg {
                "" | "." => {}
                ".." => {
                    stack.pop();
                }
                s => stack.push(s),
            }
        }
        format!("/{}", stack.join("/"))
    }
}

impl grass_compiler::Fs for VfsGrassFs<'_> {
    fn is_dir(&self, path: &Path) -> bool {
        let n = Self::norm(path);
        if n == "/" {
            return true;
        }
        let prefix = format!("{n}/");
        self.files.keys().any(|k| k.starts_with(&prefix))
    }

    fn is_file(&self, path: &Path) -> bool {
        let n = Self::norm(path);
        self.files.contains_key(&n)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let n = Self::norm(path);
        self.files
            .get(&n)
            .map(|s| s.as_bytes().to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("Not found in VFS: {n}")))
    }
}

fn read_angular_json_include_paths(raw_sources: &BTreeMap<String, String>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Some(raw) = raw_sources.get("/angular.json") else {
        return out;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return out;
    };
    let Some(projects) = val.get("projects").and_then(|v| v.as_object()) else {
        return out;
    };
    for proj in projects.values() {
        let Some(arr) = proj
            .pointer("/architect/build/options/stylePreprocessorOptions/includePaths")
            .and_then(|v| v.as_array())
        else {
            continue;
        };
        for item in arr {
            if let Some(s) = item.as_str() {
                out.push(PathBuf::from(normalize_vfs_path(s)));
            }
        }
    }
    out
}

/// Formats an Angular HTML template string using `ngrs_ngtsc::fmt`.
#[wasm_bindgen]
pub fn format_angular_html(source: &str) -> String {
    format_angular_template(source, &FormatOptions::default()).formatted
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkResultOutput {
    linked: bool,
    code: String,
    error: Option<String>,
}

/// Runs the Rust Angular Linker on a Partial-Ivy JS module (`ɵɵngDeclare*` -> Full-AOT `ɵɵdefine*`)
/// directly in the browser.
#[wasm_bindgen]
pub fn link_angular_js(file_name: &str, code: &str) -> String {
    if !needs_linking(file_name, code) {
        return serde_json::to_string(&LinkResultOutput {
            linked: false,
            code: code.to_owned(),
            error: None,
        })
        .unwrap_or_default();
    }
    let opts = LinkerPluginOptions {
        source_mapping: Some(false),
        linker_jit_mode: Some(true),
        ..LinkerPluginOptions::default()
    };
    match link_file(file_name, code, &opts) {
        Ok(res) => serde_json::to_string(&LinkResultOutput {
            linked: res.has_linked_declarations,
            code: res.code,
            error: None,
        })
        .unwrap_or_default(),
        Err(err) => serde_json::to_string(&LinkResultOutput {
            linked: false,
            code: code.to_owned(),
            error: Some(err.to_string()),
        })
        .unwrap_or_default(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceCompileInput {
    files: BTreeMap<String, String>,
    #[serde(default)]
    hmr: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceDiagnostic {
    file: Option<String>,
    line: Option<u32>,
    col: Option<u32>,
    end_line: Option<u32>,
    end_col: Option<u32>,
    start: Option<u32>,
    length: Option<u32>,
    code: i32,
    category: String,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceCompileOutput {
    emitted_files: BTreeMap<String, String>,
    hmr_updates: BTreeMap<String, String>,
    styles: BTreeMap<String, String>,
    diagnostics: Vec<WorkspaceDiagnostic>,
}

fn normalize_vfs_path(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    let stripped = trimmed.trim_start_matches("./");
    if stripped.starts_with('/') {
        stripped.to_owned()
    } else {
        format!("/{stripped}")
    }
}

fn offset_to_line_col(source: &str, offset: u32) -> (u32, u32) {
    let byte_idx = (offset as usize).min(source.len());
    let mut safe_idx = byte_idx;
    while safe_idx > 0 && !source.is_char_boundary(safe_idx) {
        safe_idx -= 1;
    }
    let prefix = &source[..safe_idx];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32 + 1;
    let col = match prefix.rfind('\n') {
        Some(pos) => prefix[pos + 1..].chars().count() as u32 + 1,
        None => prefix.chars().count() as u32 + 1,
    };
    (line, col)
}

fn parse_grass_line_col(err: &str) -> (Option<u32>, Option<u32>) {
    for line in err.lines() {
        let trimmed = line.trim();
        if let Some((_, loc)) = trimmed.rsplit_once("stdin:") {
            let mut nums = loc.split(':');
            if let (Some(l_str), Some(c_str)) = (nums.next(), nums.next())
                && let (Ok(ln), Ok(col)) = (l_str.parse::<u32>(), c_str.parse::<u32>())
            {
                return (Some(ln), Some(col));
            }
        }
        if let Some((num_part, _)) = trimmed.split_once('│').or_else(|| trimmed.split_once('|'))
            && let Ok(ln) = num_part.trim().parse::<u32>()
        {
            return (Some(ln), Some(1));
        }
    }
    (None, None)
}

fn push_ng_diag(
    diag: &NgDiagnostic,
    normalized_sources: &BTreeMap<String, String>,
    seen: &mut HashSet<(Option<String>, Option<u32>, i32)>,
    out: &mut Vec<WorkspaceDiagnostic>,
) {
    let file = diag.file_name.as_deref().map(normalize_vfs_path);
    if !seen.insert((file.clone(), diag.start, diag.code)) {
        return;
    }
    let (line, col, end_line, end_col) = match (file.as_deref(), diag.start) {
        (Some(f), Some(start)) => normalized_sources
            .get(f)
            .map(|src| {
                let (l, c) = offset_to_line_col(src, start);
                let end_off = start.saturating_add(diag.length.unwrap_or(1).max(1));
                let (el, ec) = offset_to_line_col(src, end_off);
                (Some(l), Some(c), Some(el), Some(ec))
            })
            .unwrap_or((None, None, None, None)),
        _ => (None, None, None, None),
    };
    out.push(WorkspaceDiagnostic {
        file,
        line,
        col,
        end_line,
        end_col,
        start: diag.start,
        length: diag.length,
        code: diag.code,
        category: format!("{:?}", diag.category).to_lowercase(),
        message: diag.message_text.to_string(),
    });
}

#[derive(Default)]
struct ParsedTsConfig {
    strict: Option<bool>,
    experimental_decorators: Option<bool>,
    target: Option<ScriptTarget>,
    paths_base_path: Option<String>,
    paths: Option<std::sync::Arc<tsrs_core::collections::OrderedMap<String, Option<Vec<String>>>>>,
    strict_templates: Option<bool>,
    strict_injection_parameters: Option<bool>,
}

fn parse_workspace_tsconfig(
    raw: &str,
    diagnostics: &mut Vec<WorkspaceDiagnostic>,
) -> ParsedTsConfig {
    let mut out = ParsedTsConfig::default();
    let val: serde_json::Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(err) => {
            diagnostics.push(WorkspaceDiagnostic {
                file: Some("/tsconfig.json".to_owned()),
                line: Some(err.line() as u32),
                col: Some(err.column() as u32),
                end_line: Some(err.line() as u32),
                end_col: Some(err.column() as u32 + 1),
                start: None,
                length: None,
                code: 5024,
                category: "error".to_owned(),
                message: format!("Invalid /tsconfig.json: {err}"),
            });
            return out;
        }
    };

    if let Some(co) = val.get("compilerOptions").and_then(|v| v.as_object()) {
        out.strict = co.get("strict").and_then(|v| v.as_bool());
        out.experimental_decorators = co.get("experimentalDecorators").and_then(|v| v.as_bool());
        if let Some(t) = co.get("target").and_then(|v| v.as_str()) {
            out.target = match t.to_ascii_lowercase().as_str() {
                "es2020" => Some(ScriptTarget::ES2020),
                "es2021" => Some(ScriptTarget::ES2021),
                "es2022" => Some(ScriptTarget::ES2022),
                "esnext" => Some(ScriptTarget::ES_NEXT),
                _ => None,
            };
        }
        if let Some(base_url) = co.get("baseUrl").and_then(|v| v.as_str()) {
            let norm_base = normalize_vfs_path(base_url);
            out.paths_base_path = Some(if norm_base == "/." { "/".to_owned() } else { norm_base });
        }
        if let Some(paths_obj) = co.get("paths").and_then(|v| v.as_object()) {
            let base = out.paths_base_path.clone().unwrap_or_else(|| "/".to_owned());
            let mut map = tsrs_core::collections::new_ordered_map_with_size_hint(paths_obj.len());
            for (alias, targets_val) in paths_obj {
                if let Some(arr) = targets_val.as_array() {
                    let targets: Vec<String> = arr
                        .iter()
                        .filter_map(|x| x.as_str())
                        .map(|s| {
                            let clean = s.trim().replace('\\', "/");
                            let stripped = clean.trim_start_matches("./");
                            if stripped.starts_with('/') {
                                stripped.to_owned()
                            } else if base == "/" {
                                format!("/{stripped}")
                            } else {
                                format!("{}/{stripped}", base.trim_end_matches('/'))
                            }
                        })
                        .collect();
                    if !targets.is_empty() {
                        map.insert(alias.clone(), Some(targets));
                    }
                }
            }
            if !map.is_empty() {
                out.paths_base_path = Some(base);
                out.paths = Some(std::sync::Arc::new(map));
            }
        }
    }

    if let Some(aco) = val.get("angularCompilerOptions").and_then(|v| v.as_object()) {
        out.strict_templates = aco.get("strictTemplates").and_then(|v| v.as_bool());
        out.strict_injection_parameters = aco
            .get("strictInjectionParameters")
            .and_then(|v| v.as_bool());
    }
    out
}

fn has_ext(path: &str, ext: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn ensure_parent_dirs(fs: &Arc<dyn FileSystem>, abs_path: &ngrs_ngtsc::file_system::AbsoluteFsPath) {
    let s = abs_path.as_str();
    if let Some(idx) = s.rfind('/')
        && idx > 0
    {
        let parent = fs.resolve(&[&s[..idx]]);
        let _ = fs.ensure_dir(&parent);
    }
}

/// Compiles a multi-file virtual Angular workspace (`{ files: Record<string, string> }`) into
/// emitted JS modules, compiled CSS/SCSS, and per-file diagnostics in-memory on `wasm32`.
#[wasm_bindgen]
pub fn compile_workspace(input_json: &str) -> String {
    let input: WorkspaceCompileInput = match serde_json::from_str(input_json) {
        Ok(v) => v,
        Err(err) => {
            return serde_json::to_string(&WorkspaceCompileOutput {
                emitted_files: BTreeMap::new(),
                hmr_updates: BTreeMap::new(),
                styles: BTreeMap::new(),
                diagnostics: vec![WorkspaceDiagnostic {
                    file: None,
                    line: None,
                    col: None,
                    end_line: None,
                    end_col: None,
                    start: None,
                    length: None,
                    code: -1,
                    category: "error".to_owned(),
                    message: format!("Invalid workspace input JSON: {err}"),
                }],
            })
            .unwrap_or_default();
        }
    };

    let mock_fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
    set_file_system(Arc::clone(&mock_fs));

    let builtin_dts: [(&str, &str); 6] = [
        ("/node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS),
        ("/node_modules/@angular/common/index.d.ts", BUILTIN_COMMON_DTS),
        ("/node_modules/@angular/common/http/index.d.ts", BUILTIN_COMMON_HTTP_DTS),
        ("/node_modules/@angular/router/index.d.ts", BUILTIN_ROUTER_DTS),
        ("/node_modules/@angular/forms/index.d.ts", BUILTIN_FORMS_DTS),
        ("/node_modules/@angular/platform-browser/index.d.ts", BUILTIN_PLATFORM_BROWSER_DTS),
    ];
    for (dts_path, dts_content) in builtin_dts {
        let abs_dts = mock_fs.resolve(&[dts_path]);
        ensure_parent_dirs(&mock_fs, &abs_dts);
        let _ = mock_fs.write_file(&abs_dts, dts_content.as_bytes(), false);
    }

    let mut raw_sources: BTreeMap<String, String> = BTreeMap::new();
    for (raw_path, content) in input.files {
        raw_sources.insert(normalize_vfs_path(&raw_path), content);
    }

    let include_paths = read_angular_json_include_paths(&raw_sources);
    let grass_vfs = VfsGrassFs { files: &raw_sources };

    let mut normalized_sources: BTreeMap<String, String> = BTreeMap::new();
    let mut styles: BTreeMap<String, String> = BTreeMap::new();
    let mut diagnostics: Vec<WorkspaceDiagnostic> = Vec::new();
    let mut root_files: Vec<String> = Vec::new();
    let mut expected_js: Vec<(String, String)> = Vec::new();

    for (norm, content) in &raw_sources {
        let abs = mock_fs.resolve(&[norm]);
        ensure_parent_dirs(&mock_fs, &abs);

        if has_ext(norm, "scss") || has_ext(norm, "sass") {
            let file_name = norm.rsplit('/').next().unwrap_or(norm);
            let is_partial = file_name.starts_with('_');
            let compiled = if content.trim().is_empty() || is_partial {
                String::new()
            } else {
                let grass_opts = grass_compiler::Options::default()
                    .fs(&grass_vfs)
                    .load_paths(&include_paths);
                match grass_compiler::from_path(norm, &grass_opts) {
                    Ok(css) => css,
                    Err(err) => {
                        let msg = err.to_string();
                        let (line, col) = parse_grass_line_col(&msg);
                        diagnostics.push(WorkspaceDiagnostic {
                            file: Some(norm.clone()),
                            line,
                            col,
                            end_line: line,
                            end_col: col.map(|c| c + 1),
                            start: None,
                            length: None,
                            code: 9901,
                            category: "error".to_owned(),
                            message: format!("SCSS error in {norm}: {msg}"),
                        });
                        String::new()
                    }
                }
            };
            let _ = mock_fs.write_file(&abs, compiled.as_bytes(), false);
            styles.insert(norm.clone(), compiled);
            normalized_sources.insert(norm.clone(), content.clone());
            continue;
        }

        if has_ext(norm, "css") {
            let _ = mock_fs.write_file(&abs, content.as_bytes(), false);
            styles.insert(norm.clone(), content.clone());
            normalized_sources.insert(norm.clone(), content.clone());
            continue;
        }

        let _ = mock_fs.write_file(&abs, content.as_bytes(), false);
        normalized_sources.insert(norm.clone(), content.clone());

        let is_ts = (has_ext(norm, "ts") || has_ext(norm, "mts")) && !norm.ends_with(".d.ts");
        if is_ts {
            let js_path = if let Some(stem) = norm.strip_suffix(".mts") {
                format!("{stem}.mjs")
            } else if let Some(stem) = norm.strip_suffix(".ts") {
                format!("{stem}.js")
            } else {
                norm.clone()
            };
            root_files.push(abs.as_str().to_owned());
            expected_js.push((norm.clone(), js_path));
        }
    }

    if root_files.is_empty() {
        return serde_json::to_string(&WorkspaceCompileOutput {
            emitted_files: BTreeMap::new(),
            hmr_updates: BTreeMap::new(),
            styles,
            diagnostics,
        })
        .unwrap_or_default();
    }

    let parsed_tsconfig = normalized_sources
        .get("/tsconfig.json")
        .map(|raw| parse_workspace_tsconfig(raw, &mut diagnostics))
        .unwrap_or_default();

    let ts_options = P::new(CompilerOptions {
        target: parsed_tsconfig.target.unwrap_or(ScriptTarget::ES2022),
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: match parsed_tsconfig.experimental_decorators {
            Some(false) => Tristate::False,
            _ => Tristate::True,
        },
        strict: match parsed_tsconfig.strict {
            Some(false) => Tristate::False,
            _ => Tristate::True,
        },
        declaration: Tristate::False,
        source_map: Tristate::False,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        root_dirs: Some(vec!["/".to_owned()]),
        paths_base_path: parsed_tsconfig.paths_base_path.unwrap_or_default(),
        paths: parsed_tsconfig.paths,
        ..CompilerOptions::default()
    });

    let mut ng_options = NgCompilerOptions::with_ts_options(ts_options);
    ng_options.compilation_mode = CompilationMode::Local;
    ng_options.enable_hmr = input.hmr;
    ng_options.strict_templates = parsed_tsconfig.strict_templates.unwrap_or(false);
    ng_options.strict_injection_parameters = parsed_tsconfig
        .strict_injection_parameters
        .unwrap_or(false);

    let host = NgCompilerHost::wrap(Arc::clone(&mock_fs), root_files, &ng_options);
    let program = host.create_single_threaded_program(ng_options.ts_options);
    let adapter = host.create_adapter(program, &ng_options);
    let mut compiler = NgCompiler::new(program, Box::new(adapter), ng_options);

    let mut seen_diags: HashSet<(Option<String>, Option<u32>, i32)> = HashSet::new();
    for diag in compiler.get_diagnostics() {
        push_ng_diag(&diag, &normalized_sources, &mut seen_diags, &mut diagnostics);
    }

    let emitted_map = compiler.emit();

    let mut emitted_files: BTreeMap<String, String> = BTreeMap::new();
    let mut hmr_updates: BTreeMap<String, String> = BTreeMap::new();
    for (ts_path, js_path) in expected_js {
        if let Some(js_code) = emitted_map.get(&js_path) {
            emitted_files.insert(js_path, js_code.to_owned());
        } else {
            let js_abs = mock_fs.resolve(&[&js_path]);
            if let Ok(js_code) = mock_fs.read_file(&js_abs) {
                emitted_files.insert(js_path, js_code);
            }
        }
        if input.hmr
            && let Some(sf) = compiler.program().get_source_file(&ts_path)
        {
            for &stmt in sf.statements().nodes() {
                if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                    && let Some(hmr_js) = compiler.emit_hmr_update_module(&cls)
                {
                    let key = format!("{ts_path}@{}", cls.name);
                    hmr_updates.insert(key, hmr_js);
                }
            }
        }
    }

    serde_json::to_string(&WorkspaceCompileOutput {
        emitted_files,
        hmr_updates,
        styles,
        diagnostics,
    })
    .unwrap_or_default()
}

/// Unpack a raw `.tgz` npm tarball into an in-memory map (`/node_modules/<pkg>/...`).
#[wasm_bindgen]
pub fn unpack_npm_tgz(pkg_name: &str, tgz_bytes: &[u8]) -> String {
    match pkg::unpack_npm_tgz(pkg_name, tgz_bytes) {
        Ok(res) => serde_json::to_string(&res).unwrap_or_default(),
        Err(err) => serde_json::json!({ "error": err }).to_string(),
    }
}

/// Resolve an Angular HTML template cursor target (tag selector, directive, or component/service member) -> `.ts` file location.
#[wasm_bindgen]
pub fn resolve_angular_template_target(
    files_json: &str,
    html_path: &str,
    line: usize,
    col: usize,
) -> String {
    let files_map: BTreeMap<String, String> = serde_json::from_str(files_json).unwrap_or_default();
    match lang_service::resolve_angular_template_target(&files_map, html_path, line, col) {
        Some(target) => serde_json::to_string(&target).unwrap_or_else(|_| "null".to_string()),
        None => "null".to_string(),
    }
}

/// Return Angular template completions (component members + workspace selectors) for a given HTML file.
#[wasm_bindgen]
pub fn get_angular_template_completions(files_json: &str, html_path: &str) -> String {
    let files_map: BTreeMap<String, String> = serde_json::from_str(files_json).unwrap_or_default();
    let res = lang_service::get_angular_template_completions(&files_map, html_path);
    serde_json::to_string(&res).unwrap_or_default()
}

/// Merge global CSS from `angular.json` `styles` (including `/node_modules/...`) with compiled workspace styles.
#[wasm_bindgen]
pub fn resolve_global_styles(
    files_json: &str,
    node_modules_json: &str,
    compiled_styles_json: &str,
) -> String {
    let files_map: BTreeMap<String, String> = serde_json::from_str(files_json).unwrap_or_default();
    let nm_map: BTreeMap<String, String> =
        serde_json::from_str(node_modules_json).unwrap_or_default();
    let compiled_map: BTreeMap<String, String> =
        serde_json::from_str(compiled_styles_json).unwrap_or_default();
    lang_service::resolve_global_styles(&files_map, &nm_map, &compiled_map)
}

/// Execute a sandbox shell command against the workspace VFS (`files` + `folders`).
#[wasm_bindgen]
pub fn exec_shell(files_json: &str, folders_json: &str, cwd: &str, command: &str) -> String {
    let files_map: BTreeMap<String, String> =
        serde_json::from_str(files_json).unwrap_or_default();
    let folders: Vec<String> = serde_json::from_str(folders_json).unwrap_or_default();
    let mut mem_vfs = vfs::MemoryVfs::from_map(files_map);
    for dir in folders {
        use vfs::VfsBackend;
        mem_vfs.mkdir_p(&dir);
    }

    let exec = shell::exec_shell_command(&mut mem_vfs, cwd, command);
    let out_dirs: Vec<String> = mem_vfs
        .dirs
        .into_iter()
        .filter(|d| d != "/")
        .collect();

    serde_json::json!({
        "stdout": exec.stdout,
        "stderr": exec.stderr,
        "exitCode": exec.exit_code,
        "cwd": exec.cwd,
        "fsChanged": exec.fs_changed,
        "action": exec.action,
        "actionArg": exec.action_arg,
        "files": if exec.fs_changed { Some(mem_vfs.files) } else { None },
        "folders": if exec.fs_changed { Some(out_dirs) } else { None },
    })
    .to_string()
}

/// Assembles the full live Dockrs preview or published standalone `index.html` document
/// (including `<script type="importmap">` Blob bootstrap, HMR bridge, and runtime console forwarding).
#[wasm_bindgen]
pub fn assemble_sandbox_preview_html(input_json: &str) -> String {
    preview::assemble_sandbox_preview_html_impl(input_json)
}

#[cfg(test)]
mod tests {
    use super::compile_workspace;

    #[test]
    fn compiles_multi_file_angular_workspace() {
        let input = serde_json::json!({
            "files": {
                "/src/main.ts": "import { bootstrapApplication } from '@angular/platform-browser';\nimport { AppComponent } from './app/app.component';\nbootstrapApplication(AppComponent);\n",
                "/src/app/app.component.ts": "import { Component } from '@angular/core';\nimport { BadgeComponent } from './badge.component';\n@Component({ selector: 'app-root', standalone: true, imports: [BadgeComponent], template: '<app-badge />' })\nexport class AppComponent {}\n",
                "/src/app/badge.component.ts": "import { Component, input } from '@angular/core';\n@Component({ selector: 'app-badge', standalone: true, templateUrl: './badge.component.html', styleUrl: './badge.component.scss' })\nexport class BadgeComponent { label = input('ok'); }\n",
                "/src/app/badge.component.html": "<span class=\"b\">{{ label() }}</span>",
                "/src/app/badge.component.scss": "$accent: #ff7a18;\n.b { color: $accent; }\n"
            }
        });
        let raw = compile_workspace(&input.to_string());
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        let emitted = parsed["emittedFiles"].as_object().expect("emittedFiles object");
        assert!(emitted.contains_key("/src/main.js"));
        assert!(emitted.contains_key("/src/app/app.component.js"));
        let badge_js = emitted["/src/app/badge.component.js"].as_str().unwrap();
        assert!(badge_js.contains("ɵɵdefineComponent"));
        assert!(badge_js.contains("#ff7a18"));
    }

    #[test]
    fn compiles_multi_file_workspace_with_hmr() {
        let input = serde_json::json!({
            "hmr": true,
            "files": {
                "/src/app/app.component.ts": "import { Component } from '@angular/core';\n@Component({ selector: 'app-root', standalone: true, template: '<p>hi</p>' })\nexport class AppComponent {}\n"
            }
        });
        let raw = compile_workspace(&input.to_string());
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        let js = parsed["emittedFiles"]["/src/app/app.component.js"].as_str().unwrap();
        assert!(js.contains("ɵɵreplaceMetadata"), "expected ɵɵreplaceMetadata in:\n{js}");
        let updates = parsed["hmrUpdates"].as_object().expect("hmrUpdates object");
        let hmr_mod = updates["/src/app/app.component.ts@AppComponent"].as_str().expect("AppComponent hmr module");
        assert!(hmr_mod.contains("AppComponent_UpdateMetadata"));
    }

    #[test]
    fn reports_ts_syntactic_and_scss_line_col_diagnostics() {
        let input = serde_json::json!({
            "hmr": true,
            "files": {
                "/src/app/app.component.ts": "import { Component } from '@angular/core';\nconst broken = ;\n@Component({ selector: 'app-root', standalone: true, template: '<p>hi</p>' })\nexport class AppComponent {}\n",
                "/src/app/app.component.scss": "h1 {\n  color: ;\n}\n"
            }
        });
        let raw = compile_workspace(&input.to_string());
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        let diags = parsed["diagnostics"].as_array().expect("diagnostics array");
        assert!(diags.iter().any(|d| d["file"] == "/src/app/app.component.ts" && d["line"] == 2), "diags: {diags:#?}");
        assert!(diags.iter().any(|d| d["file"] == "/src/app/app.component.scss" && d["line"].as_u64().is_some()), "diags: {diags:#?}");
    }

    #[test]
    fn parses_tsconfig_paths_and_reports_invalid_tsconfig_json() {
        let valid_input = serde_json::json!({
            "hmr": true,
            "files": {
                "/tsconfig.json": "{\"compilerOptions\":{\"baseUrl\":\".\",\"paths\":{\"@app/*\":[\"src/app/*\"]}}}",
                "/src/app/counter.service.ts": "export const STEP = 5;\n",
                "/src/app/app.component.ts": "import { Component } from '@angular/core';\nimport { STEP } from '@app/counter.service';\n@Component({ selector: 'app-root', standalone: true, template: '<p>{{ step }}</p>' })\nexport class AppComponent { step = STEP; }\n"
            }
        });
        let parsed: serde_json::Value =
            serde_json::from_str(&compile_workspace(&valid_input.to_string())).unwrap();
        assert!(parsed["emittedFiles"]["/src/app/app.component.js"].as_str().unwrap().contains("STEP"));

        let invalid_input = serde_json::json!({
            "files": {
                "/tsconfig.json": "{ bad json",
                "/src/main.ts": "export const x = 1;"
            }
        });
        let bad_parsed: serde_json::Value =
            serde_json::from_str(&compile_workspace(&invalid_input.to_string())).unwrap();
        assert!(bad_parsed["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["file"] == "/tsconfig.json"));
    }

    #[test]
    fn links_partial_ivy_to_full_aot() {
        let partial = r#"
import * as i0 from "@angular/core";
export class DemoSvc {
  static ɵfac = function DemoSvc_Factory(__ngFactoryType__) { return new (__ngFactoryType__ || DemoSvc)(); };
  static ɵprov = i0.ɵɵngDeclareInjectable({ minVersion: "12.0.0", version: "21.2.26", ngImport: i0, type: DemoSvc });
}
"#;
        let raw = super::link_angular_js("/node_modules/demo/index.mjs", partial);
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["linked"], true);
        let code = parsed["code"].as_str().unwrap();
        assert!(code.contains("ɵɵdefineInjectable"), "got: {code}");
        assert!(!code.contains("ɵɵngDeclareInjectable"), "got: {code}");
    }

    #[test]
    fn compiles_vfs_scss_use_partials_and_include_paths() {
        let input = serde_json::json!({
            "files": {
                "/angular.json": "{\"projects\":{\"app\":{\"architect\":{\"build\":{\"options\":{\"stylePreprocessorOptions\":{\"includePaths\":[\"src/styles\"]}}}}}}}",
                "/src/styles/_tokens.scss": "$brand: #ff7a18;\n",
                "/src/app/app.component.scss": "@use 'tokens';\nh1 { color: tokens.$brand; }\n",
                "/src/app/app.component.ts": "import { Component } from '@angular/core';\n@Component({ selector: 'app-root', standalone: true, template: '<h1>Hi</h1>', styleUrl: './app.component.scss' })\nexport class AppComponent {}\n"
            }
        });
        let raw = compile_workspace(&input.to_string());
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["diagnostics"].as_array().unwrap().len(), 0, "diags: {parsed:#?}");
        let css = parsed["styles"]["/src/app/app.component.scss"].as_str().unwrap();
        assert!(css.contains("#ff7a18"), "expected compiled token color in: {css}");
    }

    #[test]
    fn unpacks_npm_tgz_tarball_in_rust() {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use std::io::Write;
        use tar::{Builder, Header};

        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut ar = Builder::new(&mut gz);
            let pkg_json = br#"{"name":"demo-pkg","version":"1.2.3","module":"./esm/index.mjs"}"#;
            let mut hdr1 = Header::new_gnu();
            hdr1.set_size(pkg_json.len() as u64);
            hdr1.set_mode(0o644);
            hdr1.set_cksum();
            ar.append_data(&mut hdr1, "package/package.json", &pkg_json[..]).unwrap();

            let index_mjs = b"export const answer = 42;\n";
            let mut hdr2 = Header::new_gnu();
            hdr2.set_size(index_mjs.len() as u64);
            hdr2.set_mode(0o644);
            hdr2.set_cksum();
            ar.append_data(&mut hdr2, "package/esm/index.mjs", &index_mjs[..]).unwrap();
            ar.finish().unwrap();
        }
        gz.flush().unwrap();
        let tgz_bytes = gz.finish().unwrap();

        let raw = super::unpack_npm_tgz("demo-pkg", &tgz_bytes);
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["name"], "demo-pkg");
        assert_eq!(parsed["version"], "1.2.3");
        assert_eq!(parsed["mainEntry"], "/node_modules/demo-pkg/esm/index.mjs");
        assert_eq!(parsed["files"]["/node_modules/demo-pkg/esm/index.mjs"], "export const answer = 42;\n");
    }

    #[test]
    fn executes_sandbox_shell_commands() {
        let files = serde_json::json!({
            "/package.json": "{\"dependencies\":{\"@angular/core\":\"21.2.26\"}}",
            "/src/main.ts": "console.log('hi');"
        });
        let folders = serde_json::json!(["/src"]);

        let mk = serde_json::from_str::<serde_json::Value>(&super::exec_shell(
            &files.to_string(),
            &folders.to_string(),
            "/",
            "mkdir /src/utils",
        ))
        .unwrap();
        assert_eq!(mk["exitCode"], 0);
        assert_eq!(mk["fsChanged"], true);
        assert!(mk["folders"].as_array().unwrap().iter().any(|d| d == "/src/utils"));

        let ls = serde_json::from_str::<serde_json::Value>(&super::exec_shell(
            &files.to_string(),
            &folders.to_string(),
            "/src",
            "ls",
        ))
        .unwrap();
        assert!(ls["stdout"].as_str().unwrap().contains("main.ts"));

        let npm_i = serde_json::from_str::<serde_json::Value>(&super::exec_shell(
            &files.to_string(),
            &folders.to_string(),
            "/",
            "npm install dayjs",
        ))
        .unwrap();
        assert_eq!(npm_i["action"], "npm_install");
        assert_eq!(npm_i["actionArg"], "dayjs");
    }
}
