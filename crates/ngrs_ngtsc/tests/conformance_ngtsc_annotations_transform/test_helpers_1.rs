//! Shared single-threaded, `no_lib` TypeScript `Program` & custom-transformer JS/DTS emit helpers
//! for `translator` and `transform` 1:1 conformance tests.

use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use ngrs_ngtsc::diagnostics::NgDiagnostic;
use ngrs_ngtsc::transform::emit_transformed_js_with_program;
use tsrs_ast::SourceFile;
use tsrs_compiler::{
    Context, EmitOnly, EmitOptions, Program, ProgramOptions, WriteFileData, new_compiler_host,
    new_program,
};
use tsrs_core::tspath::ComparePathsOptions;
use tsrs_core::{CompilerOptions, P, Tristate};
use tsrs_printer::EmitContext;
use tsrs_tsoptions::new_parsed_command_line;
use tsrs_vfs::{FS, bundled, vfstest};

/// Strips leading whitespace on every line (including blank lines), mirroring JavaScript's
/// `text.replace(/^\s+/gm, '')` (`omitLeadingWhitespace` in Angular's translator and JIT specs).
pub fn omit_leading_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at_line_start = true;
    for ch in text.chars() {
        if at_line_start {
            if ch.is_whitespace() {
                continue;
            }
            at_line_start = false;
            out.push(ch);
        } else {
            out.push(ch);
            if ch == '\n' || ch == '\r' {
                at_line_start = true;
            }
        }
    }
    out
}

/// Alias for [`omit_leading_whitespace`] matching `dedent` in `downlevel_decorators_transform_spec.ts`.
#[inline]
pub fn dedent(text: &str) -> String {
    omit_leading_whitespace(text)
}

/// Creates a single-threaded, `no_lib` `tsrs_compiler::Program` over an in-memory VFS.
///
/// Always enforces `no_lib: Tristate::True` and `single_threaded: Tristate::True` on both
/// `CompilerOptions` and `ProgramOptions`.
pub fn create_vfs_program(
    files: &IndexMap<String, String>,
    root_names: Vec<String>,
    mut options: CompilerOptions,
    case_sensitive: bool,
) -> &'static Program {
    options.no_lib = Tristate::True;
    options.single_threaded = Tristate::True;

    let vfs = vfstest::from_map(
        files.iter().map(|(k, v)| (k.as_str(), v.as_str())),
        case_sensitive,
    );
    let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));

    let opts = P::new(options);
    let cmd = P::new(new_parsed_command_line(
        opts,
        root_names,
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: case_sensitive,
            current_directory: "/".to_owned(),
        },
    ));
    let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
    let mut prog_opts = ProgramOptions::new(cmd, host);
    prog_opts.single_threaded = Tristate::True;
    prog_opts.canonical_diagnostics = false;
    new_program(prog_opts)
}

/// Emits JS (via [`emit_transformed_js_with_program`] after running custom AST pre-transformers)
/// and optionally `.d.ts` (when `declaration: true` on `program.options()`), collecting any
/// declaration emit diagnostics into `diagnostics`.
pub fn emit_file_with_pre_transformed_sf(
    program: &'static Program,
    original_sf: P<SourceFile>,
    transformed_sf: P<SourceFile>,
    emit_ctx: P<EmitContext>,
    diagnostics: &mut Vec<NgDiagnostic>,
) -> (String, Option<String>) {
    let js_output = emit_transformed_js_with_program(program, transformed_sf, emit_ctx);

    let mut dts_output: Option<String> = None;
    if program.options().get_emit_declarations() {
        let captured: Mutex<Option<String>> = Mutex::new(None);
        let write_cb = |file_name: &str, text: &str, _data: &mut WriteFileData| -> Result<(), String> {
            if file_name.ends_with(".d.ts") {
                *captured.lock().unwrap() = Some(text.to_owned());
            }
            Ok(())
        };
        let dts_res = program.emit(
            &Context::default(),
            &EmitOptions {
                target_source_files: Some(vec![original_sf]),
                emit_only: EmitOnly::EmitOnlyDts,
                force_emit: true,
                write_file: Some(&write_cb),
            },
        );
        for &d in &dts_res.diagnostics {
            diagnostics.push(NgDiagnostic::from_ts_diagnostic(d));
        }
        dts_output = captured.into_inner().unwrap();
    }

    (js_output, dts_output)
}
