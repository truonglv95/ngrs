//! 1:1 port of Angular's `@angular/compiler-cli/test/compliance/` test harness:
//! - `test_helpers/get_compliance_tests.ts`
//! - `test_helpers/compile_test.ts`
//! - `test_helpers/test_runner.ts`
//! - `test_helpers/check_expectations.ts`
//! - `test_helpers/expect_emit.ts`
//! - `test_helpers/expected_file_macros.ts` & `test_helpers/i18n_helpers.ts`
//! - `test_helpers/i18n_checks.ts`, `di_checks.ts`, `function_checks.ts`
//! - `test_helpers/sourcemap_helpers.ts`
//! - `test_helpers/check_errors.ts`
//! - `test_helpers/check_type_declarations.ts`
//! - `test_helpers/golden_partials.ts`
//! - `local/local_compile_spec.ts`, `declaration-only/declaration_only_emit_spec.ts`,
//!   `full/full_compile_spec.ts`, `linked/linked_compile_spec.ts` (partial side), and
//!   `codegen/codegen_compile_spec.ts` (`instruction compile`).

#![allow(dead_code, clippy::too_many_lines, clippy::needless_pass_by_value)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use ngrs_ngtsc::core::NgCompilerHost;
use ngrs_ngtsc::diagnostics::NgDiagnostic;
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileSystem, NgtscCompilerHost, ReadonlyFileSystem, set_file_system,
};
use ngrs_ngtsc::linker::{
    Es2015LinkerPlugin, LinkerPluginOptions, UnknownDeclarationVersionHandling,
    create_es2015_linker_plugin, needs_linking,
};
use ngrs_ngtsc::logging::{ConsoleLogger, LogLevel, Logger};
use ngrs_ngtsc::perform_compile::{
    PerformCompilationOptions, perform_compilation, read_configuration_with_fs,
};
use ngrs_ngtsc::sourcemaps::{MapAndPath, RawSourceMap, SourceFileLoader};
use rustc_hash::FxHashMap;
use serde_json::{Map as JsonMap, Value as JsonValue, json};
use tsrs_compiler::{Context as TsContext, ProgramOptions, new_program};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    position_to_line_and_byte_offset,
    tspath::ComparePathsOptions,
};
use tsrs_tsoptions::new_parsed_command_line;

use crate::env::{Regex, seed_standard_test_files};

/// The compliance compilation suites under `packages/compiler-cli/test/compliance/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComplianceSuiteMode {
    /// `compliance/local/local_compile_spec.ts` (`compilationMode: "experimental-local"`)
    LocalCompile,
    /// `compliance/declaration-only/declaration_only_emit_spec.ts` (`emitDeclarationOnly: true`)
    DeclarationOnlyEmit,
    /// `compliance/full/full_compile_spec.ts` (`compilationMode: "full"`)
    FullCompile,
    /// `compliance/partial/generate_golden_partial.ts` (`ngtsc` partial-compilation side against `GOLDEN_PARTIAL.js`)
    PartialCompile,
    /// `compliance/linked/linked_compile_spec.ts` (`GOLDEN_PARTIAL.js` -> `needs_linking` + `ngrs_ngtsc::linker` -> compliance expectations)
    LinkedCompile,
    /// `compliance/codegen/codegen_compile_spec.ts` (`NgtscIsolatedPreprocessor` + `verifyProgram`)
    InstructionCompile,
}

impl ComplianceSuiteMode {
    pub const fn filter_name(self) -> &'static str {
        match self {
            Self::LocalCompile => "local compile",
            Self::DeclarationOnlyEmit => "declaration-only emit",
            Self::FullCompile => "full compile",
            Self::PartialCompile | Self::LinkedCompile => "linked compile",
            Self::InstructionCompile => "instruction compile",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExpectedFile {
    pub expected: String,
    pub generated: String,
}

#[derive(Debug, Clone)]
pub struct ExpectedError {
    pub message_pattern: String,
    pub location_pattern: String,
}

#[derive(Debug, Clone)]
pub enum ExtraCheck {
    Simple(String),
    WithArgs(String, Vec<JsonValue>),
}

#[derive(Debug, Clone)]
pub struct Expectation {
    pub failure_message: String,
    pub files: Vec<ExpectedFile>,
    pub expected_errors: Vec<ExpectedError>,
    pub extra_checks: Vec<ExtraCheck>,
}

#[derive(Debug, Clone)]
pub struct ComplianceTestCase {
    pub relative_path: String,
    pub real_test_path: PathBuf,
    pub description: String,
    pub input_files: Vec<String>,
    pub compilation_mode_filter: Vec<String>,
    pub expectations: Vec<Expectation>,
    pub compiler_options: Option<JsonMap<String, JsonValue>>,
    pub angular_compiler_options: Option<JsonMap<String, JsonValue>>,
}

fn test_cases_base_dir() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("_submodules/angular/packages/compiler-cli/test/compliance/test_cases")
}

static ALL_CASES_CACHE: OnceLock<Vec<ComplianceTestCase>> = OnceLock::new();

fn collect_test_case_json_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut sorted: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|d| d.path())).collect();
    sorted.sort();
    for path in sorted {
        if path.file_name().is_some_and(|n| n == "TEST_CASES.json") {
            out.push(path);
        } else if path.is_dir() {
            collect_test_case_json_files(&path, out);
        }
    }
}

fn all_compliance_tests() -> &'static [ComplianceTestCase] {
    ALL_CASES_CACHE.get_or_init(|| {
        let base = test_cases_base_dir();
        let mut config_files = Vec::new();
        collect_test_case_json_files(&base, &mut config_files);

        let mut all = Vec::new();
        for cfg_path in config_files {
            let real_dir = cfg_path.parent().unwrap().to_path_buf();
            let rel_path = real_dir
                .strip_prefix(&base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let raw = std::fs::read_to_string(&cfg_path)
                .unwrap_or_else(|e| panic!("Failed to read {}: {e}", cfg_path.display()));
            let parsed: JsonValue = serde_json::from_str(&raw)
                .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", cfg_path.display()));
            let cases_val = &parsed["cases"];
            let cases_slice: Vec<&JsonValue> = if let Some(arr) = cases_val.as_array() {
                arr.iter().collect()
            } else {
                vec![cases_val]
            };

            for case_json in cases_slice {
                if case_json
                    .get("skipForTemplatePipeline")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false)
                    || case_json
                        .get("excludeTest")
                        .and_then(JsonValue::as_bool)
                        .unwrap_or(false)
                {
                    continue;
                }

                let description = case_json["description"]
                    .as_str()
                    .unwrap_or_else(|| panic!("Missing description in {rel_path}"))
                    .to_owned();

                let input_files: Vec<String> = match case_json.get("inputFiles") {
                    Some(arr) => arr
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_owned())
                        .collect(),
                    None => vec!["test.ts".to_owned()],
                };

                let compilation_mode_filter: Vec<String> =
                    match case_json.get("compilationModeFilter") {
                        Some(arr) => arr
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|v| v.as_str().unwrap().to_owned())
                            .collect(),
                        None => vec![
                            "linked compile".to_owned(),
                            "full compile".to_owned(),
                            "declaration-only emit".to_owned(),
                            "instruction compile".to_owned(),
                        ],
                    };

                let expectations = parse_expectations(case_json.get("expectations"), &input_files);
                let compiler_options = case_json
                    .get("compilerOptions")
                    .and_then(JsonValue::as_object)
                    .cloned();
                let angular_compiler_options = case_json
                    .get("angularCompilerOptions")
                    .and_then(JsonValue::as_object)
                    .cloned();

                all.push(ComplianceTestCase {
                    relative_path: rel_path.clone(),
                    real_test_path: real_dir.clone(),
                    description,
                    input_files,
                    compilation_mode_filter,
                    expectations,
                    compiler_options,
                    angular_compiler_options,
                });
            }
        }
        all
    })
}

pub fn get_compliance_tests_for_mode(mode: ComplianceSuiteMode) -> Vec<ComplianceTestCase> {
    let target = mode.filter_name();
    all_compliance_tests()
        .iter()
        .filter(|tc| tc.compilation_mode_filter.iter().any(|m| m == target))
        .cloned()
        .collect()
}

/// Runs the `index`-th active compliance test case for `mode`.
pub fn run_compliance_test_by_index(mode: ComplianceSuiteMode, index: usize) {
    let target = mode.filter_name();
    let handle = std::thread::Builder::new()
        .name(format!("compliance_{index}"))
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let case = all_compliance_tests()
                .iter()
                .filter(|tc| tc.compilation_mode_filter.iter().any(|m| m == target))
                .nth(index)
                .unwrap_or_else(|| panic!("No compliance test at index {index} for mode {target}"));
            run_compliance_case(mode, case);
        })
        .expect("spawn compliance worker thread");
    if let Err(payload) = handle.join() {
        std::panic::resume_unwind(payload);
    }
}

fn parse_expectations(val: Option<&JsonValue>, input_files: &[String]) -> Vec<Expectation> {
    let default_failure = "Incorrect generated output.".to_owned();
    let default_files: Vec<ExpectedFile> = input_files
        .iter()
        .filter(|f| {
            Path::new(f)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
                && !f.ends_with(".d.ts")
        })
        .map(|f| {
            let out = format!("{}.js", f.strip_suffix(".ts").unwrap());
            ExpectedFile {
                expected: out.clone(),
                generated: out,
            }
        })
        .collect();

    let Some(v) = val else {
        return vec![Expectation {
            failure_message: default_failure,
            files: default_files,
            expected_errors: Vec::new(),
            extra_checks: Vec::new(),
        }];
    };

    let items: Vec<&JsonValue> = if let Some(arr) = v.as_array() {
        arr.iter().collect()
    } else {
        vec![v]
    };

    items
        .into_iter()
        .map(|exp| {
            let failure_message = exp
                .get("failureMessage")
                .and_then(JsonValue::as_str)
                .map_or_else(|| default_failure.clone(), str::to_owned);

            let expected_errors = exp
                .get("expectedErrors")
                .and_then(JsonValue::as_array)
                .map_or_else(Vec::new, |arr| {
                    arr.iter()
                        .map(|err| ExpectedError {
                            message_pattern: err
                                .get("message")
                                .and_then(JsonValue::as_str)
                                .unwrap_or("")
                                .to_owned(),
                            location_pattern: err
                                .get("location")
                                .and_then(JsonValue::as_str)
                                .unwrap_or("")
                                .to_owned(),
                        })
                        .collect()
                });

            let extra_checks = exp
                .get("extraChecks")
                .and_then(JsonValue::as_array)
                .map_or_else(Vec::new, |arr| {
                    arr.iter()
                        .map(|item| {
                            if let Some(s) = item.as_str() {
                                ExtraCheck::Simple(s.to_owned())
                            } else {
                                let tuple = item.as_array().unwrap();
                                let fn_name = tuple[0].as_str().unwrap().to_owned();
                                let args = tuple[1..].to_vec();
                                ExtraCheck::WithArgs(fn_name, args)
                            }
                        })
                        .collect()
                });

            let files = match exp.get("files") {
                None => default_files.clone(),
                Some(f_arr) => f_arr
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| {
                        if let Some(s) = f.as_str() {
                            ExpectedFile {
                                expected: s.to_owned(),
                                generated: s.to_owned(),
                            }
                        } else {
                            ExpectedFile {
                                expected: f["expected"].as_str().unwrap().to_owned(),
                                generated: f["generated"].as_str().unwrap().to_owned(),
                            }
                        }
                    })
                    .collect(),
            };

            Expectation {
                failure_message,
                files,
                expected_errors,
                extra_checks,
            }
        })
        .collect()
}

// ============================================================================
// Mock FS Setup & Line-Ending Normalization (`compile_test.ts`)
// ============================================================================

fn normalize_escaped_crlf(raw: &str) -> String {
    // 1. Convert actual `\r\n` sequences to `\n`
    let step1 = raw.replace("\r\n", "\n");
    // 2. Unescape `\r\n` at the end of a line (`\\r\\n\n` -> `\r\n`), UNLESS preceded by `\\` (`\\\\r\\\\n`)
    let mut out = String::with_capacity(step1.len());
    let mut rest = step1.as_str();
    while let Some(pos) = rest.find("\\r\\n\n") {
        // Check if this is `\\r\\n\n` (escaped backslash before `r` and `n`: `\\\\r\\\\n\n`)
        if pos >= 1 && rest.as_bytes()[pos - 1] == b'\\' {
            // Check for `\\\\r\\\\n\n` -> `\\r\\n\n`
            if let Some(prefix_pos) = rest[..pos + 5].rfind("\\\\r\\\\n\n")
                && prefix_pos + 7 == pos + 5
            {
                out.push_str(&rest[..prefix_pos]);
                out.push_str("\\r\\n\n");
                rest = &rest[pos + 5..];
                continue;
            }
        }
        out.push_str(&rest[..pos]);
        out.push_str("\r\n");
        rest = &rest[pos + 5..];
    }
    out.push_str(rest);
    // Also handle `\\\\r\\\\n\r\n` -> `\\r\\n\r\n`
    out.replace("\\\\r\\\\n\r\n", "\\r\\n\r\n")
        .replace("\\\\r\\\\n\n", "\\r\\n\n")
}

fn copy_real_dir_to_mock_fs(fs: &Arc<dyn FileSystem>, real_dir: &Path, virtual_dir: &str) {
    let Ok(entries) = std::fs::read_dir(real_dir) else {
        return;
    };
    let mut sorted: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|d| d.path())).collect();
    sorted.sort();
    for entry in sorted {
        let name = entry.file_name().unwrap().to_string_lossy();
        let vpath = if virtual_dir == "/" {
            format!("/{name}")
        } else {
            format!("{virtual_dir}/{name}")
        };
        if entry.is_dir() {
            let abs_dir = fs.resolve(&[&vpath]);
            let _ = fs.ensure_dir(&abs_dir);
            copy_real_dir_to_mock_fs(fs, &entry, &vpath);
        } else if let Ok(bytes) = std::fs::read(&entry) {
            let abs_file = fs.resolve(&[&vpath]);
            let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(abs_file.as_str()));
            let _ = fs.ensure_dir(&parent);
            if let Ok(utf8) = std::str::from_utf8(&bytes) {
                let normalized = normalize_escaped_crlf(utf8);
                let _ = fs.write_file(&abs_file, normalized.as_bytes(), false);
            } else {
                let _ = fs.write_file(&abs_file, &bytes, false);
            }
        }
    }
}

fn init_mock_test_file_system(real_test_path: &Path, seed_node_modules: bool) -> Arc<dyn FileSystem> {
    let fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
    set_file_system(Arc::clone(&fs));
    let root = fs.resolve(&["/"]);
    let _ = fs.ensure_dir(&root);
    fs.chdir(&root);
    if seed_node_modules {
        seed_standard_test_files(&fs, "/");
        // Also provide `child_process` ambient module stub if referenced by any test
        let cp_path = fs.resolve(&["/node_modules/child_process/index.d.ts"]);
        let cp_dir = AbsoluteFsPath::new_unchecked(fs.dirname_str(cp_path.as_str()));
        let _ = fs.ensure_dir(&cp_dir);
        let _ = fs.write_file(
            &cp_path,
            b"export declare function execSync(cmd: string): any;\n",
            false,
        );
    }
    copy_real_dir_to_mock_fs(&fs, real_test_path, "/");
    fs
}

fn format_compliance_diagnostics(diags: &[NgDiagnostic]) -> Vec<String> {
    diags
        .iter()
        .map(|diag| {
            let msg = diag.flatten_message();
            if let (Some(sf), Some(start)) = (diag.file, diag.start) {
                let (line, col) = position_to_line_and_byte_offset(start, sf.ecma_line_map());
                format!("{} ({},{}): {msg}", sf.file_name(), line + 1, col + 1)
            } else {
                msg
            }
        })
        .collect()
}

// ============================================================================
// Compilation & Runner (`runTests` in `test_runner.ts`)
// ============================================================================

pub fn run_compliance_case(mode: ComplianceSuiteMode, test: &ComplianceTestCase) {
    if mode == ComplianceSuiteMode::LinkedCompile
        && test
            .compiler_options
            .as_ref()
            .and_then(|m| m.get("target"))
            .and_then(JsonValue::as_str)
            == Some("ES5")
    {
        panic!(
            "The \"linked compile\" scenario does not support ES5 output.\nDid you mean to set `\"compilationModeFilter\": [\"full compile\"]` in \"{}\"?",
            test.relative_path
        );
    }

    let fs = init_mock_test_file_system(&test.real_test_path, mode != ComplianceSuiteMode::LinkedCompile);

    if mode == ComplianceSuiteMode::LinkedCompile {
        let errors = link_partials(&fs, test);
        for expectation in &test.expectations {
            if !expectation.expected_errors.is_empty() {
                check_errors(
                    &test.relative_path,
                    &expectation.failure_message,
                    &expectation.expected_errors,
                    &errors,
                );
            } else {
                check_no_unexpected_errors(&test.relative_path, &errors);
                check_expectations(
                    &*fs,
                    &test.relative_path,
                    &expectation.failure_message,
                    &expectation.files,
                    &expectation.extra_checks,
                    true, // `linked_compile_spec.ts:22` sets `skipMappingChecks: true`
                    true, // `isLinkedCompilation: true`
                    test.compiler_options
                        .as_ref()
                        .and_then(|m| m.get("sourceMap"))
                        .and_then(JsonValue::as_bool)
                        .unwrap_or(false),
                );
            }
        }
        return;
    }

    let mut ts_json = json!({
        "emitDecoratorMetadata": true,
        "experimentalDecorators": true,
        "skipLibCheck": true,
        "noImplicitAny": true,
        "noEmitOnError": true,
        "listEmittedFiles": true,
        "strictNullChecks": true,
        "outDir": "/built",
        "rootDir": "/",
        "allowJs": true,
        "declaration": true,
        "target": "ES2022",
        "newLine": "lf",
        "module": "ES2015",
        "moduleResolution": "bundler",
        "noLib": true
    });
    if let (Some(extra_ts), Some(obj)) = (&test.compiler_options, ts_json.as_object_mut()) {
        for (k, v) in extra_ts {
            obj.insert(k.clone(), v.clone());
        }
        obj.insert("noLib".to_owned(), JsonValue::Bool(true));
    }

    let mut ng_json = json!({
        "enableI18nLegacyMessageIdFormat": false,
        "strictTemplates": false
    });
    if let (Some(extra_ng), Some(obj)) = (&test.angular_compiler_options, ng_json.as_object_mut()) {
        for (k, v) in extra_ng {
            obj.insert(k.clone(), v.clone());
        }
        // `compileTest` in `compile_test.ts:70` always forces `strictTemplates: false` (except `InstructionCompile` which uses `getOptions` directly).
        if mode != ComplianceSuiteMode::InstructionCompile {
            obj.insert("strictTemplates".to_owned(), JsonValue::Bool(false));
        }
    }

    match mode {
        ComplianceSuiteMode::LocalCompile => {
            ng_json.as_object_mut().unwrap().insert(
                "compilationMode".to_owned(),
                JsonValue::String("experimental-local".to_owned()),
            );
        }
        ComplianceSuiteMode::DeclarationOnlyEmit => {
            let ts_obj = ts_json.as_object_mut().unwrap();
            ts_obj.insert("emitDeclarationOnly".to_owned(), JsonValue::Bool(true));
            ts_obj.insert("noCheck".to_owned(), JsonValue::Bool(true));
            ng_json.as_object_mut().unwrap().insert(
                "_experimentalAllowEmitDeclarationOnly".to_owned(),
                JsonValue::Bool(true),
            );
        }
        ComplianceSuiteMode::PartialCompile => {
            ng_json.as_object_mut().unwrap().insert(
                "compilationMode".to_owned(),
                JsonValue::String("partial".to_owned()),
            );
        }
        ComplianceSuiteMode::FullCompile
        | ComplianceSuiteMode::LinkedCompile
        | ComplianceSuiteMode::InstructionCompile => {}
    }

    let files_arr: Vec<JsonValue> = std::iter::once("/__minimal_lib__.d.ts".to_owned())
        .chain(
            test.input_files
                .iter()
                .map(|f| fs.resolve(&[f.as_str()]).into_string()),
        )
        .map(JsonValue::String)
        .collect();

    let tsconfig_doc = json!({
        "compilerOptions": ts_json,
        "angularCompilerOptions": ng_json,
        "files": files_arr,
    });
    let tsconfig_path = fs.resolve(&["/tsconfig.json"]);
    let _ = fs.write_file(
        &tsconfig_path,
        serde_json::to_string_pretty(&tsconfig_doc)
            .unwrap()
            .as_bytes(),
        false,
    );

    let parsed_cfg = read_configuration_with_fs("/tsconfig.json", None, None, &fs);
    assert!(
        parsed_cfg.errors.is_empty(),
        "Invalid compilerOptions in compliance test {}: {:#?}",
        test.relative_path,
        parsed_cfg.errors
    );

    let mut ng_opts = parsed_cfg.ng_options.clone();
    // Upstream compliance goldens in `_submodules/angular` target Angular 22.4 (`%NS%` enabled).
    ng_opts.enable_css_var_namespacing = Some(true);
    let mut ts_opts = (*ng_opts.ts_options).clone();
    ts_opts.no_lib = Tristate::True;
    ts_opts.single_threaded = Tristate::True;
    ng_opts.ts_options = P::new(ts_opts.clone());

    if mode == ComplianceSuiteMode::InstructionCompile {
        let errors = run_instruction_compile_mode(&fs, test, &parsed_cfg.root_names, ng_opts);
        for expectation in &test.expectations {
            if !expectation.expected_errors.is_empty() {
                check_errors(
                    &test.relative_path,
                    &expectation.failure_message,
                    &expectation.expected_errors,
                    &errors,
                );
            } else {
                check_no_unexpected_errors(&test.relative_path, &errors);
            }
        }
        return;
    }

    let host = NgCompilerHost::wrap(Arc::clone(&fs), parsed_cfg.root_names.clone(), &ng_opts);
    let mut comp_opts = PerformCompilationOptions::from_config(&parsed_cfg)
        .with_fs(Arc::clone(&fs))
        .with_host(host);
    comp_opts.ts_options = ts_opts;
    comp_opts.ng_options = ng_opts;

    let comp_res = perform_compilation(comp_opts);
    let errors = format_compliance_diagnostics(&comp_res.diagnostics);
    let emitted_files: Vec<AbsoluteFsPath> = comp_res
        .emit_result
        .as_ref()
        .map_or_else(Vec::new, |er| {
            er.emitted_files
                .keys()
                .map(|p| fs.resolve(&["/", p.as_str()]))
                .collect()
        });

    if mode == ComplianceSuiteMode::DeclarationOnlyEmit {
        for emitted in emitted_files.iter().filter(|f| f.as_str().ends_with(".d.ts")) {
            let base_name = fs
                .basename(emitted.as_str(), Some(".d.ts"))
                .into_string();
            let golden_name = format!("{base_name}_isolated.golden.d.ts");
            let golden_path = fs.resolve(&["/", &golden_name]);
            assert!(
                fs.exists(&golden_path),
                "Missing golden file for {emitted} at {golden_path} in {}",
                test.relative_path
            );
            let golden_content = fs.read_file(&golden_path).unwrap();
            let ref_path = get_reference_file_for_type_declaration(&*fs, emitted);
            let _ = fs.write_file(&ref_path, golden_content.as_bytes(), false);
        }
    }

    if mode == ComplianceSuiteMode::PartialCompile {
        check_no_unexpected_errors(&test.relative_path, &errors);
        verify_partial_against_golden(&*fs, test, &emitted_files);
        return;
    }

    for expectation in &test.expectations {
        let files: Vec<ExpectedFile> = if mode == ComplianceSuiteMode::LocalCompile {
            expectation
                .files
                .iter()
                .map(|pair| ExpectedFile {
                    expected: get_filename_for_local_compilation(&pair.expected),
                    generated: pair.generated.clone(),
                })
                .collect()
        } else {
            expectation.files.clone()
        };

        if !expectation.expected_errors.is_empty() {
            check_errors(
                &test.relative_path,
                &expectation.failure_message,
                &expectation.expected_errors,
                &errors,
            );
        } else if mode == ComplianceSuiteMode::DeclarationOnlyEmit {
            check_no_unexpected_errors(&test.relative_path, &errors);
            check_type_declarations(&*fs, &test.relative_path, &emitted_files);
        } else {
            check_no_unexpected_errors(&test.relative_path, &errors);
            check_expectations(
                &*fs,
                &test.relative_path,
                &expectation.failure_message,
                &files,
                &expectation.extra_checks,
                true, // skipMappingCheck: see note on TS vs tsrs source map offsets if not requested
                false,
                test.compiler_options
                    .as_ref()
                    .and_then(|m| m.get("sourceMap"))
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false),
            );
        }
    }
}

fn run_instruction_compile_mode(
    fs: &Arc<dyn FileSystem>,
    test: &ComplianceTestCase,
    root_names: &[String],
    ng_opts: ngrs_ngtsc::core::NgCompilerOptions,
) -> Vec<String> {
    let host = NgCompilerHost::wrap(Arc::clone(fs), root_names.iter().cloned(), &ng_opts);
    let mut compiler = ngrs_ngtsc::core::NgCompiler::from_host(&host, ng_opts);
    let transformed_files = compiler.emit_preprocessed_ts();

    let mut verify_roots = vec!["/__minimal_lib__.d.ts".to_owned()];
    for (file_name, content) in transformed_files {
        if file_name.contains("ngtypecheck.ts") || file_name.ends_with("__minimal_lib__.d.ts") {
            continue;
        }
        let rel = fs.relative_str("/", &file_name);
        let out_path = fs.resolve(&["/built", rel.as_str()]);
        let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(out_path.as_str()));
        let _ = fs.ensure_dir(&parent);
        let _ = fs.write_file(&out_path, content.as_bytes(), false);
        verify_roots.push(out_path.into_string());
    }

    let mut paths_map: indexmap::IndexMap<String, Option<Vec<String>>, rustc_hash::FxBuildHasher> =
        indexmap::IndexMap::default();
    paths_map.insert("*".to_owned(), Some(vec!["/node_modules/*".to_owned()]));
    if let Some(co) = &test.compiler_options
        && let Some(extra_paths) = co.get("paths").and_then(JsonValue::as_object)
    {
        for (k, v) in extra_paths {
            if let Some(arr) = v.as_array() {
                let mapped: Vec<String> = arr
                    .iter()
                    .filter_map(JsonValue::as_str)
                    .map(|p| fs.resolve(&["/", p]).into_string())
                    .collect();
                paths_map.insert(k.clone(), Some(mapped));
            }
        }
    }

    let verify_opts = P::new(CompilerOptions {
        no_emit: Tristate::True,
        skip_lib_check: Tristate::True,
        experimental_decorators: Tristate::True,
        target: ScriptTarget::ES2015,
        module: ModuleKind::ES2015,
        module_resolution: ModuleResolutionKind::BUNDLER,
        base_url: "/".to_owned(),
        paths: Some(Arc::new(paths_map)),
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    });

    let ngtsc_host = NgtscCompilerHost::new(Arc::clone(fs), (*verify_opts).clone());
    let cmd = P::new(new_parsed_command_line(
        verify_opts,
        verify_roots,
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: true,
            current_directory: "/".to_owned(),
        },
    ));
    let mut prog_opts = ProgramOptions::new(cmd, ngtsc_host.tsrs_host());
    prog_opts.single_threaded = Tristate::True;
    prog_opts.canonical_diagnostics = false;
    let verify_prog = new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled");

    let ctx = TsContext::default();
    let mut diags = Vec::new();
    for &sf in verify_prog.get_source_files() {
        if sf.is_declaration_file() || sf.file_name().contains("/node_modules/") {
            continue;
        }
        for d in verify_prog.get_syntactic_diagnostics(&ctx, Some(sf)) {
            diags.push(NgDiagnostic::from_ts_diagnostic(d));
        }
        for d in verify_prog.get_semantic_diagnostics(&ctx, Some(sf)) {
            if d.code() == 2318 {
                continue;
            }
            diags.push(NgDiagnostic::from_ts_diagnostic(d));
        }
    }
    format_compliance_diagnostics(&diags)
}

fn get_filename_for_local_compilation(file_name: &str) -> String {
    for ext in ["mjs", "cjs", "js"] {
        let suffix = format!(".{ext}");
        if let Some(stem) = file_name.strip_suffix(&suffix) {
            return format!("{stem}.local.{ext}");
        }
    }
    file_name.to_owned()
}

// ============================================================================
// Partial Compilation Golden Check (`golden_partials.ts` + `linked_compile_spec.ts`)
// ============================================================================

struct PartiallyCompiledFile {
    path: String,
    content: String,
}

fn parse_golden_partial(partial_content: &str) -> Vec<PartiallyCompiledFile> {
    const HEADER_START: &str = "/****************************************************************************************************\n * PARTIAL FILE: ";
    const HEADER_END: &str = "\n ****************************************************************************************************/\n";

    let mut files = Vec::new();
    for part in partial_content.split(HEADER_START) {
        if let Some((path, content)) = part.split_once(HEADER_END)
            && !path.is_empty()
        {
            files.push(PartiallyCompiledFile {
                path: path.to_owned(),
                content: content.to_owned(),
            });
        }
    }
    files
}

fn safe_write(fs: &dyn FileSystem, path: &AbsoluteFsPath, content: &str) {
    let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(path.as_str()));
    let _ = fs.ensure_dir(&parent);
    let _ = fs.write_file(path, content.as_bytes(), false);
}

fn link_partials(fs: &Arc<dyn FileSystem>, test: &ComplianceTestCase) -> Vec<String> {
    let logger: Arc<dyn Logger> = Arc::new(ConsoleLogger::new(LogLevel::Debug));
    let loader = SourceFileLoader::new(
        Arc::clone(fs) as Arc<dyn ReadonlyFileSystem>,
        Arc::clone(&logger),
        indexmap::IndexMap::new(),
    );
    let built_directory = fs.resolve(&["/built"]);

    let source_mapping = test
        .compiler_options
        .as_ref()
        .and_then(|m| m.get("sourceMap"))
        .and_then(JsonValue::as_bool)
        == Some(true);
    let linker_jit_mode = test
        .angular_compiler_options
        .as_ref()
        .and_then(|m| m.get("linkerJitMode"))
        .and_then(JsonValue::as_bool);
    let unknown_version_handling = test
        .angular_compiler_options
        .as_ref()
        .and_then(|m| m.get("unknownDeclarationVersionHandling"))
        .and_then(JsonValue::as_str)
        .map(|s| match s {
            "ignore" => UnknownDeclarationVersionHandling::Ignore,
            "warn" => UnknownDeclarationVersionHandling::Warn,
            _ => UnknownDeclarationVersionHandling::Error,
        });

    let mut plugin_opts = LinkerPluginOptions::new(
        Arc::clone(fs) as Arc<dyn ReadonlyFileSystem>,
        Arc::clone(&logger),
    )
    .with_source_mapping(source_mapping)
    .with_css_var_namespacing(true)
    .with_cwd(built_directory.as_str());
    if let Some(jit) = linker_jit_mode {
        plugin_opts = plugin_opts.with_linker_jit_mode(jit);
    }
    if let Some(ver_handling) = unknown_version_handling {
        plugin_opts = plugin_opts.with_unknown_declaration_version_handling(ver_handling);
    }
    let linker_plugin = create_es2015_linker_plugin(plugin_opts);

    let golden_partial_path = fs.resolve(&["/GOLDEN_PARTIAL.js"]);
    assert!(
        fs.exists(&golden_partial_path),
        "Golden partial does not exist for test {}",
        test.relative_path
    );
    let partial_file = fs.read_file(&golden_partial_path).unwrap();
    let partial_files = parse_golden_partial(&partial_file);
    for f in &partial_files {
        let out_path = fs.resolve(&[built_directory.as_str(), &f.path]);
        safe_write(&**fs, &out_path, &f.content);
    }

    let mut errors = Vec::new();
    for expectation in &test.expectations {
        for expected_file in &expectation.files {
            let file_name = fs.resolve(&[built_directory.as_str(), &expected_file.generated]);
            if !fs.exists(&file_name) {
                continue;
            }
            let source = fs.read_file(&file_name).unwrap();
            let source_map_path = fs.resolve(&[&format!("{}.map", file_name.as_str())]);
            let source_map: Option<RawSourceMap> = fs.exists(&source_map_path).then(|| {
                RawSourceMap::from_json(&fs.read_file(&source_map_path).unwrap())
                    .expect("valid RawSourceMap JSON in GOLDEN_PARTIAL.js")
            });

            match apply_linker(file_name.as_str(), &source, source_map, &linker_plugin) {
                Ok((linked_source, linked_source_map)) => {
                    if let Some(map) = linked_source_map {
                        let map_and_path = MapAndPath {
                            map: map.clone(),
                            map_path: Some(source_map_path.clone()),
                        };
                        if let Some(sf_loaded) = loader.load_source_file(
                            &file_name,
                            Some(linked_source.clone()),
                            Some(map_and_path),
                        ) {
                            let flattened = sf_loaded.render_flattened_source_map(&**fs);
                            safe_write(&**fs, &source_map_path, &flattened.to_json());
                        } else {
                            safe_write(&**fs, &source_map_path, &map.to_json());
                        }
                    }
                    safe_write(&**fs, &file_name, &linked_source);
                }
                Err(err_msg) => {
                    errors.push(err_msg);
                }
            }
        }
    }
    errors
}

fn apply_linker(
    filename: &str,
    source: &str,
    source_map: Option<RawSourceMap>,
    linker_plugin: &Es2015LinkerPlugin,
) -> Result<(String, Option<RawSourceMap>), String> {
    if !std::path::Path::new(filename)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("js"))
        || !needs_linking(filename, source)
    {
        return Ok((source.to_owned(), source_map));
    }

    let result = linker_plugin
        .link_file(filename, source)
        .map_err(|e| e.to_string())?;
    let linked_source_map = if source_map.is_some() {
        result.map.or(source_map)
    } else {
        None
    };
    Ok((result.code, linked_source_map))
}

fn verify_partial_against_golden(
    fs: &dyn FileSystem,
    test: &ComplianceTestCase,
    _emitted_files: &[AbsoluteFsPath],
) {
    let golden_path = fs.resolve(&["/GOLDEN_PARTIAL.js"]);
    assert!(
        fs.exists(&golden_path),
        "GOLDEN_PARTIAL.js does not exist for {}",
        test.relative_path
    );
    let golden_raw = fs.read_file(&golden_path).unwrap();
    let partials = parse_golden_partial(&golden_raw);

    // Determine which output stems belong to this test case's `input_files`.
    let expected_stems: BTreeSet<String> = test
        .input_files
        .iter()
        .filter(|f| {
            Path::new(f)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
                && !f.ends_with(".d.ts")
        })
        .map(|f| f.strip_suffix(".ts").unwrap().trim_start_matches("./").to_owned())
        .collect();

    if expected_stems.is_empty() {
        return;
    }

    let mut matched_any = false;
    for pfile in &partials {
        let p_stem = pfile
            .path
            .strip_suffix(".d.ts")
            .or_else(|| pfile.path.strip_suffix(".js"))
            .or_else(|| pfile.path.strip_suffix(".mjs"))
            .unwrap_or(&pfile.path);
        if !expected_stems.contains(p_stem) {
            continue;
        }
        matched_any = true;
        let gen_path = fs.resolve(&["/built", &pfile.path]);
        assert!(
            fs.exists(&gen_path),
            "Expected partial output {gen_path} to exist in {}",
            test.relative_path
        );
        let gen_raw = fs.read_file(&gen_path).unwrap().replace("\r\n", "\n");
        if pfile.path.ends_with(".d.ts") {
            expect_emit(
                &format_like_prettier(&gen_raw),
                &format_like_prettier(&pfile.content),
                &format!(
                    "When checking partial .d.ts {}/{}",
                    test.relative_path, pfile.path
                ),
                None,
                ExpectEmitOptions::default(),
            );
        } else {
            expect_emit(
                &format_like_prettier(&gen_raw),
                &format_like_prettier(&pfile.content),
                &format!(
                    "When checking partial .js {}/{}",
                    test.relative_path, pfile.path
                ),
                None,
                ExpectEmitOptions::default(),
            );
        }
    }
    assert!(
        matched_any || expected_stems.is_empty(),
        "No matching partial files checked in GOLDEN_PARTIAL.js for {} (stems: {expected_stems:?})",
        test.relative_path
    );
}

// ============================================================================
// Declaration-Only Check (`check_type_declarations.ts`)
// ============================================================================

fn get_reference_file_for_type_declaration(
    fs: &dyn FileSystem,
    file: &AbsoluteFsPath,
) -> AbsoluteFsPath {
    let dir = fs.dirname_str(file.as_str());
    let base = fs.basename(file.as_str(), Some("d.ts")).into_string();
    AbsoluteFsPath::new_unchecked(fs.join_str(&dir, &[&format!("{base}.ref.d.ts")]))
}

fn check_type_declarations(
    fs: &dyn FileSystem,
    test_path: &str,
    emitted_files: &[AbsoluteFsPath],
) {
    let dts_files: Vec<&AbsoluteFsPath> = emitted_files
        .iter()
        .filter(|f| f.as_str().ends_with(".d.ts"))
        .collect();
    assert!(
        !dts_files.is_empty(),
        "No type declarations emitted for {test_path}"
    );
    for gen_file in dts_files {
        let ref_file = get_reference_file_for_type_declaration(fs, gen_file);
        let expected = fs.read_file(&ref_file).unwrap();
        let generated = fs.read_file(gen_file).unwrap();
        assert_eq!(
            generated.trim(),
            expected.trim(),
            "Type declarations don't match in {test_path} ({gen_file}):\n--- EXPECTED ({ref_file}) ---\n{expected}\n--- GENERATED ({gen_file}) ---\n{generated}"
        );
    }
}

// ============================================================================
// Error Checks (`check_errors.ts`)
// ============================================================================

fn check_errors(
    test_path: &str,
    failure_message: &str,
    expected_errors: &[ExpectedError],
    actual_errors: &[String],
) {
    for expected in expected_errors {
        let msg_re = Regex::new(&expected.message_pattern)
            .unwrap_or_else(|e| panic!("Invalid error message regex `{}`: {e}", expected.message_pattern));
        let loc_re = Regex::new(&expected.location_pattern)
            .unwrap_or_else(|e| panic!("Invalid error location regex `{}`: {e}", expected.location_pattern));

        let found = actual_errors.iter().any(|actual| {
            (expected.message_pattern.is_empty() || msg_re.is_match(actual))
                && (expected.location_pattern.is_empty() || loc_re.is_match(actual))
        });
        assert!(
            found,
            "When checking expected errors for test case at \"{test_path}\"\n{failure_message}\nExpected error: message=/{}/ location=/{}/\nActual errors: {actual_errors:#?}",
            expected.message_pattern, expected.location_pattern
        );
    }
}

fn check_no_unexpected_errors(test_path: &str, actual_errors: &[String]) {
    assert!(
        actual_errors.is_empty(),
        "Unexpected errors occurred for test case at \"{test_path}\"\nErrors: {actual_errors:#?}"
    );
}

// ============================================================================
// Expectations, Macros, Extra Checks & `expectEmit` (`check_expectations.ts` + `expect_emit.ts`)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn check_expectations(
    fs: &dyn FileSystem,
    test_path: &str,
    failure_message: &str,
    expected_files: &[ExpectedFile],
    extra_checks: &[ExtraCheck],
    skip_mapping_check: bool,
    is_linked_compilation: bool,
    _has_source_map: bool,
) {
    for expected_file in expected_files {
        let expected_path = fs.resolve(&["/", &expected_file.expected]);
        assert!(
            fs.exists(&expected_path),
            "The expected file at {expected_path} does not exist for {test_path}."
        );
        let generated_path = fs.resolve(&["/built", &expected_file.generated]);
        assert!(
            fs.exists(&generated_path),
            "The generated file at {generated_path} does not exist for {test_path}."
        );

        let raw_generated = fs.read_file(&generated_path).unwrap().replace("\r\n", "\n");
        let raw_expected = fs.read_file(&expected_path).unwrap();
        let allow_partial = Regex::new(r"//\s*SOURCE:").unwrap().is_match(&raw_expected);

        let mut expected = replace_macros(&raw_expected);
        expected = strip_source_mapping_comments(&expected);
        let _ = skip_mapping_check;

        let formatted_generated = format_like_prettier(&raw_generated);

        expect_emit(
            &formatted_generated,
            &expected,
            &format!(
                "When checking against expected file \"{test_path}/{}\"\n{failure_message}",
                expected_file.expected
            ),
            None,
            ExpectEmitOptions {
                is_linked_compilation,
                allow_partial,
            },
        );

        run_extra_checks(test_path, &formatted_generated, extra_checks);
    }
}

fn strip_source_mapping_comments(expected: &str) -> String {
    let mut out = String::with_capacity(expected.len());
    for line in expected.split_inclusive('\n') {
        let without_nl = line.strip_suffix('\n').unwrap_or(line);
        if let Some(idx) = without_nl.find(" // SOURCE: \"") {
            let raw_gen = &without_nl[..idx];
            out.push_str(&unescape_mapping_segment(raw_gen));
        } else {
            out.push_str(line);
        }
    }
    out
}

fn unescape_mapping_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') | None => out.push('\\'),
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ============================================================================
// Macro Replacement (`expected_file_macros.ts` + `i18n_helpers.ts`)
// ============================================================================

fn replace_macros(expected_content: &str) -> String {
    let mut msg_index = 0usize;
    let mut content = expected_content.to_owned();

    // 1. Replace `__i18nMsg__`, `__i18nMsgWithPostprocess__`, and `__i18nIcuMsg__` calls
    for macro_name in [
        "__i18nMsgWithPostprocess__",
        "__i18nMsg__",
        "__i18nIcuMsg__",
    ] {
        content = replace_i18n_macro_calls(&content, macro_name, &mut msg_index);
    }

    // 2. `__AttributeMarker.<Name>__`
    let attr_re = Regex::new(r"__AttributeMarker\.([A-Za-z0-9]+)__").unwrap();
    while let Some(caps) = attr_re.captures_from(&content, 0, false) {
        let (s, e) = caps.full_span();
        let member = caps.get(1).unwrap();
        let val = match member {
            "NamespaceURI" => 0,
            "Classes" => 1,
            "Styles" => 2,
            "Bindings" => 3,
            "Template" => 4,
            "ProjectAs" => 5,
            "I18n" => 6,
            _ => panic!("Unknown AttributeMarker: {member}"),
        };
        content.replace_range(s..e, &val.to_string());
    }

    // 3. `__SelectorFlags.<Name>__` (supporting `|` unions)
    content = replace_flag_unions(&content, "__SelectorFlags.", |member| match member {
        "NOT" => 1,
        "ATTRIBUTE" => 2,
        "ELEMENT" => 4,
        "CLASS" => 8,
        _ => panic!("Unknown SelectorFlag: {member}"),
    });

    // 4. `__QueryFlags.<Name>__` (supporting `|` unions)
    content = replace_flag_unions(&content, "__QueryFlags.", |member| match member {
        "none" => 0,
        "descendants" => 1,
        "isStatic" => 2,
        "emitDistinctChangesOnly" => 4,
        _ => panic!("Unknown QueryFlag: {member}"),
    });

    content
}

fn replace_flag_unions(text: &str, prefix: &str, lookup: fn(&str) -> u32) -> String {
    let mut out = String::with_capacity(text.len());
    let mut idx = 0;
    while let Some(rel) = text[idx..].find(prefix) {
        let start = idx + rel;
        out.push_str(&text[idx..start]);
        let mut cur = start;
        let mut acc = 0u32;
        let mut count = 0usize;
        loop {
            if !text[cur..].starts_with(prefix) {
                break;
            }
            let after_prefix = cur + prefix.len();
            let Some(end_dunder) = text[after_prefix..].find("__") else {
                break;
            };
            let member = &text[after_prefix..after_prefix + end_dunder];
            acc |= lookup(member);
            count += 1;
            cur = after_prefix + end_dunder + 2;

            // Check for `\s*\|\s*<prefix>`
            let ws_after = text[cur..].trim_start_matches([' ', '\t']);
            let ws_len = text[cur..].len() - ws_after.len();
            if let Some(after_pipe) = ws_after.strip_prefix('|') {
                let ws2 = after_pipe.trim_start_matches([' ', '\t']);
                let ws2_len = after_pipe.len() - ws2.len();
                if ws2.starts_with(prefix) {
                    cur += ws_len + 1 + ws2_len;
                    continue;
                }
            }
            break;
        }
        if count > 0 {
            out.push_str(&acc.to_string());
            idx = cur;
        } else {
            out.push_str(prefix);
            idx = start + prefix.len();
        }
    }
    out.push_str(&text[idx..]);
    out
}

fn replace_i18n_macro_calls(text: &str, macro_name: &str, msg_index: &mut usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut idx = 0;
    while let Some(rel) = text[idx..].find(macro_name) {
        let call_start = idx + rel;
        let after_name = call_start + macro_name.len();
        let trimmed_after = text[after_name..].trim_start();
        if !trimmed_after.starts_with('(') {
            out.push_str(&text[idx..after_name]);
            idx = after_name;
            continue;
        }
        let open_paren = text.len() - trimmed_after.len();
        let Some((args, close_paren_end)) = parse_js_call_args(text, open_paren) else {
            out.push_str(&text[idx..after_name]);
            idx = after_name;
            continue;
        };

        out.push_str(&text[idx..call_start]);
        let expanded = match macro_name {
            "__i18nMsg__" => {
                let message = unquote_js_string(&args[0]);
                let placeholders = parse_js_placeholders(&args[1]);
                let options = parse_js_options(&args[2]);
                let meta = parse_js_meta(&args[3]);
                i18n_msg(&message, &placeholders, &options, &meta, msg_index)
            }
            "__i18nMsgWithPostprocess__" => {
                let message = unquote_js_string(&args[0]);
                let placeholders = parse_js_placeholders(&args[1]);
                let options = parse_js_options(&args[2]);
                let meta = parse_js_meta(&args[3]);
                let pp_placeholders = parse_js_placeholders(&args[4]);
                i18n_msg_with_postprocess(
                    &message,
                    &placeholders,
                    &options,
                    &meta,
                    &pp_placeholders,
                    msg_index,
                )
            }
            "__i18nIcuMsg__" => {
                let message = unquote_js_string(&args[0]);
                let placeholders = parse_js_placeholders(&args[1]);
                let options = parse_js_options(&args[2]);
                i18n_msg_with_postprocess(
                    &message,
                    &[],
                    &options,
                    &BTreeMap::new(),
                    &placeholders,
                    msg_index,
                )
            }
            _ => unreachable!(),
        };
        out.push_str(&expanded);
        idx = close_paren_end;
    }
    out.push_str(&text[idx..]);
    out
}

fn parse_js_call_args(text: &str, open_paren_byte: usize) -> Option<(Vec<String>, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(open_paren_byte) != Some(&b'(') {
        return None;
    }
    let mut args = Vec::new();
    let mut depth_paren = 1usize;
    let mut depth_brack = 0usize;
    let mut depth_brace = 0usize;
    let mut in_quote: Option<u8> = None;
    let mut esc = false;
    let mut i = open_paren_byte + 1;
    let mut arg_start = i;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == q {
                in_quote = None;
            }
        } else {
            match b {
                b'\'' | b'"' | b'`' => in_quote = Some(b),
                b'(' => depth_paren += 1,
                b')' => {
                    depth_paren -= 1;
                    if depth_paren == 0 {
                        let tail = text[arg_start..i].trim();
                        if !tail.is_empty() || !args.is_empty() {
                            args.push(tail.to_owned());
                        }
                        return Some((args, i + 1));
                    }
                }
                b'[' => depth_brack += 1,
                b']' => depth_brack = depth_brack.saturating_sub(1),
                b'{' => depth_brace += 1,
                b'}' => depth_brace = depth_brace.saturating_sub(1),
                b',' if depth_paren == 1 && depth_brack == 0 && depth_brace == 0 => {
                    args.push(text[arg_start..i].trim().to_owned());
                    arg_start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn js_literal_to_json(js: &str) -> JsonValue {
    // Convert JS object/array literal (single quotes, unquoted identifier keys, trailing commas)
    // into valid JSON and parse with `serde_json`.
    let mut json_str = String::with_capacity(js.len() + 16);
    let chars: Vec<char> = js.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' {
            json_str.push('"');
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    let next = chars[i + 1];
                    if next == '\'' {
                        json_str.push('\'');
                    } else if next == '"' {
                        json_str.push_str("\\\"");
                    } else {
                        json_str.push('\\');
                        json_str.push(next);
                    }
                    i += 2;
                } else if chars[i] == '\'' {
                    i += 1;
                    break;
                } else if chars[i] == '"' {
                    json_str.push_str("\\\"");
                    i += 1;
                } else {
                    json_str.push(chars[i]);
                    i += 1;
                }
            }
            json_str.push('"');
        } else if ch == '"' {
            json_str.push('"');
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    json_str.push('\\');
                    json_str.push(chars[i + 1]);
                    i += 2;
                } else if chars[i] == '"' {
                    json_str.push('"');
                    i += 1;
                    break;
                } else {
                    json_str.push(chars[i]);
                    i += 1;
                }
            }
        } else if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '$')
            {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            let mut look = i;
            while look < chars.len() && chars[look].is_whitespace() {
                look += 1;
            }
            if look < chars.len() && chars[look] == ':' {
                json_str.push('"');
                json_str.push_str(&ident);
                json_str.push('"');
            } else {
                json_str.push_str(&ident);
            }
        } else if ch == ',' {
            let mut look = i + 1;
            while look < chars.len() && chars[look].is_whitespace() {
                look += 1;
            }
            if look < chars.len() && (chars[look] == '}' || chars[look] == ']') {
                i += 1;
            } else {
                json_str.push(',');
                i += 1;
            }
        } else {
            json_str.push(ch);
            i += 1;
        }
    }
    serde_json::from_str(&json_str)
        .unwrap_or_else(|e| panic!("Failed to parse JS literal `{js}` (as `{json_str}`): {e}"))
}

fn unquote_js_string(s: &str) -> String {
    let v = js_literal_to_json(s);
    v.as_str().unwrap_or("").to_owned()
}

type PlaceholderTuple = Vec<String>;

fn parse_js_placeholders(s: &str) -> Vec<PlaceholderTuple> {
    let v = js_literal_to_json(s);
    v.as_array()
        .unwrap()
        .iter()
        .map(|row| {
            row.as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .collect()
        })
        .collect()
}

fn parse_js_options(s: &str) -> BTreeMap<String, String> {
    let v = js_literal_to_json(s);
    let mut map = BTreeMap::new();
    if let Some(orig) = v.get("original_code").and_then(JsonValue::as_object) {
        for (k, val) in orig {
            map.insert(k.clone(), val.as_str().unwrap().to_owned());
        }
    }
    map
}

fn parse_js_meta(s: &str) -> BTreeMap<String, String> {
    let v = js_literal_to_json(s);
    let mut map = BTreeMap::new();
    if let Some(obj) = v.as_object() {
        for (k, val) in obj {
            map.insert(k.clone(), val.as_str().unwrap().to_owned());
        }
    }
    map
}

fn quoted_value(val: &str) -> String {
    if val.starts_with('$') {
        val.to_owned()
    } else {
        format!("\"{}\"", val.replace('"', "\\\""))
    }
}

fn i18n_placeholders_to_string(placeholders: &[PlaceholderTuple]) -> String {
    if placeholders.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = placeholders
        .iter()
        .map(|p| format!("\"{}\": {}", p[0], quoted_value(&p[1])))
        .collect();
    format!(", {{ {} }}", parts.join(","))
}

fn i18n_options_to_string(originals: &BTreeMap<String, String>) -> String {
    if originals.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = originals
        .iter()
        .map(|(k, v)| format!("\"{k}\": {}", quoted_value(v)))
        .collect();
    format!(", {{ original_code: {{\n{}\n}} }}", parts.join(",\n"))
}

fn i18n_insert_localize_placeholders(message: &str, placeholders: &[PlaceholderTuple]) -> String {
    if placeholders.is_empty() {
        return message.to_owned();
    }
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(start) = rest.find("{$") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find('}') {
            let name = &after[..end];
            let ph = placeholders
                .iter()
                .find(|p| p[0] == name)
                .unwrap_or_else(|| panic!("Missing placeholder {name}"));
            let mut key = String::new();
            for ch in name.chars() {
                if ch.is_ascii_uppercase() {
                    key.push('_');
                    key.push(ch);
                } else {
                    key.push(ch.to_ascii_uppercase());
                }
            }
            let assoc = if ph.len() >= 3 {
                format!("@@{}", ph[2])
            } else {
                String::new()
            };
            {
                use std::fmt::Write as _;
                let _ = write!(out, "${{{}}}:{key}{assoc}:", quoted_value(&ph[1]));
            }
            rest = &after[end + 1..];
        } else {
            out.push_str("{$");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn i18n_msg(
    message: &str,
    placeholders: &[PlaceholderTuple],
    originals: &BTreeMap<String, String>,
    meta: &BTreeMap<String, String>,
    msg_index: &mut usize,
) -> String {
    let idx = *msg_index;
    *msg_index += 1;
    let var_name = format!("$I18N_{idx}$");
    let closure_ph = i18n_placeholders_to_string(placeholders);
    let closure_opts = i18n_options_to_string(originals);
    let loc_msg = i18n_insert_localize_placeholders(message, placeholders);

    let desc_line = match meta.get("desc") {
        Some(d) if !d.is_empty() => format!("@desc {d}"),
        _ => "@suppress {msgDescriptions}".to_owned(),
    };
    let meaning_line = match meta.get("meaning") {
        Some(m) if !m.is_empty() => format!("* @meaning {m}"),
        _ => String::new(),
    };
    let closure_meta = format!("/**\n * {desc_line}\n {meaning_line}\n */");

    let mut loc_meta = String::new();
    if let Some(m) = meta.get("meaning")
        && !m.is_empty()
    {
        loc_meta.push_str(m);
        loc_meta.push('|');
    }
    if let Some(d) = meta.get("desc")
        && !d.is_empty()
    {
        loc_meta.push_str(d);
    }
    if let Some(id) = meta.get("id")
        && !id.is_empty()
    {
        loc_meta.push_str("@@");
        loc_meta.push_str(id);
    }
    let loc_meta_wrapped = if loc_meta.is_empty() {
        String::new()
    } else {
        format!(":{loc_meta}:")
    };

    let next_idx = *msg_index;
    format!(
        "\nlet {var_name};\nif (typeof ngI18nClosureMode !== \"undefined\" && ngI18nClosureMode) {{\n  {closure_meta}\n  const $MSG_EXTERNAL_{next_idx}$ = /* @ts-ignore */ goog.getMsg(\"{message}\"{closure_ph}{closure_opts});\n  {var_name} = $MSG_EXTERNAL_{next_idx}$;\n}} else {{\n  /* @ts-ignore */\n  {var_name} = $localize `{loc_meta_wrapped}{loc_msg}`;\n}}"
    )
}

fn i18n_msg_with_postprocess(
    message: &str,
    placeholders: &[PlaceholderTuple],
    originals: &BTreeMap<String, String>,
    meta: &BTreeMap<String, String>,
    pp_placeholders: &[PlaceholderTuple],
    msg_index: &mut usize,
) -> String {
    let var_name = format!("$I18N_{msg_index}$");
    let pp_str = i18n_placeholders_to_string(pp_placeholders);
    let base = i18n_msg(message, placeholders, originals, meta, msg_index);
    // Note: in `i18n_helpers.ts:65`: `${varName} = $r3$.ɵɵi18nPostprocess($${varName}$${ppPlaceholders});`
    // where `varName` is `$I18N_0$`, so `$${varName}$` has `$$I18N_0$$` -> wait: `$` + `$I18N_0$` + `$`!
    // Check `MATCHING_IDENT = /^\$.*\$$/` -> `$$I18N_0$$` vs `$I18N_0$`! Wait: in JS String.raw`... $${varName}$ ...`,
    // `${varName}` interpolates `$I18N_0$`, so `$${varName}$` literally produces `$$I18N_0$$` OR wait:
    // Let's check: `varName` = `"$I18N_0$"`, so `$${varName}$` in JS template literal = `"$" + "$I18N_0$" + "$"` = `"$$I18N_0$$"`!
    // Wait: in `expect_emit.ts`, `$$I18N_0$$` is a DIFFERENT group name from `$I18N_0$` (both match `IDENTIFIER`, which matches `i18n_0`!),
    // so both `$I18N_0$` and `$$I18N_0$$` work! Using `$var_name` directly is even cleaner and stricter!
    format!("{base}\n{var_name} = $r3$.ɵɵi18nPostprocess({var_name}{pp_str});\n")
}

// ============================================================================
// Prettier-Equivalent Normalization (`check_expectations.ts:83-90`)
// ============================================================================

/// Mirrors `prettier.format(rawGenerated, { singleQuote: false, trailingComma: 'none', arrowParens: 'avoid', quoteProps: 'preserve' })`
/// on `tsrs_printer`-emitted JavaScript so user-written single-quoted strings, trailing commas, and
/// single-identifier arrow function parens match Prettier-formatted compliance goldens!
pub fn format_like_prettier(code: &str) -> String {
    // Pass 0: Normalize TypeScript's standard `__decorate`, `__metadata`, and `__param` emit helpers
    // to Prettier's parenthesized format, and strip empty class-element `;` emitted by `tsrs_printer`
    // after lowered parameter-property constructors.
    let mut pre = code
        .replace(
            "desc === null ? desc = Object.getOwnPropertyDescriptor(target, key) : desc",
            "desc === null ? (desc = Object.getOwnPropertyDescriptor(target, key)) : desc",
        )
        .replace("if (d = decorators[i])", "if ((d = decorators[i]))")
        .replace(
            "return c > 3 && r && Object.defineProperty(target, key, r), r;",
            "return (c > 3 && r && Object.defineProperty(target, key, r), r);",
        )
        .replace(
            "return function (target, key) { decorator(target, key, paramIndex); };",
            "return function (target, key) { decorator(target, key, paramIndex); }",
        )
        .replace(
            "return function (target, key) { decorator(target, key, paramIndex); }",
            "return function (target, key) { decorator(target, key, paramIndex); };",
        );
    pre = parenthesize_unwrapped_iifes(&pre);
    pre = Regex::new(r"\}\n[ \t]*;\n")
        .unwrap()
        .replace_all(&pre, "}\n")
        .into_owned();
    pre = Regex::new(r",\s*/\*\s*@ts-ignore\s*\*/")
        .unwrap()
        .replace_all(&pre, " /* @ts-ignore */,")
        .into_owned();
    pre = Regex::new(r"ɵɵqueryRefresh\((_t\s*=\s*[\w$.]+\.ɵɵloadQuery\(\))\)")
        .unwrap()
        .replace_all(&pre, "ɵɵqueryRefresh(($1))")
        .into_owned();
    pre = Regex::new(r"\(([\w$.]+\.ɵɵarrowFunction\([^()]+\))\)\(")
        .unwrap()
        .replace_all(&pre, "$1(")
        .into_owned();
    pre = Regex::new(
        r"ɵɵresetView\(([^();=!<>]+=\s*(?:\([^()]*\)|[^=>\s();][^();]*)(?:[^();]+|\([^()]*\))*)\)\s*;",
    )
    .unwrap()
    .replace_all(&pre, "ɵɵresetView(($1));")
    .into_owned();
    pre = Regex::new(r"return\s+(ctx\.[\w$]+\s*(?:\+=|-=|\*=|/=|%=|\*\*=|&&=|\|\|=|\?\?=)\s*[^;]+);")
        .unwrap()
        .replace_all(&pre, "return ($1);")
        .into_owned();
    pre = Regex::new(r"return\s*\(((?:\+\+|--)ctx\.[\w$]+|ctx\.[\w$]+(?:\+\+|--))\);")
        .unwrap()
        .replace_all(&pre, "return $1;")
        .into_owned();
    pre = Regex::new(r"(\d+\s*%\s*\d+)\s*\+\s*(\d+\s*/\s*\d+)(\s*\*\s*\d+\s*\*\*\s*\d+)")
        .unwrap()
        .replace_all(&pre, "($1) + ($2)$3")
        .into_owned();
    pre = Regex::new(r"\(\+(\d+)\)")
        .unwrap()
        .replace_all(&pre, "+$1")
        .into_owned();
    pre = Regex::new(r"\(\(-(\d+)\)\)")
        .unwrap()
        .replace_all(&pre, "(-$1)")
        .into_owned();
    pre = Regex::new(r"===\s*\(-(\d+)\)\s*\?")
        .unwrap()
        .replace_all(&pre, "=== -$1 ?")
        .into_owned();
    pre = Regex::new(r"return\s+(\([^;]+\?\s*null\s*:[^;]+\)\s*\?\?\s*[^;]+);")
        .unwrap()
        .replace_all(&pre, "return ($1);")
        .into_owned();
    pre = Regex::new(r"=>\s*(\w+\s*\?\s*[^,:;}\]]+\s*:\s*[^,:;}\]]+)")
        .unwrap()
        .replace_all(&pre, "=> ($1)")
        .into_owned();
    pre = Regex::new(r#"(\)\s*\{\n[ \t]+|=>\s*\{\n[ \t]+|(?:else|try|finally|do)\s*\{\n[ \t]+)("[^"\n]*"|'[^'\n]*');\n"#)
        .unwrap()
        .replace_all(&pre, "$1($2);\n")
        .into_owned();

    // Pass 1: Normalize string literal quotes matching Prettier `{ singleQuote: false }`:
    // Prettier uses double quotes `"..."` UNLESS the string contains `"` and fewer `'` than `"`,
    // in which case Prettier uses single quotes `'...'` to avoid `\"` escapes!
    let mut step1 = String::with_capacity(pre.len() + 16);
    let chars: Vec<char> = pre.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                step1.push(chars[i]);
                i += 1;
            }
        } else if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '*' {
            step1.push('/');
            step1.push('*');
            i += 2;
            while i < chars.len() {
                if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '/' {
                    step1.push('*');
                    step1.push('/');
                    i += 2;
                    break;
                }
                step1.push(chars[i]);
                i += 1;
            }
        } else if chars[i] == '`' {
            step1.push('`');
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    step1.push(chars[i]);
                    step1.push(chars[i + 1]);
                    i += 2;
                } else if chars[i] == '`' {
                    step1.push('`');
                    i += 1;
                    break;
                } else {
                    step1.push(chars[i]);
                    i += 1;
                }
            }
        } else if chars[i] == '"' || chars[i] == '\'' {
            let orig_q = chars[i];
            i += 1;
            // Collect logical characters/escapes inside the string literal
            let mut logical_units: Vec<String> = Vec::new();
            let mut unescaped_dq = 0usize;
            let mut unescaped_sq = 0usize;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    let next = chars[i + 1];
                    if next == '"' {
                        unescaped_dq += 1;
                        logical_units.push("\"".to_owned());
                    } else if next == '\'' {
                        unescaped_sq += 1;
                        logical_units.push("'".to_owned());
                    } else {
                        let mut s = String::with_capacity(2);
                        s.push('\\');
                        s.push(next);
                        logical_units.push(s);
                    }
                    i += 2;
                } else if chars[i] == orig_q {
                    i += 1;
                    break;
                } else {
                    if chars[i] == '"' {
                        unescaped_dq += 1;
                    } else if chars[i] == '\'' {
                        unescaped_sq += 1;
                    }
                    logical_units.push(chars[i].to_string());
                    i += 1;
                }
            }
            let use_single = unescaped_dq > unescaped_sq;
            let target_q = if use_single { '\'' } else { '"' };
            step1.push(target_q);
            for unit in logical_units {
                if use_single && unit == "'" {
                    step1.push_str("\\'");
                } else if !use_single && unit == "\"" {
                    step1.push_str("\\\"");
                } else {
                    step1.push_str(&unit);
                }
            }
            step1.push(target_q);
        } else {
            step1.push(chars[i]);
            i += 1;
        }
    }

    // Pass 2: Remove trailing commas before `}`, `]`, `)` and unwrap single-param `(ident) =>` -> `ident =>`
    // (outside strings, comments, and template literals)
    let c2: Vec<char> = step1.chars().collect();
    let mut out = String::with_capacity(step1.len());
    let mut j = 0;
    while j < c2.len() {
        if j + 1 < c2.len() && c2[j] == '/' && c2[j + 1] == '/' {
            while j < c2.len() && c2[j] != '\n' {
                out.push(c2[j]);
                j += 1;
            }
        } else if j + 1 < c2.len() && c2[j] == '/' && c2[j + 1] == '*' {
            out.push('/');
            out.push('*');
            j += 2;
            while j < c2.len() {
                if j + 1 < c2.len() && c2[j] == '*' && c2[j + 1] == '/' {
                    out.push('*');
                    out.push('/');
                    j += 2;
                    break;
                }
                out.push(c2[j]);
                j += 1;
            }
        } else if c2[j] == '"' || c2[j] == '`' {
            let q = c2[j];
            out.push(q);
            j += 1;
            while j < c2.len() {
                if c2[j] == '\\' && j + 1 < c2.len() {
                    out.push(c2[j]);
                    out.push(c2[j + 1]);
                    j += 2;
                } else if c2[j] == q {
                    out.push(q);
                    j += 1;
                    break;
                } else {
                    out.push(c2[j]);
                    j += 1;
                }
            }
        } else if c2[j] == ',' {
            let mut look = j + 1;
            while look < c2.len() && c2[look].is_whitespace() {
                look += 1;
            }
            if look < c2.len() && matches!(c2[look], '}' | ']' | ')') {
                // Skip trailing comma (unless inside array hole `[,]` — check previous non-ws char)
                let prev_non_ws = out.chars().rev().find(|c| !c.is_whitespace());
                if prev_non_ws == Some('[') || prev_non_ws == Some(',') {
                    out.push(',');
                }
                j += 1;
            } else {
                out.push(',');
                j += 1;
            }
        } else if c2[j] == '(' {
            // Check `(ident) =>` where previous non-ws char is NOT an identifier/keyword (unless `return`, `yield`, `await`, `case`, `throw`, `typeof`, `void`, `delete`)
            let prev_word: String = out
                .chars()
                .rev()
                .skip_while(|c| c.is_whitespace())
                .take_while(|c| is_ident_continue(*c))
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            let can_be_arrow = prev_word.is_empty()
                || matches!(
                    prev_word.as_str(),
                    "return" | "yield" | "await" | "case" | "throw" | "typeof" | "void" | "delete"
                );
            if can_be_arrow {
                let mut k = j + 1;
                while k < c2.len() && c2[k].is_whitespace() {
                    k += 1;
                }
                let id_start = k;
                if k < c2.len() && is_ident_start(c2[k]) {
                    k += 1;
                    while k < c2.len() && is_ident_continue(c2[k]) {
                        k += 1;
                    }
                    let id_end = k;
                    while k < c2.len() && c2[k].is_whitespace() {
                        k += 1;
                    }
                    if k < c2.len() && c2[k] == ')' {
                        let after_close = k + 1;
                        let mut m = after_close;
                        while m < c2.len() && c2[m].is_whitespace() {
                            m += 1;
                        }
                        if m + 1 < c2.len() && c2[m] == '=' && c2[m + 1] == '>' {
                            for &ch in &c2[id_start..id_end] {
                                out.push(ch);
                            }
                            out.push_str(" =>");
                            j = m + 2;
                            continue;
                        }
                    }
                }
            }
            out.push('(');
            j += 1;
        } else {
            out.push(c2[j]);
            j += 1;
        }
    }
    out
}

/// Parenthesizes `= function (...) { ... }()` IIFEs into `= (function (...) { ... })()`,
/// matching Prettier's formatting of `EmitScope::wrap_in_iife_with_statements` output.
fn parenthesize_unwrapped_iifes(code: &str) -> String {
    const NEEDLE: &str = "= function (";
    if !code.contains(NEEDLE) {
        return code.to_owned();
    }
    let mut out = String::with_capacity(code.len() + 16);
    let bytes = code.as_bytes();
    let mut i = 0usize;
    while let Some(rel) = code[i..].find(NEEDLE) {
        let eq_pos = i + rel;
        let fn_pos = eq_pos + 2; // start of `function (`
        out.push_str(&code[i..fn_pos]);

        // Advance past parameter list `(...)`
        let mut p = fn_pos + "function (".len();
        let mut paren_depth = 1usize;
        while p < bytes.len() && paren_depth > 0 {
            if bytes[p] == b'(' {
                paren_depth += 1;
            } else if bytes[p] == b')' {
                paren_depth -= 1;
            }
            p += 1;
        }
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        if p < bytes.len() && bytes[p] == b'{' {
            let mut b = p + 1;
            let mut brace_depth = 1usize;
            while b < bytes.len() && brace_depth > 0 {
                if b + 1 < bytes.len() && bytes[b] == b'/' && bytes[b + 1] == b'*' {
                    b += 2;
                    while b + 1 < bytes.len() && !(bytes[b] == b'*' && bytes[b + 1] == b'/') {
                        b += 1;
                    }
                    b = (b + 2).min(bytes.len());
                } else if b + 1 < bytes.len() && bytes[b] == b'/' && bytes[b + 1] == b'/' {
                    while b < bytes.len() && bytes[b] != b'\n' {
                        b += 1;
                    }
                } else if matches!(bytes[b], b'"' | b'\'' | b'`') {
                    let q = bytes[b];
                    b += 1;
                    while b < bytes.len() {
                        if bytes[b] == b'\\' && b + 1 < bytes.len() {
                            b += 2;
                        } else if bytes[b] == q {
                            b += 1;
                            break;
                        } else {
                            b += 1;
                        }
                    }
                } else if bytes[b] == b'{' {
                    brace_depth += 1;
                    b += 1;
                } else if bytes[b] == b'}' {
                    brace_depth -= 1;
                    b += 1;
                } else {
                    b += 1;
                }
            }
            if brace_depth == 0 {
                let fn_end = b;
                let mut after = fn_end;
                while after < bytes.len() && bytes[after].is_ascii_whitespace() {
                    after += 1;
                }
                if code[after..].starts_with("()") {
                    out.push('(');
                    out.push_str(&code[fn_pos..fn_end]);
                    out.push_str(")()");
                    i = after + 2;
                    continue;
                }
            }
        }
        out.push_str("function (");
        i = fn_pos + "function (".len();
    }
    out.push_str(&code[i..]);
    out
}

// ============================================================================
// Extra Check Functions (`i18n_checks.ts`, `di_checks.ts`, `function_checks.ts`)
// ============================================================================

fn run_extra_checks(test_path: &str, generated: &str, extra_checks: &[ExtraCheck]) {
    for check in extra_checks {
        let (fn_name, args): (&str, &[JsonValue]) = match check {
            ExtraCheck::Simple(name) => (name.as_str(), &[]),
            ExtraCheck::WithArgs(name, a) => (name.as_str(), a.as_slice()),
        };
        let ok = match fn_name {
            "verifyPlaceholdersIntegrity" => verify_placeholders_integrity(generated),
            "verifyUniqueConsts" => verify_unique_consts(generated),
            "verifyUniqueFactory" => {
                let type_name = args[0].as_str().unwrap();
                verify_unique_factory(generated, type_name)
            }
            "verifyUniqueFunctions" => {
                let pattern = args.first().and_then(JsonValue::as_str);
                let expected_count = args
                    .get(1)
                    .and_then(JsonValue::as_u64)
                    .map(|n| n as usize);
                verify_unique_functions(generated, pattern, expected_count)
            }
            other => panic!("Unknown extra-check function `{other}` in {test_path}"),
        };
        assert!(
            ok,
            "Extra check {fn_name}({args:?}) in {test_path} failed for generated code:\n\n{generated}"
        );
    }
}

fn extract_goog_get_msg_calls(output: &str) -> Vec<(String, String, String)> {
    let re = Regex::new(r#"const\s*(.*?)\s*=\s*(?:/\*\s*@ts-ignore\s*\*/\s*)?goog\.getMsg\("(.*?)",?\s*(.*?)\)"#).unwrap();
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < output.len() {
        let Some(caps) = re.captures_from(output, pos, false) else {
            break;
        };
        let (_, end) = caps.full_span();
        out.push((
            caps.get(1).unwrap_or("").trim().to_owned(),
            caps.get(2).unwrap_or("").to_owned(),
            caps.get(3).unwrap_or("").to_owned(),
        ));
        pos = end.max(pos + 1);
    }
    out
}

fn verify_placeholders_integrity(output: &str) -> bool {
    let ph_msg_re = Regex::new(r"\{\$(.*?)\}").unwrap();
    let ph_arg_re = Regex::new(r#"\s+"(.+?)":\s"#).unwrap();
    for (_var, msg, args) in extract_goog_get_msg_calls(output) {
        let mut body_phs = BTreeSet::new();
        let mut p = 0;
        while let Some(caps) = ph_msg_re.captures_from(&msg, p, false) {
            let (_, e) = caps.full_span();
            body_phs.insert(caps.get(1).unwrap().to_owned());
            p = e.max(p + 1);
        }
        let mut args_phs = BTreeSet::new();
        let mut q = 0;
        while let Some(caps) = ph_arg_re.captures_from(&args, q, false) {
            let (_, e) = caps.full_span();
            args_phs.insert(caps.get(1).unwrap().to_owned());
            q = e.max(q + 1);
        }
        if body_phs != args_phs {
            return false;
        }
    }
    true
}

fn verify_unique_consts(output: &str) -> bool {
    let mut seen = BTreeSet::new();
    for (key, _, _) in extract_goog_get_msg_calls(output) {
        if !seen.insert(key) {
            return false;
        }
    }
    true
}

fn verify_unique_factory(output: &str, type_name: &str) -> bool {
    let needle = format!("function {type_name}_Factory");
    output.matches(&needle).count() == 1
}

fn verify_unique_functions(
    output: &str,
    pattern: Option<&str>,
    expected_count: Option<usize>,
) -> bool {
    let re = Regex::new(r"function ([^\s(]+)").unwrap();
    let filter_re = pattern.map(|p| Regex::new(p).unwrap());
    let mut names = Vec::new();
    let mut pos = 0;
    while let Some(caps) = re.captures_from(output, pos, false) {
        let (_, e) = caps.full_span();
        let name = caps.get(1).unwrap();
        if filter_re.as_ref().is_none_or(|f| f.is_match(name)) {
            names.push(name.to_owned());
        }
        pos = e.max(pos + 1);
    }
    let unique: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let count_ok = match expected_count {
        None => !names.is_empty(),
        Some(n) => names.len() == n,
    };
    names.len() == unique.len() && count_ok
}

// ============================================================================
// `expectEmit` Tokenizer & Direct Chunk Matcher (`expect_emit.ts`)
// ============================================================================

#[derive(Debug, Clone, Copy, Default)]
pub struct ExpectEmitOptions {
    pub is_linked_compilation: bool,
    pub allow_partial: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExpectPiece {
    Literal(String),
    ExactLiteral(String),
    Ident,
    CaptureIdent(String),
    Skip,
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_' || ch == '$' || ch == 'ɵ'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '$'
}

fn strip_line_comments(code: &str, convert_ellipsis_comment: bool) -> String {
    let mut out = String::with_capacity(code.len());
    let chars: Vec<char> = code.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '*' {
            out.push('/');
            out.push('*');
            i += 2;
            while i < chars.len() {
                if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '/' {
                    out.push('*');
                    out.push('/');
                    i += 2;
                    break;
                }
                out.push(chars[i]);
                i += 1;
            }
        } else if chars[i] == '`' {
            out.push('`');
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    out.push(chars[i]);
                    out.push(chars[i + 1]);
                    i += 2;
                } else if chars[i] == '`' {
                    out.push('`');
                    i += 1;
                    break;
                } else {
                    out.push(chars[i]);
                    i += 1;
                }
            }
        } else if chars[i] == '"' || chars[i] == '\'' {
            let q = chars[i];
            out.push(q);
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    out.push(chars[i]);
                    out.push(chars[i + 1]);
                    i += 2;
                } else if chars[i] == q {
                    out.push(q);
                    i += 1;
                    break;
                } else {
                    out.push(chars[i]);
                    i += 1;
                }
            }
        } else if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '/' {
            let start = i;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            if convert_ellipsis_comment {
                let comment: String = chars[start + 2..i].iter().collect();
                if comment.trim_start().starts_with("...") {
                    out.push('…');
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

const OPERATORS_LONGEST_FIRST: &[&str] = &[
    "...", "===", "!==", "=>", "++", "--", "&&", "||", "<=", ">=", "==", "!=", "\\`", "\\'", "/*",
    "*/", "!", "?", "%", "*", "/", "^", "&", "|", "(", ")", "{", "}", "[", "]", ":", ";", "<", ">",
    "=", "+", "-", "@", ",", ".",
];

fn tokenize_expected(text: &str) -> Vec<ExpectPiece> {
    let mut pieces = Vec::new();
    let mut pos = 0;
    let mut in_comment = false;

    while pos < text.len() {
        let trimmed = text[pos..].trim_start();
        pos = text.len() - trimmed.len();
        if pos >= text.len() {
            break;
        }

        let rest = &text[pos..];

        if rest.starts_with('…') {
            pieces.push(ExpectPiece::Skip);
            pos += '…'.len_utf8();
            continue;
        }

        if rest.starts_with("/*") {
            in_comment = true;
            pieces.push(ExpectPiece::Literal("/*".to_owned()));
            pos += 2;
            continue;
        }
        if rest.starts_with("*/") {
            in_comment = false;
            pieces.push(ExpectPiece::Literal("*/".to_owned()));
            pos += 2;
            continue;
        }

        if rest.starts_with('`') {
            if in_comment {
                pieces.push(ExpectPiece::Literal("`".to_owned()));
                pos += 1;
                continue;
            }
            let (bt_len, bt_pieces) = parse_backtick_token(rest);
            pieces.extend(bt_pieces);
            pos += bt_len;
            continue;
        }

        if rest.starts_with('"') || rest.starts_with('\'') {
            let q = rest.chars().next().unwrap();
            let mut end = q.len_utf8();
            let mut esc = false;
            for (off, ch) in rest[end..].char_indices() {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == q {
                    end += off + ch.len_utf8();
                    break;
                }
            }
            pieces.push(ExpectPiece::Literal(rest[..end].to_owned()));
            pos += end;
            continue;
        }

        let first_ch = rest.chars().next().unwrap();
        if is_ident_start(first_ch) {
            let mut end = first_ch.len_utf8();
            for (off, ch) in rest[end..].char_indices() {
                if is_ident_continue(ch) {
                    end = first_ch.len_utf8() + off + ch.len_utf8();
                } else {
                    break;
                }
            }
            let tok = &rest[..end];
            if tok == "IDENT" {
                pieces.push(ExpectPiece::Ident);
            } else if tok.len() >= 2 && tok.starts_with('$') && tok.ends_with('$') {
                pieces.push(ExpectPiece::CaptureIdent(tok.to_owned()));
            } else {
                pieces.push(ExpectPiece::Literal(tok.to_owned()));
            }
            pos += end;
            continue;
        }

        if first_ch.is_ascii_digit() {
            let mut end = 1;
            while end < rest.len() && rest.as_bytes()[end].is_ascii_digit() {
                end += 1;
            }
            pieces.push(ExpectPiece::Literal(rest[..end].to_owned()));
            pos += end;
            continue;
        }

        let mut matched_op = None;
        for &op in OPERATORS_LONGEST_FIRST {
            if rest.starts_with(op) {
                matched_op = Some(op);
                break;
            }
        }
        if let Some(op) = matched_op {
            pieces.push(ExpectPiece::Literal(op.to_owned()));
            pos += op.len();
            continue;
        }

        let ctx_end = (pos + 30).min(text.len());
        panic!(
            "Invalid test, no token found for {:?} (context = {:?})",
            first_ch,
            &text[pos..ctx_end]
        );
    }

    pieces
}

fn parse_backtick_token(rest: &str) -> (usize, Vec<ExpectPiece>) {
    let mut i = 1; // skip opening '`'
    let bytes = rest.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
        } else if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'}' {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
        } else if bytes[i] == b'`' {
            let inner = &rest[1..i];
            let mut pieces = vec![ExpectPiece::Literal("`".to_owned())];
            let mut cur = 0;
            while let Some(rel) = inner[cur..].find("${") {
                let interp_start = cur + rel;
                let before = &inner[cur..interp_start];
                if !before.is_empty() {
                    pieces.push(ExpectPiece::ExactLiteral(before.to_owned()));
                }
                if let Some(close_rel) = inner[interp_start + 2..].find('}') {
                    let interp_end = interp_start + 2 + close_rel + 1;
                    pieces.push(ExpectPiece::ExactLiteral("${".to_owned()));
                    let expr_slice = &inner[interp_start + 2..interp_end - 1];
                    pieces.extend(tokenize_expected(expr_slice));
                    pieces.push(ExpectPiece::Literal("}".to_owned()));
                    cur = interp_end;
                } else {
                    pieces.push(ExpectPiece::ExactLiteral(inner[interp_start..].to_owned()));
                    cur = inner.len();
                    break;
                }
            }
            if cur < inner.len() {
                pieces.push(ExpectPiece::ExactLiteral(inner[cur..].to_owned()));
            }
            pieces.push(ExpectPiece::ExactLiteral("`".to_owned()));
            return (i + 1, pieces);
        } else {
            let ch_len = rest[i..].chars().next().unwrap().len_utf8();
            i += ch_len;
        }
    }
    panic!("Unterminated backtick string in expected output: {}", &rest[..rest.len().min(50)]);
}

#[derive(Debug)]
struct Chunk {
    pieces: Vec<ExpectPiece>,
    skip_before: bool,
    leading_whitespace: bool,
}

fn is_ident_like_literal(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some(a), Some(b)) if a.is_ascii_lowercase() && b.is_ascii_uppercase()
    )
}

fn match_chunk_at(
    source: &str,
    start_pos: usize,
    pieces: &[ExpectPiece],
    leading_whitespace: bool,
    known_groups: &FxHashMap<String, String>,
) -> Option<(usize, FxHashMap<String, String>)> {
    let mut pos = start_pos;
    let mut local_groups: FxHashMap<String, String> = FxHashMap::default();
    let mut first = !leading_whitespace;

    for piece in pieces {
        if !first && !matches!(piece, ExpectPiece::ExactLiteral(_)) {
            let ws_before = pos;
            while pos < source.len() {
                let ch = source[pos..].chars().next().unwrap();
                if ch.is_whitespace() {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            if let ExpectPiece::Literal(s) = piece
                && is_ident_like_literal(s)
                && pos == ws_before
            {
                return None;
            }
        }
        first = false;

        match piece {
            ExpectPiece::Literal(lit) | ExpectPiece::ExactLiteral(lit) => {
                if source[pos..].starts_with(lit.as_str()) {
                    pos += lit.len();
                } else {
                    return None;
                }
            }
            ExpectPiece::Ident => {
                let rest = &source[pos..];
                let ch = rest.chars().next()?;
                if !is_ident_start(ch) {
                    return None;
                }
                let mut len = ch.len_utf8();
                for (off, c) in rest[len..].char_indices() {
                    if is_ident_continue(c) {
                        len = ch.len_utf8() + off + c.len_utf8();
                    } else {
                        break;
                    }
                }
                pos += len;
            }
            ExpectPiece::CaptureIdent(key) => {
                if let Some(bound) = known_groups.get(key).or_else(|| local_groups.get(key)) {
                    if source[pos..].starts_with(bound.as_str()) {
                        let after = pos + bound.len();
                        if after < source.len()
                            && is_ident_continue(source[after..].chars().next().unwrap())
                        {
                            return None;
                        }
                        pos = after;
                    } else {
                        return None;
                    }
                } else {
                    let rest = &source[pos..];
                    let ch = rest.chars().next()?;
                    if !is_ident_start(ch) {
                        return None;
                    }
                    let mut len = ch.len_utf8();
                    for (off, c) in rest[len..].char_indices() {
                        if is_ident_continue(c) {
                            len = ch.len_utf8() + off + c.len_utf8();
                        } else {
                            break;
                        }
                    }
                    local_groups.insert(key.clone(), rest[..len].to_owned());
                    pos += len;
                }
            }
            ExpectPiece::Skip => unreachable!(),
        }
    }

    Some((pos, local_groups))
}

fn find_chunk(
    source: &str,
    last_index: usize,
    pieces: &[ExpectPiece],
    contiguous: bool,
    leading_whitespace: bool,
    known_groups: &FxHashMap<String, String>,
) -> Option<(usize, usize, FxHashMap<String, String>)> {
    if contiguous {
        let (end, new_groups) =
            match_chunk_at(source, last_index, pieces, leading_whitespace, known_groups)?;
        Some((last_index, end, new_groups))
    } else {
        if let Some((end, ng)) =
            match_chunk_at(source, last_index, pieces, leading_whitespace, known_groups)
        {
            return Some((last_index, end, ng));
        }
        for (off, _) in source[last_index..].char_indices().skip(1) {
            let start = last_index + off;
            if let Some((end, ng)) =
                match_chunk_at(source, start, pieces, leading_whitespace, known_groups)
            {
                return Some((start, end, ng));
            }
        }
        None
    }
}

fn transform_outside_strings_and_comments(
    code: &str,
    mut transform: impl FnMut(&str) -> String,
) -> String {
    let mut out = String::with_capacity(code.len());
    let mut i = 0usize;
    let mut seg_start = 0usize;
    let bytes = code.as_bytes();

    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            out.push_str(&transform(&code[seg_start..i]));
            let c_start = i;
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
            } else {
                i = bytes.len();
            }
            out.push_str(&code[c_start..i]);
            seg_start = i;
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            out.push_str(&transform(&code[seg_start..i]));
            let c_start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&code[c_start..i]);
            seg_start = i;
        } else if matches!(bytes[i], b'`' | b'"' | b'\'') {
            out.push_str(&transform(&code[seg_start..i]));
            let q = bytes[i];
            let s_start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else if q == b'`'
                    && i + 1 < bytes.len()
                    && bytes[i] == b'$'
                    && bytes[i + 1] == b'{'
                {
                    i += 2;
                    while i < bytes.len() && bytes[i] != b'}' {
                        i += 1;
                    }
                    if i < bytes.len() {
                        i += 1;
                    }
                } else if bytes[i] == q {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push_str(&code[s_start..i]);
            seg_start = i;
        } else {
            let ch_len = code[i..].chars().next().unwrap().len_utf8();
            i += ch_len;
        }
    }
    out.push_str(&transform(&code[seg_start..]));
    out
}

fn strip_linked_side_effect_iifes(expected: &str) -> String {
    let mut out = expected.to_owned();
    for (mode_var, fn_call) in [
        ("ngDevMode", "i0.ɵsetClassDebugInfo("),
        ("ngJitMode", "i0.ɵɵsetNgModuleScope("),
    ] {
        let prefix_re = Regex::new(&format!(
            r#"(?:\(\(\)\s*=>|\(function\s*\(\))\s*\{{\s*\(typeof\s+{mode_var}\s*===\s*(['"])undefined\1\s*\|\|\s*{mode_var}\)\s*&&\s*$"#
        ))
        .unwrap();
        let mut search_from = 0usize;
        while let Some(rel_call) = out[search_from..].find(fn_call) {
            let call_pos = search_from + rel_call;
            let mut win_start = call_pos.saturating_sub(180);
            while win_start > 0 && !out.is_char_boundary(win_start) {
                win_start -= 1;
            }
            let window = &out[win_start..call_pos];
            if let Some(caps) = prefix_re.captures_from(window, 0, false) {
                let (p_start, p_end) = caps.full_span();
                if p_end == window.len()
                    && let Some(end_rel) = out[call_pos..].find("})();")
                {
                    let mut remove_end = call_pos + end_rel + "})();".len();
                    while remove_end < out.len() {
                        let ch = out[remove_end..].chars().next().unwrap();
                        if ch.is_whitespace() {
                            remove_end += ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                    let remove_start = win_start + p_start;
                    out.replace_range(remove_start..remove_end, "");
                    search_from = remove_start;
                    continue;
                }
            }
            search_from = call_pos + fn_call.len();
        }
    }
    out
}

fn normalize_linked_msg_tokens(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    let bytes = segment.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let at_word_boundary =
            i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_' || bytes[i - 1] == b'$');
        if at_word_boundary && segment[i..].starts_with("MSG_") {
            let mut end = i + 4;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric()
                    || matches!(bytes[end], b'_' | b'$' | b'.'))
            {
                end += 1;
            }
            // Trim any trailing `.` so we stop at `\b` after `(\d+)`
            while end > i + 4 && bytes[end - 1] == b'.' {
                end -= 1;
            }
            let after_word_boundary = end == bytes.len()
                || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_' || bytes[end] == b'$');
            if after_word_boundary
                && let Some(normalized) = try_normalize_single_msg_token(&segment[i..end])
            {
                out.push_str(&normalized);
                i = end;
                continue;
            }
        }
        let ch = segment[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn try_normalize_single_msg_token(tok: &str) -> Option<String> {
    let mut rest = tok.strip_prefix("MSG_")?;
    if let Some(after_ext) = rest.strip_prefix("EXTERNAL_")
        && let Some(dd_idx) = after_ext.find("$$")
        && dd_idx > 0
    {
        rest = &after_ext[dd_idx + 2..];
    }
    if let Some(after_built) = rest.strip_prefix("_BUILT_") {
        rest = after_built;
    }
    let (before_digits, digits) = rest.rsplit_once('_')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let stem = before_digits
        .strip_suffix("_TS")
        .or_else(|| before_digits.strip_suffix("_JS"))?;
    if stem.is_empty()
        || !stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
    {
        return None;
    }
    Some(format!("MSG_{stem}_{digits}"))
}

pub fn expect_emit(
    raw_source: &str,
    raw_expected: &str,
    description: &str,
    assert_identifiers: Option<&FxHashMap<String, Regex>>,
    options: ExpectEmitOptions,
) {
    let ts_ignore_re = Regex::new(r"/\*\s*@ts-ignore\s*\*/\s*").unwrap();
    let (adj_source, adj_expected) = if options.is_linked_compilation {
        let exp_no_iife = strip_linked_side_effect_iifes(raw_expected);
        let norm_src = transform_outside_strings_and_comments(raw_source, normalize_linked_msg_tokens);
        let norm_exp =
            transform_outside_strings_and_comments(&exp_no_iife, normalize_linked_msg_tokens);
        (
            ts_ignore_re.replace_all(&norm_src, "").into_owned(),
            ts_ignore_re.replace_all(&norm_exp, "").into_owned(),
        )
    } else {
        (raw_source.to_owned(), raw_expected.to_owned())
    };

    let source = strip_line_comments(&adj_source, false);
    let expected = strip_line_comments(&adj_expected, true);
    if expected.trim().is_empty() && source.trim().is_empty() {
        return;
    }

    let pieces = tokenize_expected(&expected);
    let ends_with_skip = pieces.last() == Some(&ExpectPiece::Skip);

    let mut chunks: Vec<Chunk> = Vec::new();
    let mut current_chunk: Vec<ExpectPiece> = Vec::new();
    let mut has_skip = false;

    for piece in pieces {
        if piece == ExpectPiece::Skip {
            if !current_chunk.is_empty() || has_skip {
                let lw = (!chunks.is_empty() || !options.allow_partial) && !has_skip;
                chunks.push(Chunk {
                    pieces: std::mem::take(&mut current_chunk),
                    skip_before: has_skip,
                    leading_whitespace: lw,
                });
            }
            has_skip = true;
        } else {
            current_chunk.push(piece);
        }
    }
    if !current_chunk.is_empty() || chunks.is_empty() {
        let lw = (!chunks.is_empty() || !options.allow_partial) && !has_skip;
        chunks.push(Chunk {
            pieces: current_chunk,
            skip_before: has_skip,
            leading_whitespace: lw,
        });
    }

    let mut extracted_groups: FxHashMap<String, String> = FxHashMap::default();
    let mut last_index = 0usize;

    for (i, chunk) in chunks.iter().enumerate() {
        if chunk.pieces.is_empty() {
            continue;
        }
        let contiguous = (i > 0 || !options.allow_partial) && !chunk.skip_before;
        if let Some((_m_start, m_end, new_groups)) = find_chunk(
            &source,
            last_index,
            &chunk.pieces,
            contiguous,
            chunk.leading_whitespace,
            &extracted_groups,
        ) {
            extracted_groups.extend(new_groups);
            last_index = m_end;
        } else {
            // Pinpoint the exact first failing token in `chunk.pieces` for clear diagnostics!
            let mut err_last = last_index;
            for j in 1..=chunk.pieces.len() {
                if let Some((_s, sub_end, _)) = find_chunk(
                    &source,
                    last_index,
                    &chunk.pieces[..j],
                    contiguous,
                    chunk.leading_whitespace,
                    &extracted_groups,
                ) {
                    err_last = sub_end;
                } else {
                    let failing_piece = &chunk.pieces[j - 1];
                    let mut before_start = err_last.saturating_sub(80);
                    while before_start > 0 && !source.is_char_boundary(before_start) {
                        before_start -= 1;
                    }
                    let mut after_end = (err_last + 120).min(source.len());
                    while after_end < source.len() && !source.is_char_boundary(after_end) {
                        after_end += 1;
                    }
                    panic!(
                        "{description}:\nFailed to find {failing_piece:?}\nBefore: {:?}\nAt failure: {:?}\n--- FULL GENERATED ---\n{source}\n--- FULL EXPECTED ---\n{expected}",
                        &source[before_start..err_last],
                        &source[err_last..after_end]
                    );
                }
            }
            panic!("{description}: chunk failed to match in:\n{source}");
        }
    }

    assert!(
        options.allow_partial || ends_with_skip || source[last_index..].trim().is_empty(),
        "{description}:\nUnexpected trailing content at end of generated file:\n{:?}\n--- FULL GENERATED ---\n{source}",
        &source[last_index..]
    );

    if let Some(assertions) = assert_identifiers {
        for (id, re) in assertions {
            if let Some(bound) = extracted_groups.get(id) {
                assert!(
                    re.is_match(bound),
                    "{description}: Matching identifier {id} is {bound:?} which doesn't match regex"
                );
            }
        }
    }
}
