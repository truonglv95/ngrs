//! Command-line argument parsing and entrypoints (`main_ngc`, `main_xi18n`, `main_link`,
//! `run_cli`).
//!
//! 1:1 port of `@angular/compiler-cli/src/main.ts` extended with explicit `ngrs` subcommands
//! (`ngrs compile`, `ngrs watch`, `ngrs xi18n`, `ngrs link`) alongside drop-in `ngc` flag
//! compatibility!

use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use tsrs_core::{CompilerOptions, Tristate};
use tsrs_tsoptions::parse_command_line;

use crate::core::{NgCompilerHost, NgCompilerOptions, NgCustomTransformers};
use crate::diagnostics::{NgDiagnostic, NgDiagnosticCategory};
use crate::extract_i18n::main_xi18n;
use crate::file_system::{AbsoluteFsPath, FileSystem, NgtscCompilerHost, ReadonlyFileSystem};
use crate::linker::{
    LinkerPluginOptions, UnknownDeclarationVersionHandling, link_file as link_ivy_file,
    needs_linking,
};
use crate::logging::{Logger, MockLogger};
use crate::perform_compile::{
    EmitFlags, ParsedConfiguration, PerformCompilationOptions, PriorCompilationState,
    active_file_system, exit_code_from_result, format_diagnostics_with_base_path, infer_base_path,
    parse_i18n_translation_action, perform_compilation, read_configuration_with_fs,
};
use crate::perform_watch::{FsPerformWatchHost, PerformWatchHost, perform_watch_compilation};

/// Version string reported by `ngrs --version`.
pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

static FAST_CLI_PROCESS_MODE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Returns `true` when running inside the standalone `bins/ngrs` CLI process mode.
#[inline]
pub fn is_fast_cli_process_mode() -> bool {
    FAST_CLI_PROCESS_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Enables `tsrs` fast multi-core checker scheduling (`Locality` assignment, full core count up to
/// 16 checkers, and `lazymembers`) and optionally lazy `.d.ts` member list parsing/binding for CLI
/// builds. Call once at process startup before constructing any `tsrs_compiler::Program`.
pub fn enable_fast_cli_mode(enable_lazy_dts: bool) {
    FAST_CLI_PROCESS_MODE.store(true, std::sync::atomic::Ordering::Relaxed);
    tsrs_core::fast::set_enabled(true);
    if enable_lazy_dts {
        tsrs_compiler::enable_lazy_dts();
    }
}

const HELP_TEXT: &str = "\
ngrs — Angular Compiler CLI in Rust (1:1 port of @angular/compiler-cli)

USAGE:
  ngrs [OPTIONS]
  ngrs new <PROJECT_NAME> [--bun] [--ssr] [--zoneless] [--style css|scss]
  ngrs init [PROJECT] [--dry-run] [--bun] [--lint]
  ngrs build [PROJECT] [-c|--configuration <NAME>] [--analyze] [BUILD_OPTIONS]
  ngrs serve [PROJECT] [-c|--configuration <NAME>] [SERVE_OPTIONS]
  ngrs test [PROJECT] [TEST_OPTIONS]
  ngrs generate|g <SCHEMATIC> <NAME> [OPTIONS]
  ngrs lint [PROJECT] [-p <TSCONFIG>] [--fix] [--format stylish|json|sarif]
  ngrs migrate <SCHEMATIC> [--dry-run] [--runner vitest|bun]
  ngrs fmt [FILES_OR_DIRS...] [--check] [--write] [--print-width <N>]
  ngrs lsp [--stdio]
  ngrs cache <info|clean|compact> [--namespace <NS>] [--json]
  ngrs compile [PROJECT] [OPTIONS]
  ngrs watch [PROJECT] [OPTIONS]
  ngrs xi18n [PROJECT] [XI18N_OPTIONS]
  ngrs link <INPUT_FILE_OR_DIR> [-o <OUTPUT_FILE_OR_DIR>] [--source-map]

SUBCOMMANDS:
  new       Create a new Angular workspace configured with @ngrs/build
  init      Configure angular.json targets to use @ngrs/build (same as `ng add @ngrs/build`)
  build     Build an Angular application or library from angular.json via @ngrs/build
  serve     Start the development server for an angular.json project with HMR
  test      Run Angular unit tests with Vitest or Bun Test
  generate  Scaffold Angular standalone components, services, pipes, directives, guards, interceptors
  lint      Run the zero-ESLint native Rust Angular component & template linter
  migrate   Run bulk Rust AST codemods (signals, inject, control-flow, standalone, unit-test)
  fmt       Format Angular HTML & Control-Flow templates (standalone .html and inline .ts)
  lsp       Start the 100% Rust Angular Language Server over stdio
  cache     Inspect, clean, or compact the binary .angular/cache/ngrs-cache.bin store
  compile   Compile an Angular TypeScript project (default when no subcommand is given)
  watch     Compile an Angular project and watch for file changes
  xi18n     Extract i18n messages from Angular templates into xlf, xlf2, or xmb
  link      Link partially compiled Angular Ivy JS/MJS declarations (ɵɵngDeclare* -> ɵɵdefine*)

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
  -o, --output <PATH>                  Output file or directory (for `ngrs link`; defaults to in-place)
      --source-map                     Emit Source Map v3 (.map) files (for `ngrs link` and `ngrs compile`)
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
    main_with_config_internal(&parsed.config, parsed.watch, false, false, stderr)
}

/// Shared execution entrypoint used by both [`main_ngc`] and [`main_xi18n`].
pub fn main_with_config(
    config: &ParsedConfiguration,
    watch: bool,
    stderr: &mut dyn Write,
) -> i32 {
    main_with_config_internal(config, watch, false, false, stderr)
}

fn main_with_config_internal(
    config: &ParsedConfiguration,
    watch: bool,
    block_on_watch: bool,
    forget_on_exit: bool,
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

    let mut compile_opts = PerformCompilationOptions::from_config(config)
        .with_fs(fs)
        .with_one_shot(forget_on_exit);
    if compile_opts.ts_options.single_threaded == Tristate::Unknown {
        compile_opts.ts_options.single_threaded = Tristate::False;
        compile_opts.ng_options.ts_options = tsrs_core::P::new(compile_opts.ts_options.clone());
    }
    let result = perform_compilation(compile_opts);
    let code = report_errors_and_exit(&result.diagnostics, Some(&base_path), use_colors, stderr);
    if forget_on_exit {
        if is_fast_cli_process_mode() {
            let _ = stderr.flush();
            let _ = std::io::stdout().flush();
            std::process::exit(code);
        }
        std::mem::forget(result);
    }
    code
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

/// Unified `bins/ngrs` CLI dispatcher supporting BOTH:
/// - Explicit subcommands: `ngrs build [project] ...`, `ngrs serve [project] ...`,
///   `ngrs compile [project] ...`, `ngrs watch [project] ...`,
///   `ngrs xi18n [project] ...`, `ngrs link <input-file-or-dir> [-o <output-file-or-dir>] [--source-map]`
/// - Standard `ngc` flags directly: `ngrs [-p <path>] [-w] [--noEmit] [--outDir <dir>] ...`
pub fn run_cli(args: &[String], stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    run_cli_internal(args, stdout, stderr, false)
}

/// Variant of [`run_cli`] used by the standalone `bins/ngrs` executable right before
/// `std::process::exit`, skipping redundant AST destructor traversal at process teardown.
pub fn run_cli_for_process(args: &[String], stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    run_cli_internal(args, stdout, stderr, true)
}

fn run_cli_internal(
    args: &[String],
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    forget_on_exit: bool,
) -> i32 {
    match args.first().map(String::as_str) {
        Some("build" | "serve" | "test" | "init") => delegate_ngrs_build(args, stderr),
        Some("link") => main_link(&args[1..], stdout, stderr),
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
            main_with_config_internal(&parsed.config, parsed.watch, true, forget_on_exit, stderr)
        }
        Some("watch") => {
            let rest = &args[1..];
            if rest.iter().any(|a| a == "-h" || a == "--help") {
                let _ = stdout.write_all(HELP_TEXT.as_bytes());
                return 0;
            }
            let parsed = read_ngc_command_line_and_configuration(rest);
            main_with_config_internal(&parsed.config, true, true, false, stderr)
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
            main_with_config_internal(&parsed.config, parsed.watch, true, forget_on_exit, stderr)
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

// ============================================================================
// `ngrs build` & `ngrs serve` Delegation (`@ngrs/build`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum NgrsBuildLauncher {
    NodeScript(std::path::PathBuf),
    PathBinary(std::path::PathBuf),
}

fn find_script_in_ancestors(start: &Path) -> Option<std::path::PathBuf> {
    const RELATIVE_CANDIDATES: &[&str] = &[
        "packages/build/bin/ngrs.mjs",
        "node_modules/@ngrs/build/bin/ngrs.mjs",
        "lib/node_modules/@ngrs/build/bin/ngrs.mjs",
        "ngrs.mjs",
        "packages/build/bin/ngrs-build.mjs",
        "node_modules/@ngrs/build/bin/ngrs-build.mjs",
        "lib/node_modules/@ngrs/build/bin/ngrs-build.mjs",
        "ngrs-build.mjs",
    ];
    for ancestor in start.ancestors().take(8) {
        for rel in RELATIVE_CANDIDATES {
            let candidate = ancestor.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_binary_on_path(bin_name: &str) -> Option<std::path::PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["cmd", "exe", "bat"] {
                let with_ext = dir.join(format!("{bin_name}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

fn resolve_ngrs_build_launcher() -> Option<NgrsBuildLauncher> {
    if let Some(override_bin) = std::env::var_os("NGRS_BUILD_BIN") {
        let path = std::path::PathBuf::from(override_bin);
        if path.is_file() {
            let is_js = path.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("mjs")
                    || ext.eq_ignore_ascii_case("js")
                    || ext.eq_ignore_ascii_case("cjs")
            });
            return Some(if is_js {
                NgrsBuildLauncher::NodeScript(path)
            } else {
                NgrsBuildLauncher::PathBinary(path)
            });
        }
    }

    if let Ok(cwd) = std::env::current_dir()
        && let Some(script) = find_script_in_ancestors(&cwd)
    {
        return Some(NgrsBuildLauncher::NodeScript(script));
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent()
            && let Some(script) = find_script_in_ancestors(parent)
        {
            return Some(NgrsBuildLauncher::NodeScript(script));
        }
        if let Ok(canon_exe) = std::fs::canonicalize(&exe_path)
            && let Some(parent) = canon_exe.parent()
            && let Some(script) = find_script_in_ancestors(parent)
        {
            return Some(NgrsBuildLauncher::NodeScript(script));
        }
    }

    let manifest_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(script) = find_script_in_ancestors(manifest_root) {
        return Some(NgrsBuildLauncher::NodeScript(script));
    }

    find_binary_on_path("ngrs-build").map(NgrsBuildLauncher::PathBinary)
}

fn build_ngrs_build_command(args: &[String], stderr: &mut dyn Write) -> Option<std::process::Command> {
    let Some(launcher) = resolve_ngrs_build_launcher() else {
        let sub = args.first().map_or("build", String::as_str);
        let _ = writeln!(
            stderr,
            "error: Could not locate '@ngrs/build' CLI ('packages/build/bin/ngrs-build.mjs' or 'ngrs-build' on PATH) to run 'ngrs {sub}'."
        );
        return None;
    };

    let mut cmd = match launcher {
        NgrsBuildLauncher::NodeScript(script_path) => {
            let node_bin = std::env::var_os("NODE").unwrap_or_else(|| "node".into());
            let mut c = std::process::Command::new(node_bin);
            c.arg(script_path);
            c
        }
        NgrsBuildLauncher::PathBinary(bin_path) => std::process::Command::new(bin_path),
    };

    cmd.args(args)
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());
    Some(cmd)
}

/// Replaces the current process image on Unix (`execvp`) when invoked as `ngrs build` or
/// `ngrs serve` from the standalone `bins/ngrs` binary so `SIGTERM`/`SIGINT` reach `ngrs-build`
/// directly without an intermediate wrapper process. Falls back to child-process execution on
/// non-Unix platforms.
pub fn try_exec_ngrs_build(args: &[String], stderr: &mut dyn Write) -> Option<i32> {
    if !matches!(
        args.first().map(String::as_str),
        Some(
            "build"
                | "b"
                | "serve"
                | "s"
                | "dev"
                | "test"
                | "t"
                | "init"
                | "new"
                | "n"
                | "generate"
                | "g"
                | "cache"
                | "extract-i18n"
        )
    ) {
        return None;
    }
    let Some(mut cmd) = build_ngrs_build_command(args, stderr) else {
        return Some(1);
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = cmd.exec();
        let _ = writeln!(
            stderr,
            "error: Failed to exec '@ngrs/build' process: {err}"
        );
        Some(1)
    }
    #[cfg(not(unix))]
    {
        let _ = cmd;
        Some(delegate_ngrs_build(args, stderr))
    }
}

fn delegate_ngrs_build(args: &[String], stderr: &mut dyn Write) -> i32 {
    let Some(mut cmd) = build_ngrs_build_command(args, stderr) else {
        return 1;
    };

    match cmd.status() {
        Ok(status) => {
            if let Some(code) = status.code() {
                code
            } else {
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    status.signal().map_or(1, |sig| 128 + sig)
                }
                #[cfg(not(unix))]
                {
                    1
                }
            }
        }
        Err(err) => {
            let _ = writeln!(
                stderr,
                "error: Failed to spawn '@ngrs/build' process: {err}"
            );
            1
        }
    }
}

// ============================================================================
// `ngrs link` Subcommand Implementation
// ============================================================================

/// Executes `ngrs link <input-file-or-dir> [-o <output-file-or-dir>] [--source-map]`.
pub fn main_link(args: &[String], stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    let mut input_arg: Option<String> = None;
    let mut output_arg: Option<String> = None;
    let mut emit_source_map = false;
    let mut linker_jit_mode = false;
    let mut version_handling: Option<UnknownDeclarationVersionHandling> = None;

    let mut i = 0;
    while i < args.len() {
        let raw = args[i].as_str();
        match raw {
            "-h" | "--help" => {
                let _ = stdout.write_all(HELP_TEXT.as_bytes());
                return 0;
            }
            "-o" => {
                let Some(next) = args.get(i + 1) else {
                    let _ = writeln!(stderr, "error: Missing value for '-o' in 'ngrs link'.");
                    return 1;
                };
                output_arg = Some(next.clone());
                i += 2;
                continue;
            }
            "--source-map" | "--sourceMap" | "--source-map=true" | "--sourceMap=true" => {
                emit_source_map = true;
                i += 1;
                continue;
            }
            "--no-source-map" | "--source-map=false" | "--sourceMap=false" => {
                emit_source_map = false;
                i += 1;
                continue;
            }
            "--jit" | "--linker-jit-mode" | "--linkerJitMode" => {
                linker_jit_mode = true;
                i += 1;
                continue;
            }
            _ => {}
        }

        if let Some((flag, inline_val)) = split_long_flag(raw) {
            match flag {
                "--output" | "--out" | "--outDir" | "--out-dir" => {
                    let Some(val) = take_flag_value(inline_val, args, &mut i) else {
                        let _ = writeln!(stderr, "error: Missing value for '{flag}' in 'ngrs link'.");
                        return 1;
                    };
                    output_arg = Some(val);
                    i += 1;
                    continue;
                }
                "--unknown-declaration-version-handling"
                | "--unknownDeclarationVersionHandling" => {
                    let Some(val) = take_flag_value(inline_val, args, &mut i) else {
                        let _ = writeln!(stderr, "error: Missing value for '{flag}' in 'ngrs link'.");
                        return 1;
                    };
                    match val.trim().to_ascii_lowercase().as_str() {
                        "ignore" => version_handling = Some(UnknownDeclarationVersionHandling::Ignore),
                        "warn" => version_handling = Some(UnknownDeclarationVersionHandling::Warn),
                        "error" => version_handling = Some(UnknownDeclarationVersionHandling::Error),
                        other => {
                            let _ = writeln!(
                                stderr,
                                "error: Invalid value '{other}' for '{flag}'. Expected 'ignore', 'warn', or 'error'."
                            );
                            return 1;
                        }
                    }
                    i += 1;
                    continue;
                }
                _ => {
                    let _ = writeln!(stderr, "error: Unknown option '{raw}' for 'ngrs link'.");
                    return 1;
                }
            }
        }

        if raw.starts_with('-') {
            let _ = writeln!(stderr, "error: Unknown option '{raw}' for 'ngrs link'.");
            return 1;
        }

        if input_arg.is_none() {
            input_arg = Some(args[i].clone());
            i += 1;
        } else {
            let _ = writeln!(
                stderr,
                "error: Unexpected extra positional argument '{raw}' for 'ngrs link'."
            );
            return 1;
        }
    }

    let Some(input_raw) = input_arg else {
        let _ = writeln!(
            stderr,
            "error: Missing required <input-file-or-dir> argument for 'ngrs link'."
        );
        return 1;
    };

    let fs = active_file_system();
    let input_abs = fs.resolve(&[input_raw.as_str()]);
    let Ok(input_stat) = fs.stat(&input_abs) else {
        let _ = writeln!(
            stderr,
            "error: Input path '{}' does not exist.",
            input_abs.as_str()
        );
        return 1;
    };

    let logger = Arc::new(MockLogger::new());
    let readonly_fs: Arc<dyn ReadonlyFileSystem> = Arc::clone(&fs) as Arc<dyn ReadonlyFileSystem>;
    let mut plugin_opts =
        LinkerPluginOptions::new(readonly_fs, Arc::clone(&logger) as Arc<dyn Logger>);
    plugin_opts.source_mapping = Some(emit_source_map);
    plugin_opts.linker_jit_mode = Some(linker_jit_mode);
    plugin_opts.unknown_declaration_version_handling = version_handling;

    let status = if input_stat.is_directory() {
        let out_dir = output_arg
            .as_deref()
            .map_or_else(|| input_abs.clone(), |o| fs.resolve(&[o]));
        link_directory_tree(&*fs, &input_abs, &out_dir, emit_source_map, &plugin_opts, stderr)
    } else {
        let out_file = match output_arg.as_deref() {
            None => input_abs.clone(),
            Some(out_raw) => {
                let candidate = fs.resolve(&[out_raw]);
                if fs.exists(&candidate) && fs.stat(&candidate).is_ok_and(|s| s.is_directory()) {
                    let parent = fs.dirname_str(input_abs.as_str());
                    let base = fs.relative_str(&parent, input_abs.as_str());
                    fs.resolve(&[candidate.as_str(), base.as_str()])
                } else {
                    candidate
                }
            }
        };
        link_one_file(&*fs, &input_abs, &out_file, emit_source_map, &plugin_opts, stderr)
            .map(|_| ())
    };

    flush_mock_logger_warnings(&logger, stderr);

    match status {
        Ok(()) => 0,
        Err(()) => 1,
    }
}

fn flush_mock_logger_warnings(logger: &MockLogger, stderr: &mut dyn Write) {
    let logs = logger.logs();
    for warn_parts in logs.warn {
        let _ = writeln!(stderr, "warning: {}", warn_parts.join(" "));
    }
    for err_parts in logs.error {
        let _ = writeln!(stderr, "error: {}", err_parts.join(" "));
    }
}

fn is_linkable_js_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".d.ts") || lower.ends_with(".d.mts") || lower.ends_with(".d.cts") {
        return false;
    }
    Path::new(path).extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("js")
            || ext.eq_ignore_ascii_case("mjs")
            || ext.eq_ignore_ascii_case("cjs")
    })
}

fn collect_files_recursively(
    fs: &dyn FileSystem,
    dir: &AbsoluteFsPath,
    out: &mut Vec<AbsoluteFsPath>,
) -> Result<(), String> {
    let mut entries = fs.readdir(dir).map_err(|e| e.to_string())?;
    entries.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    for seg in entries {
        let child = fs.resolve(&[dir.as_str(), seg.as_str()]);
        let stat = fs.stat(&child).map_err(|e| e.to_string())?;
        if stat.is_directory() {
            collect_files_recursively(fs, &child, out)?;
        } else if stat.is_file() {
            out.push(child);
        }
    }
    Ok(())
}

fn link_directory_tree(
    fs: &dyn FileSystem,
    in_dir: &AbsoluteFsPath,
    out_dir: &AbsoluteFsPath,
    emit_source_map: bool,
    plugin_opts: &LinkerPluginOptions,
    stderr: &mut dyn Write,
) -> Result<(), ()> {
    let mut files = Vec::new();
    if let Err(e) = collect_files_recursively(fs, in_dir, &mut files) {
        let _ = writeln!(
            stderr,
            "error: Failed to read directory '{}': {e}",
            in_dir.as_str()
        );
        return Err(());
    }

    let in_place = in_dir.as_str() == out_dir.as_str();
    let mut written_maps: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut js_files: Vec<(AbsoluteFsPath, AbsoluteFsPath)> = Vec::new();
    let mut non_js_files: Vec<(AbsoluteFsPath, AbsoluteFsPath)> = Vec::new();

    for src_file in files {
        let rel = fs.relative_str(in_dir.as_str(), src_file.as_str());
        let dst_file = fs.resolve(&[out_dir.as_str(), rel.as_str()]);
        if is_linkable_js_file(src_file.as_str()) {
            js_files.push((src_file, dst_file));
        } else if !in_place {
            non_js_files.push((src_file, dst_file));
        }
    }

    if js_files.len() > 1 {
        use rayon::prelude::*;
        let outcomes: Vec<(Result<Option<String>, ()>, Vec<u8>)> =
            crate::worker_pool().install(|| {
                js_files
                    .par_iter()
                    .map(|(src_file, dst_file)| {
                        tsrs_ast::use_id_blocks();
                        let mut buf = Vec::new();
                        let res = link_one_file(
                            fs,
                            src_file,
                            dst_file,
                            emit_source_map,
                            plugin_opts,
                            &mut buf,
                        );
                        (res, buf)
                    })
                    .collect()
            });
        for (res, err_bytes) in outcomes {
            if !err_bytes.is_empty() {
                let _ = stderr.write_all(&err_bytes);
            }
            if let Some(map_path) = res? {
                written_maps.insert(map_path);
            }
        }
    } else {
        for (src_file, dst_file) in js_files {
            if let Some(map_path) =
                link_one_file(fs, &src_file, &dst_file, emit_source_map, plugin_opts, stderr)?
            {
                written_maps.insert(map_path);
            }
        }
    }

    for (src_file, dst_file) in non_js_files {
        if written_maps.contains(dst_file.as_str()) {
            continue;
        }
        let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(dst_file.as_str()));
        if let Err(e) = fs.ensure_dir(&parent).and_then(|()| fs.copy_file(&src_file, &dst_file)) {
            let _ = writeln!(
                stderr,
                "error: Failed to copy '{}' to '{}': {e}",
                src_file.as_str(),
                dst_file.as_str()
            );
            return Err(());
        }
    }

    Ok(())
}

/// Links a single file from `src_path` to `dst_path`, returning `Ok(Some(map_path))` when a `.map`
/// file was written alongside `dst_path`.
fn link_one_file(
    fs: &dyn FileSystem,
    src_path: &AbsoluteFsPath,
    dst_path: &AbsoluteFsPath,
    emit_source_map: bool,
    plugin_opts: &LinkerPluginOptions,
    stderr: &mut dyn Write,
) -> Result<Option<String>, ()> {
    let source = match fs.read_file(src_path) {
        Ok(text) => text,
        Err(e) => {
            let _ = writeln!(
                stderr,
                "error: Failed to read '{}': {e}",
                src_path.as_str()
            );
            return Err(());
        }
    };

    let in_place = src_path.as_str() == dst_path.as_str();
    if !needs_linking(src_path.as_str(), &source) && !source.contains("\\u0275") {
        if !in_place {
            write_output_text(fs, dst_path, &source, stderr)?;
        }
        return Ok(None);
    }

    let linked = match link_ivy_file(src_path.as_str(), &source, plugin_opts) {
        Ok(res) => res,
        Err(err) => {
            let _ = writeln!(stderr, "{err}");
            return Err(());
        }
    };

    if !linked.has_linked_declarations {
        if !in_place {
            write_output_text(fs, dst_path, &source, stderr)?;
        }
        return Ok(None);
    }

    let mut final_code = linked.code;
    let mut written_map_path = None;

    if emit_source_map && let Some(mut map) = linked.map {
        let dst_dir = fs.dirname_str(dst_path.as_str());
        let dst_basename = fs.relative_str(&dst_dir, dst_path.as_str()).into_string();
        map.file = Some(dst_basename.clone());
        let map_filename = format!("{dst_basename}.map");
        let map_abs = fs.resolve(&[dst_dir.as_str(), map_filename.as_str()]);

        if !final_code.contains("sourceMappingURL=") {
            if !final_code.ends_with('\n') {
                final_code.push('\n');
            }
            final_code.push_str("//# sourceMappingURL=");
            final_code.push_str(&map_filename);
            final_code.push('\n');
        }

        write_output_text(fs, &map_abs, &map.to_json(), stderr)?;
        written_map_path = Some(map_abs.into_string());
    }

    write_output_text(fs, dst_path, &final_code, stderr)?;
    Ok(written_map_path)
}

fn write_output_text(
    fs: &dyn FileSystem,
    dst_path: &AbsoluteFsPath,
    content: &str,
    stderr: &mut dyn Write,
) -> Result<(), ()> {
    let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(dst_path.as_str()));
    if let Err(e) = fs
        .ensure_dir(&parent)
        .and_then(|()| fs.write_file(dst_path, content.as_bytes(), false))
    {
        let _ = writeln!(
            stderr,
            "error: Failed to write '{}': {e}",
            dst_path.as_str()
        );
        return Err(());
    }
    Ok(())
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

    #[test]
    fn cli_link_subcommand_links_files_and_directories_with_optional_source_maps() {
        let fs = setup_cli_fs();
        fs.write_file(
            &fs.resolve(&["/workspace/tsconfig.partial.json"]),
            br#"{
                "extends": "./tsconfig.json",
                "compilerOptions": {
                    "outDir": "./dist-partial",
                    "declaration": true,
                    "sourceMap": true
                },
                "angularCompilerOptions": {
                    "compilationMode": "partial"
                }
            }"#,
            false,
        )
        .unwrap();

        with_file_system(Arc::clone(&fs), || {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();

            // 1. Emit partial Ivy library to `/workspace/dist-partial`
            let code_partial = run_cli(
                &[
                    "-p".to_owned(),
                    "/workspace/tsconfig.partial.json".to_owned(),
                ],
                &mut stdout,
                &mut stderr,
            );
            assert_eq!(
                code_partial,
                0,
                "stderr: {}",
                String::from_utf8_lossy(&stderr)
            );
            let partial_js = fs
                .read_file(&fs.resolve(&["/workspace/dist-partial/card.component.js"]))
                .unwrap();
            assert!(partial_js.contains("ɵɵngDeclareComponent"));

            // 2. Link directory into `-o /workspace/dist-linked --source-map`
            let code_link_dir = run_cli(
                &[
                    "link".to_owned(),
                    "/workspace/dist-partial".to_owned(),
                    "-o".to_owned(),
                    "/workspace/dist-linked".to_owned(),
                    "--source-map".to_owned(),
                ],
                &mut stdout,
                &mut stderr,
            );
            assert_eq!(
                code_link_dir,
                0,
                "stderr: {}",
                String::from_utf8_lossy(&stderr)
            );
            let linked_js = fs
                .read_file(&fs.resolve(&["/workspace/dist-linked/card.component.js"]))
                .unwrap();
            assert!(linked_js.contains("ɵɵdefineComponent"));
            assert!(!linked_js.contains("ɵɵngDeclareComponent"));
            assert!(linked_js.contains("//# sourceMappingURL=card.component.js.map"));
            assert!(fs.exists(&fs.resolve(&["/workspace/dist-linked/card.component.js.map"])));
            assert!(fs.exists(&fs.resolve(&["/workspace/dist-linked/card.component.d.ts"])));

            // 3. Link single file in-place without `--source-map`
            let code_link_inplace = run_cli(
                &[
                    "link".to_owned(),
                    "/workspace/dist-partial/card.component.js".to_owned(),
                ],
                &mut stdout,
                &mut stderr,
            );
            assert_eq!(code_link_inplace, 0);
            let inplace_js = fs
                .read_file(&fs.resolve(&["/workspace/dist-partial/card.component.js"]))
                .unwrap();
            assert!(inplace_js.contains("ɵɵdefineComponent"));
            assert!(!inplace_js.contains("ɵɵngDeclareComponent"));

            // 4. Error handling on missing input argument / nonexistent path
            stderr.clear();
            assert_eq!(run_cli(&["link".to_owned()], &mut stdout, &mut stderr), 1);
            assert!(String::from_utf8_lossy(&stderr).contains("Missing required"));

            stderr.clear();
            assert_eq!(
                run_cli(
                    &["link".to_owned(), "/workspace/does-not-exist.js".to_owned()],
                    &mut stdout,
                    &mut stderr,
                ),
                1
            );
            assert!(String::from_utf8_lossy(&stderr).contains("does not exist"));
        });
    }

    #[test]
    fn cli_build_and_serve_delegate_to_node_script_preserving_exit_code() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "ngrs_cli_delegate_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let mock_script = tmp_dir.join("mock-ngrs-build.mjs");
        let args_out = tmp_dir.join("forwarded-args.json");
        std::fs::write(
            &mock_script,
            format!(
                "import fs from 'node:fs';\nfs.writeFileSync({:?}, JSON.stringify(process.argv.slice(2)));\nprocess.exit(process.argv.includes('--fail-test') ? 7 : 0);\n",
                args_out.to_string_lossy()
            ),
        )
        .unwrap();

        // SAFETY: Scoped test-only override for `NGRS_BUILD_BIN`.
        unsafe {
            std::env::set_var("NGRS_BUILD_BIN", &mock_script);
        }

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code_ok = run_cli(
            &[
                "build".to_owned(),
                "demo-app".to_owned(),
                "-c".to_owned(),
                "production".to_owned(),
            ],
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(code_ok, 0);
        let recorded = std::fs::read_to_string(&args_out).unwrap();
        assert_eq!(recorded, r#"["build","demo-app","-c","production"]"#);

        let code_fail = run_cli(
            &["serve".to_owned(), "--fail-test".to_owned()],
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(code_fail, 7);

        unsafe {
            std::env::remove_var("NGRS_BUILD_BIN");
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
