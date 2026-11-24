//! Command-line argument parsing and entrypoints (`main_ngc`, `main_xi18n`, `run_cli`).
//!
//! 1:1 port of `@angular/compiler-cli/src/main.ts` extended with explicit `ngrs` subcommands
//! (`ngrs compile`, `ngrs watch`, `ngrs xi18n`) alongside drop-in `ngc` flag compatibility!

use std::io::Write;
use std::sync::{Arc, Mutex};

use tsrs_core::{CompilerOptions, Tristate};
use tsrs_tsoptions::parse_command_line;

use crate::core::{NgCompilerHost, NgCompilerOptions, NgCustomTransformers};
use crate::diagnostics::{NgDiagnostic, NgDiagnosticCategory};
use crate::extract_i18n::main_xi18n;
use crate::file_system::{FileSystem, NgtscCompilerHost};
use crate::perform_compile::{
    EmitFlags, ParsedConfiguration, PerformCompilationOptions, PriorCompilationState,
    active_file_system, exit_code_from_result, format_diagnostics_with_base_path, infer_base_path,
    parse_i18n_translation_action, perform_compilation, read_configuration_with_fs,
};
use crate::perform_watch::{FsPerformWatchHost, PerformWatchHost, perform_watch_compilation};

/// Version string reported by `ngrs --version`.
pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP_TEXT: &str = "\
ngrs — Angular Compiler CLI in Rust (1:1 port of @angular/compiler-cli)

USAGE:
  ngrs [OPTIONS]
  ngrs compile [PROJECT] [OPTIONS]
  ngrs watch [PROJECT] [OPTIONS]
  ngrs xi18n [PROJECT] [XI18N_OPTIONS]

SUBCOMMANDS:
  compile   Compile an Angular TypeScript project (default when no subcommand is given)
  watch     Compile an Angular project and watch for file changes
  xi18n     Extract i18n messages from Angular templates into xlf, xlf2, or xmb

OPTIONS (ngc-compatible):
  -p, --project <PATH>                 Compile the project given the path to its configuration file, or to a folder with a 'tsconfig.json'
  -w, --watch                          Watch input files and recompile incrementally
      --noEmit                         Do not emit compiler output files (.js / .d.ts)
      --outDir <DIR>                   Redirect output structure to the directory
      --rootDir <DIR>                  Specify the root folder within your source files
  -d, --declaration                    Generate .d.ts files from TypeScript and JavaScript files in your project
      --emitDeclarationOnly            Only output d.ts files and not JavaScript files
      --sourceMap                      Create source map files for emitted JavaScript files
      --i18nFile <FILE>                Path to the translation file to merge
      --i18nFormat <FMT>               Format of the translation/extraction file (xlf, xlf2, xmb)
      --locale <LOCALE>                Locale of the application / extracted bundle
      --missingTranslation <STRATEGY>  How to handle missing translations (error | warning | ignore)
      --outFile <FILE>                 Output bundle file name (for xi18n)
  -h, --help                           Print help information
  -v, -V, --version                    Print version information
";

/// Extended [`ParsedConfiguration`] including CLI-level flags (`watch`, `help`, `version`).
///
/// Mirrors `NgcParsedConfiguration` in `@angular/compiler-cli/src/main.ts`.
#[derive(Debug, Clone)]
pub struct NgcParsedConfiguration {
    pub config: ParsedConfiguration,
    pub watch: bool,
    pub help: bool,
    pub version: bool,
}

/// Parses standard `ngc` command-line flags (`-p`/`--project`, `-w`/`--watch`, `--noEmit`,
/// `--outDir`, `--declaration`, `--sourceMap`, `--i18nFile`, `--i18nFormat`, `--locale`,
/// `--missingTranslation`, etc.) and merges them with `tsconfig.json`.
///
/// Mirrors `readNgcCommandLineAndConfiguration` in `@angular/compiler-cli/src/main.ts`.
pub fn read_ngc_command_line_and_configuration(args: &[String]) -> NgcParsedConfiguration {
    let mut ng_overrides = NgCompilerOptions::default();
    let mut watch = false;
    let mut help = false;
    let mut version = false;
    let mut filtered_args = Vec::with_capacity(args.len());

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-w" | "--watch" | "--watch=true" => {
                watch = true;
                i += 1;
                continue;
            }
            "--watch=false" => {
                watch = false;
                i += 1;
                continue;
            }
            "-h" | "--help" => {
                help = true;
                i += 1;
                continue;
            }
            "-v" | "-V" | "--version" => {
                version = true;
                i += 1;
                continue;
            }
            _ => {}
        }

        if let Some((flag, inline_val)) = split_long_flag(arg) {
            match flag {
                "--i18nFile" | "--i18n-file" => {
                    if let Some(val) = take_flag_value(inline_val, args, &mut i) {
                        ng_overrides.i18n_in_file = Some(val);
                    }
                    i += 1;
                    continue;
                }
                "--i18nFormat" | "--i18n-format" => {
                    if let Some(val) = take_flag_value(inline_val, args, &mut i) {
                        ng_overrides.i18n_in_format = Some(val);
                    }
                    i += 1;
                    continue;
                }
                "--locale" => {
                    if let Some(val) = take_flag_value(inline_val, args, &mut i) {
                        ng_overrides.i18n_in_locale = Some(val);
                    }
                    i += 1;
                    continue;
                }
                "--missingTranslation" | "--missing-translation" => {
                    if let Some(val) = take_flag_value(inline_val, args, &mut i) {
                        if let Some(action) = parse_i18n_translation_action(&val) {
                            ng_overrides.i18n_in_missing_dependencies = Some(action);
                        } else {
                            let diag = crate::perform_compile::create_cli_diagnostic(
                                NgDiagnosticCategory::Error,
                                crate::perform_compile::DEFAULT_ERROR_CODE,
                                format!(
                                    "Invalid value '{val}' for --missingTranslation. Expected one of: error, warning, ignore."
                                ),
                            );
                            let fs = active_file_system();
                            return NgcParsedConfiguration {
                                config: ParsedConfiguration::from_errors(fs.pwd(), vec![diag]),
                                watch,
                                help,
                                version,
                            };
                        }
                    }
                    i += 1;
                    continue;
                }
                "--outFile" | "--out-file" => {
                    if let Some(val) = take_flag_value(inline_val, args, &mut i) {
                        ng_overrides.i18n_out_file = Some(val);
                    }
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }

        filtered_args.push(args[i].clone());
        i += 1;
    }

    if help || version {
        let fs = active_file_system();
        return NgcParsedConfiguration {
            config: ParsedConfiguration::from_errors(fs.pwd(), Vec::new()),
            watch,
            help,
            version,
        };
    }

    let config = read_command_line_and_configuration(
        &filtered_args,
        None,
        Some(&ng_overrides),
        &[
            "i18nFile",
            "i18n-file",
            "i18nFormat",
            "i18n-format",
            "locale",
            "missingTranslation",
            "missing-translation",
            "watch",
        ],
    );

    NgcParsedConfiguration {
        config,
        watch,
        help,
        version,
    }
}

/// Parses TypeScript command-line flags via `tsrs_tsoptions::parse_command_line`, resolves `-p` /
/// `--project` (or a positional project directory / `tsconfig.json`), and merges them with
/// `read_configuration`.
///
/// Mirrors `readCommandLineAndConfiguration` in `@angular/compiler-cli/src/main.ts`.
pub fn read_command_line_and_configuration(
    args: &[String],
    existing_ts_options: Option<&CompilerOptions>,
    existing_ng_options: Option<&NgCompilerOptions>,
    ng_cmd_line_options: &[&str],
) -> ParsedConfiguration {
    let fs = active_file_system();
    let normalized_args = normalize_ts_cli_args(args, &*fs);
    let ng_host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));
    let cmd_config = parse_command_line(&normalized_args, &ng_host);

    let cmd_ts_opts = cmd_config
        .compiler_options()
        .map_or_else(CompilerOptions::default, |p| (*p).clone());
    let project_str = if !cmd_ts_opts.project.is_empty() {
        cmd_ts_opts.project.clone()
    } else {
        ".".to_owned()
    };

    let cmd_errors: Vec<NgDiagnostic> = cmd_config
        .errors
        .iter()
        .copied()
        .map(NgDiagnostic::from_ts_diagnostic)
        .filter(|diag| {
            let msg = diag.flatten_message();
            !ng_cmd_line_options.iter().any(|opt| msg.contains(opt))
        })
        .collect();

    if !cmd_errors.is_empty() {
        let proj_abs = fs.resolve(&[&project_str]);
        return ParsedConfiguration {
            project: proj_abs,
            root_names: Vec::new(),
            ts_options: cmd_ts_opts.clone(),
            ng_options: NgCompilerOptions::with_ts_options(tsrs_core::P::new(cmd_ts_opts)),
            emit_flags: EmitFlags::Default,
            errors: cmd_errors,
            project_references: Vec::new(),
        };
    }

    let merged_ts = match existing_ts_options {
        Some(extra) => merge_cli_ts_options(&cmd_ts_opts, extra),
        None => cmd_ts_opts,
    };

    let mut config = read_configuration_with_fs(
        &project_str,
        Some(&merged_ts),
        existing_ng_options,
        &fs,
    );

    if !config.ts_options.locale.is_empty() && config.ng_options.i18n_in_locale.is_none() {
        config.ng_options.i18n_in_locale = Some(config.ts_options.locale.clone());
    }

    config
}

/// Normalizes kebab-case aliases (`--no-emit` -> `--noEmit`, `--out-dir` -> `--outDir`,
/// `--root-dir` -> `--rootDir`, `--source-map` -> `--sourceMap`), `--flag=value` pairs for
/// `tsrs_tsoptions::parse_command_line`, and positional `[project]` directory / `tsconfig*.json`
/// arguments into `-p <project>`.
fn normalize_ts_cli_args(args: &[String], fs: &dyn FileSystem) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len() + 2);
    let mut has_explicit_project = false;

    for arg in args {
        if arg == "-p" || arg == "--project" || arg.starts_with("--project=") {
            has_explicit_project = true;
        }
    }

    let mut i = 0;
    let mut consumed_positional_project = false;
    while i < args.len() {
        let raw = args[i].as_str();
        if let Some((flag, inline_val)) = split_long_flag(raw) {
            let canonical_flag = match flag {
                "--no-emit" => "--noEmit",
                "--out-dir" => "--outDir",
                "--root-dir" => "--rootDir",
                "--source-map" => "--sourceMap",
                "--emit-declaration-only" => "--emitDeclarationOnly",
                other => other,
            };
            out.push(canonical_flag.to_owned());
            if let Some(v) = inline_val {
                out.push(v.to_owned());
            } else if flag_takes_value(canonical_flag) && i + 1 < args.len() {
                i += 1;
                out.push(args[i].clone());
            }
            i += 1;
            continue;
        }

        if (raw == "-p") && i + 1 < args.len() {
            out.push("-p".to_owned());
            i += 1;
            out.push(args[i].clone());
            i += 1;
            continue;
        }

        // Positional `[project]` support (e.g. `ngrs compile ./my-app` or `ngrs xi18n tsconfig.app.json`)
        if !raw.starts_with('-') && !has_explicit_project && !consumed_positional_project {
            let abs = fs.resolve(&[raw]);
            let is_dir = fs.exists(&abs) && fs.stat(&abs).is_ok_and(|s| s.is_directory());
            let is_json = std::path::Path::new(raw)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
            if is_dir || is_json || raw == "." {
                out.push("-p".to_owned());
                out.push(raw.to_owned());
                consumed_positional_project = true;
                i += 1;
                continue;
            }
        }

        out.push(raw.to_owned());
        i += 1;
    }

    out
}

fn flag_takes_value(flag: &str) -> bool {
    matches!(
        flag,
        "--project"
            | "--outDir"
            | "--rootDir"
            | "--target"
            | "--module"
            | "--moduleResolution"
            | "--baseUrl"
            | "--declarationDir"
            | "--tsBuildInfoFile"
            | "--lib"
            | "--types"
            | "--typeRoots"
            | "--jsx"
            | "--newLine"
    )
}

fn merge_cli_ts_options(base: &CompilerOptions, extra: &CompilerOptions) -> CompilerOptions {
    let mut merged = base.clone();
    if extra.no_emit != Tristate::Unknown {
        merged.no_emit = extra.no_emit;
    }
    if !extra.out_dir.is_empty() {
        merged.out_dir.clone_from(&extra.out_dir);
    }
    if !extra.root_dir.is_empty() {
        merged.root_dir.clone_from(&extra.root_dir);
    }
    if extra.declaration != Tristate::Unknown {
        merged.declaration = extra.declaration;
    }
    if extra.emit_declaration_only != Tristate::Unknown {
        merged.emit_declaration_only = extra.emit_declaration_only;
    }
    if extra.source_map != Tristate::Unknown {
        merged.source_map = extra.source_map;
    }
    if extra.single_threaded != Tristate::Unknown {
        merged.single_threaded = extra.single_threaded;
    }
    merged
}

/// Top-level `ngc` CLI entrypoint (`main` in `@angular/compiler-cli/src/main.ts`).
pub fn main_ngc(args: &[String], stderr: &mut dyn Write) -> i32 {
    let parsed = read_ngc_command_line_and_configuration(args);
    if parsed.help {
        let _ = stderr.write_all(HELP_TEXT.as_bytes());
        return 0;
    }
    if parsed.version {
        let _ = writeln!(stderr, "ngrs {CLI_VERSION}");
        return 0;
    }
    main_with_config_internal(&parsed.config, parsed.watch, false, stderr)
}

/// Shared execution entrypoint used by both [`main_ngc`] and [`main_xi18n`].
pub fn main_with_config(
    config: &ParsedConfiguration,
    watch: bool,
    stderr: &mut dyn Write,
) -> i32 {
    main_with_config_internal(config, watch, false, stderr)
}

fn main_with_config_internal(
    config: &ParsedConfiguration,
    watch: bool,
    block_on_watch: bool,
    stderr: &mut dyn Write,
) -> i32 {
    let fs = active_file_system();
    let base_path = infer_base_path(&config.ts_options, &*fs);
    let use_colors = config.ts_options.pretty == Tristate::True;

    if !config.errors.is_empty() {
        return report_errors_and_exit(&config.errors, Some(&base_path), use_colors, stderr);
    }

    if watch {
        let captured_err: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let captured_clone = Arc::clone(&captured_err);
        let base_clone = base_path.clone();
        let block_flag = block_on_watch;

        let watch_host: Arc<dyn PerformWatchHost> = Arc::new(
            FsPerformWatchHost::new(
                config.project.as_str().to_owned(),
                move |diags: &[NgDiagnostic]| {
                    let formatted =
                        format_diagnostics_with_base_path(diags, use_colors, Some(&base_clone));
                    if !formatted.is_empty() {
                        if block_flag {
                            eprint!("{formatted}");
                            let _ = std::io::stderr().flush();
                        } else {
                            let _ = captured_clone.lock().unwrap().write_all(formatted.as_bytes());
                        }
                    }
                },
                Some(config.ts_options.clone()),
                Some(config.ng_options.clone()),
            )
            .with_fs(Arc::clone(&fs)),
        );

        let handle = perform_watch_compilation(&watch_host);
        let code = exit_code_from_result(handle.first_compile_result());
        if !block_on_watch {
            let bytes = captured_err.lock().unwrap().clone();
            let _ = stderr.write_all(&bytes);
            handle.close();
            return code;
        }
        handle.wait();
        return code;
    }

    let result = perform_compilation(PerformCompilationOptions::from_config(config).with_fs(fs));
    report_errors_and_exit(&result.diagnostics, Some(&base_path), use_colors, stderr)
}

/// Helper returning `(exit_code, diagnostics)` without writing to `stderr`, mirroring
/// `mainDiagnosticsForTest` in `@angular/compiler-cli/src/main.ts`.
pub fn main_diagnostics_for_test(args: &[String]) -> (i32, Vec<NgDiagnostic>) {
    main_diagnostics_for_test_with_options(args, None, None, None, None)
}

/// Extended test entrypoint mirroring `main` / `mainDiagnosticsForTest` in
/// `@angular/compiler-cli/src/main.ts` with optional custom [`NgCompilerHost`] builder,
/// [`NgCustomTransformers`], incremental [`PriorCompilationState`] reuse slot, and
/// `modified_resource_files`!
#[allow(clippy::implicit_hasher)]
pub fn main_diagnostics_for_test_with_options(
    args: &[String],
    host_builder: Option<&dyn Fn(&ParsedConfiguration) -> NgCompilerHost>,
    custom_transformers: Option<NgCustomTransformers>,
    program_reuse: Option<&mut Option<PriorCompilationState>>,
    modified_resource_files: Option<rustc_hash::FxHashSet<String>>,
) -> (i32, Vec<NgDiagnostic>) {
    let mut ignored_reuse_prog = None;
    main_diagnostics_for_test_with_reuse_program(
        args,
        host_builder,
        custom_transformers,
        program_reuse,
        modified_resource_files,
        &mut ignored_reuse_prog,
    )
}

/// Extended test entrypoint that also captures `NgCompiler::get_current_program()` (`getReuseTsProgram()`).
#[allow(clippy::implicit_hasher)]
pub fn main_diagnostics_for_test_with_reuse_program(
    args: &[String],
    host_builder: Option<&dyn Fn(&ParsedConfiguration) -> NgCompilerHost>,
    custom_transformers: Option<NgCustomTransformers>,
    mut program_reuse: Option<&mut Option<PriorCompilationState>>,
    modified_resource_files: Option<rustc_hash::FxHashSet<String>>,
    last_reuse_program: &mut Option<&'static tsrs_compiler::Program>,
) -> (i32, Vec<NgDiagnostic>) {
    let parsed = read_ngc_command_line_and_configuration(args);
    if !parsed.config.errors.is_empty() {
        let code = exit_code_from_result(&parsed.config.errors);
        return (code, parsed.config.errors);
    }
    let mut opts = PerformCompilationOptions::from_config(&parsed.config);
    if let Some(build_host) = host_builder {
        opts = opts.with_host(build_host(&parsed.config));
    }
    if let Some(transformers) = custom_transformers {
        opts = opts.with_custom_transformers(transformers);
    }
    if let Some(mod_res) = modified_resource_files {
        opts = opts.with_modified_resource_files(mod_res);
    }
    if let Some(slot) = program_reuse.as_deref_mut()
        && let Some(prior) = slot.take()
    {
        opts = opts.with_prior_state(prior);
    }
    let res = perform_compilation(opts);
    let code = exit_code_from_result(&res.diagnostics);
    if let Some(compiler) = res.compiler {
        *last_reuse_program = Some(compiler.get_current_program());
        if let Some(slot) = program_reuse {
            *slot = Some(PriorCompilationState {
                program: compiler.program(),
                state: compiler.incremental_state(),
                versions: None,
                reuse_program: false,
            });
        }
    }
    (code, res.diagnostics)
}

///Unified `bins/ngrs` CLI dispatcher supporting BOTH:
/// - Explicit subcommands: `ngrs compile [project] ...`, `ngrs watch [project] ...`,
///   `ngrs xi18n [project] ...`
/// - Standard `ngc` flags directly: `ngrs [-p <path>] [-w] [--noEmit] [--outDir <dir>] ...`
pub fn run_cli(args: &[String], stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    match args.first().map(String::as_str) {
        Some("-h" | "--help" | "help") => {
            let _ = stdout.write_all(HELP_TEXT.as_bytes());
            0
        }
        Some("-v" | "-V" | "--version" | "version") => {
            let _ = writeln!(stdout, "ngrs {CLI_VERSION}");
            0
        }
        Some("compile") => {
            let rest = &args[1..];
            if rest.iter().any(|a| a == "-h" || a == "--help") {
                let _ = stdout.write_all(HELP_TEXT.as_bytes());
                return 0;
            }
            let parsed = read_ngc_command_line_and_configuration(rest);
            main_with_config_internal(&parsed.config, parsed.watch, true, stderr)
        }
        Some("watch") => {
            let rest = &args[1..];
            if rest.iter().any(|a| a == "-h" || a == "--help") {
                let _ = stdout.write_all(HELP_TEXT.as_bytes());
                return 0;
            }
            let parsed = read_ngc_command_line_and_configuration(rest);
            main_with_config_internal(&parsed.config, true, true, stderr)
        }
        Some("xi18n" | "extract-i18n") => {
            let rest = &args[1..];
            if rest.iter().any(|a| a == "-h" || a == "--help") {
                let _ = stdout.write_all(HELP_TEXT.as_bytes());
                return 0;
            }
            main_xi18n(rest, stderr)
        }
        _ => {
            let parsed = read_ngc_command_line_and_configuration(args);
            if parsed.help {
                let _ = stdout.write_all(HELP_TEXT.as_bytes());
                return 0;
            }
            if parsed.version {
                let _ = writeln!(stdout, "ngrs {CLI_VERSION}");
                return 0;
            }
            main_with_config_internal(&parsed.config, parsed.watch, true, stderr)
        }
    }
}

fn report_errors_and_exit(
    all_diagnostics: &[NgDiagnostic],
    base_path: Option<&str>,
    use_colors: bool,
    stderr: &mut dyn Write,
) -> i32 {
    let errors_and_warnings: Vec<NgDiagnostic> = all_diagnostics
        .iter()
        .filter(|d| d.category != NgDiagnosticCategory::Message)
        .cloned()
        .collect();

    if !errors_and_warnings.is_empty() {
        let formatted =
            format_diagnostics_with_base_path(&errors_and_warnings, use_colors, base_path);
        let _ = stderr.write_all(formatted.as_bytes());
    }

    exit_code_from_result(all_diagnostics)
}

fn split_long_flag(arg: &str) -> Option<(&str, Option<&str>)> {
    if !arg.starts_with("--") {
        return None;
    }
    match arg.split_once('=') {
        Some((flag, val)) => Some((flag, Some(val))),
        None => Some((arg, None)),
    }
}

fn take_flag_value(
    inline_val: Option<&str>,
    args: &[String],
    index: &mut usize,
) -> Option<String> {
    if let Some(v) = inline_val {
        return Some(v.to_owned());
    }
    let next = args.get(*index + 1)?;
    *index += 1;
    Some(next.clone())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::core::DEFAULT_ANGULAR_CORE_DTS;
    use crate::file_system::testing::MockFileSystemPosix;
    use crate::file_system::{AbsoluteFsPath, with_file_system};

    fn setup_cli_fs() -> Arc<dyn FileSystem> {
        let mock = MockFileSystemPosix::with_files(
            true,
            [
                (
                    "/workspace/node_modules/@angular/core/index.d.ts",
                    DEFAULT_ANGULAR_CORE_DTS,
                ),
                (
                    "/workspace/tsconfig.json",
                    r#"{
                        "compilerOptions": {
                            "target": "es2022",
                            "module": "esnext",
                            "moduleResolution": "bundler",
                            "experimentalDecorators": true,
                            "noLib": true,
                            "rootDir": "./src"
                        },
                        "files": ["src/card.component.ts"]
                    }"#,
                ),
                (
                    "/workspace/src/card.component.ts",
                    r#"
                    import { Component } from '@angular/core';

                    @Component({
                        selector: 'app-card',
                        template: '<section i18n="card greeting@@cardMsg">Card {{ title }}</section>',
                    })
                    export class CardComponent {
                        title = 'Ready';
                    }
                    "#,
                ),
            ],
        )
        .unwrap();
        let fs: Arc<dyn FileSystem> = Arc::new(mock);
        fs.chdir(&AbsoluteFsPath::new_unchecked("/workspace"));
        fs
    }

    #[test]
    fn cli_supports_ngc_flags_and_explicit_compile_and_xi18n_subcommands() {
        let fs = setup_cli_fs();

        with_file_system(Arc::clone(&fs), || {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();

            // 1. Direct `ngc` flags: `ngrs -p /workspace --noEmit`
            let code_no_emit = main_ngc(
                &[
                    "-p".to_owned(),
                    "/workspace".to_owned(),
                    "--noEmit".to_owned(),
                ],
                &mut stderr,
            );
            assert_eq!(code_no_emit, 0, "stderr: {}", String::from_utf8_lossy(&stderr));
            assert!(!fs.exists(&fs.resolve(&["/workspace/src/card.component.js"])));

            // 2. Explicit `compile` subcommand with `--outDir` and `--declaration`!
            let code_compile = run_cli(
                &[
                    "compile".to_owned(),
                    "/workspace".to_owned(),
                    "--outDir".to_owned(),
                    "/workspace/out".to_owned(),
                    "--declaration".to_owned(),
                ],
                &mut stdout,
                &mut stderr,
            );
            assert_eq!(code_compile, 0, "stderr: {}", String::from_utf8_lossy(&stderr));
            assert!(fs.exists(&fs.resolve(&["/workspace/out/card.component.js"])));
            assert!(fs.exists(&fs.resolve(&["/workspace/out/card.component.d.ts"])));

            // 3. Explicit `xi18n` subcommand with positional project + `--i18n-format` + `--out-file`!
            let code_xi18n = run_cli(
                &[
                    "xi18n".to_owned(),
                    "/workspace".to_owned(),
                    "--i18n-format".to_owned(),
                    "xlf2".to_owned(),
                    "--out-file".to_owned(),
                    "bundle.xlf2".to_owned(),
                ],
                &mut stdout,
                &mut stderr,
            );
            assert_eq!(code_xi18n, 0, "stderr: {}", String::from_utf8_lossy(&stderr));
            let bundle = fs
                .read_file(&fs.resolve(&["/workspace/bundle.xlf2"]))
                .unwrap();
            assert!(bundle.contains("id=\"cardMsg\""));

            // 4. `--help` and `--version`
            stdout.clear();
            assert_eq!(run_cli(&["--help".to_owned()], &mut stdout, &mut stderr), 0);
            assert!(String::from_utf8_lossy(&stdout).contains("ngrs — Angular Compiler CLI"));

            stdout.clear();
            assert_eq!(
                run_cli(&["--version".to_owned()], &mut stdout, &mut stderr),
                0
            );
            assert!(String::from_utf8_lossy(&stdout).contains("ngrs "));
        });
    }

    #[test]
    fn cli_returns_exit_code_1_and_formats_diagnostics_on_broken_project() {
        let fs = setup_cli_fs();
        fs.write_file(
            &fs.resolve(&["/workspace/src/card.component.ts"]),
            br"
            import { Component } from '@angular/core';
            export class PlainClass {}
            @Component({
                selector: 'app-card',
                imports: [PlainClass],
                template: '<div></div>',
            })
            export class CardComponent {}
            ",
            false,
        )
        .unwrap();

        with_file_system(Arc::clone(&fs), || {
            let mut stderr = Vec::new();
            let code = main_ngc(&["-p".to_owned(), "/workspace".to_owned()], &mut stderr);
            assert_eq!(code, 1);
            let err_text = String::from_utf8_lossy(&stderr);
            assert!(err_text.contains("NG2012"), "stderr:\n{err_text}");
        });
    }
}
