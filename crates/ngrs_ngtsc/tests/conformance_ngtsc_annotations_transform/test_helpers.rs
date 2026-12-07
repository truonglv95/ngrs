//! Shared single-threaded, `no_lib` TypeScript `Program`, VFS, and AST lookup helpers
//! for `translator`, `transform`, `annotations`, and `core` conformance specs.

use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use ngrs_ngtsc::diagnostics::NgDiagnostic;
use ngrs_ngtsc::file_system::testing::{MockOsKind, init_mock_file_system};
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, NgtscCompilerHost, absolute_from};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::transform::emit_transformed_js_with_program;
use tsrs_ast::{Node, SourceFile, is_class_declaration, is_variable_declaration, is_variable_statement};
use tsrs_compiler::{
    Context, EmitOnly, EmitOptions, Program, ProgramOptions, WriteFileData, new_compiler_host,
    new_program,
};
use tsrs_core::tspath::ComparePathsOptions;
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate};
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
    new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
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
        let dts_res = program
            .emit(
                &Context::default(),
                &EmitOptions {
                    target_source_files: Some(vec![original_sf]),
                    emit_only: EmitOnly::EmitOnlyDts,
                    force_emit: true,
                    write_file: Some(&write_cb),
                },
            )
            .expect("background Context cannot be canceled");
        for &d in &dts_res.diagnostics {
            diagnostics.push(NgDiagnostic::from_ts_diagnostic(d));
        }
        dts_output = captured.into_inner().unwrap();
    }

    (js_output, dts_output)
}

pub const MINIMAL_LIB_DTS: &str = r"
declare global {
    interface Object {}
    interface Function {}
    interface CallableFunction extends Function {}
    interface NewableFunction extends Function {}
    interface IArguments {}
    interface Number {}
    interface Boolean {}
    interface String {
        readonly length: number;
    }
    interface Array<T> {
        readonly length: number;
        [n: number]: T;
    }
    interface ReadonlyArray<T> {
        readonly length: number;
        readonly [n: number]: T;
    }
    interface RegExp {}
    interface TypedPropertyDescriptor<T> {
        enumerable?: boolean;
        configurable?: boolean;
        writable?: boolean;
        value?: T;
        get?: () => T;
        set?: (value: T) => void;
    }
}
export {};
";

pub struct MakeProgramOutput {
    pub program: &'static Program,
    pub fs: Arc<dyn FileSystem>,
}

/// Initializes a clean Unix mock file system and creates a single-threaded, `no_lib` TypeScript
/// `Program` matching Angular's `makeProgram` testing utility.
pub fn make_program(
    files: &[(&str, &str)],
    custom_options: Option<CompilerOptions>,
    check_for_errors: bool,
) -> MakeProgramOutput {
    let fs = init_mock_file_system(MockOsKind::Unix, None);

    let lib_path = absolute_from("/__minimal_lib__.d.ts");
    fs.write_file(&lib_path, MINIMAL_LIB_DTS.as_bytes(), false)
        .expect("write minimal lib");

    let mut root_names = vec![lib_path.into_string()];
    for &(path, contents) in files {
        let abs = absolute_from(path);
        let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(abs.as_str()));
        fs.ensure_dir(&parent).expect("ensure_dir");
        fs.write_file(&abs, contents.as_bytes(), false)
            .expect("write_file");
        let is_script = std::path::Path::new(path).extension().is_some_and(|ext| {
            ext.eq_ignore_ascii_case("ts")
                || ext.eq_ignore_ascii_case("tsx")
                || ext.eq_ignore_ascii_case("js")
        });
        if !path.contains("/node_modules/") && is_script {
            root_names.push(abs.into_string());
        }
    }

    let mut options = custom_options.unwrap_or_else(|| CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::NODE10,
        experimental_decorators: Tristate::True,
        ..CompilerOptions::default()
    });
    if options.module == ModuleKind::NONE {
        options.module = ModuleKind::ES_NEXT;
    }
    if options.module_resolution == ModuleResolutionKind::UNKNOWN {
        options.module_resolution = ModuleResolutionKind::NODE10;
    }
    if options.target == ScriptTarget::default() {
        options.target = ScriptTarget::ES2022;
    }
    if options.experimental_decorators.is_unknown() {
        options.experimental_decorators = Tristate::True;
    }
    if options.strict.is_unknown() {
        options.strict = Tristate::False;
    }
    options.no_lib = Tristate::True;
    options.single_threaded = Tristate::True;

    let host = Arc::new(NgtscCompilerHost::new(Arc::clone(&fs), options.clone()));
    let cmd = P::new(new_parsed_command_line(
        P::new(options.clone()),
        root_names,
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let mut prog_opts = ProgramOptions::new(cmd, host.tsrs_host());
    prog_opts.single_threaded = Tristate::True;
    prog_opts.canonical_diagnostics = false;
    let program = new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled");

    if check_for_errors {
        let ctx = Context::default();
        let mut errs = Vec::new();
        for &sf in program.get_source_files() {
            if sf.is_declaration_file() {
                continue;
            }
            for &d in &program.get_syntactic_diagnostics(&ctx, Some(sf)) {
                errs.push(NgDiagnostic::from_ts_diagnostic(d).flatten_message());
            }
            for &d in &program.get_semantic_diagnostics(&ctx, Some(sf)) {
                errs.push(NgDiagnostic::from_ts_diagnostic(d).flatten_message());
            }
        }
        assert!(
            errs.is_empty(),
            "Unexpected TypeScript errors in make_program:\n{}",
            errs.join("\n")
        );
    }

    MakeProgramOutput { program, fs }
}

/// Finds a named `ClassDeclaration` in `file_name` by identifier `class_name`.
pub fn get_class_declaration(
    program: &'static Program,
    file_name: &str,
    class_name: &str,
) -> ClassDeclaration {
    let abs = absolute_from(file_name);
    let sf = program
        .get_source_file(abs.as_str())
        .unwrap_or_else(|| panic!("SourceFile not found: {}", abs.as_str()));
    find_class_in_subtree(sf.as_node(), class_name)
        .unwrap_or_else(|| panic!("Class '{class_name}' not found in {}", abs.as_str()))
}

fn find_class_in_subtree(node: P<Node>, class_name: &str) -> Option<ClassDeclaration> {
    if is_class_declaration(node)
        && let Some(cls) = ClassDeclaration::try_from_node(node)
        && cls.name == class_name
    {
        return Some(cls);
    }
    let mut found = None;
    node.for_each_child(&mut |child| {
        if found.is_none() {
            found = find_class_in_subtree(child, class_name);
        }
        found.is_some()
    });
    found
}

/// Finds a top-level `VariableDeclaration` in `file_name` by binding name `var_name`.
pub fn get_variable_declaration(
    program: &'static Program,
    file_name: &str,
    var_name: &str,
) -> P<Node> {
    let abs = absolute_from(file_name);
    let sf = program
        .get_source_file(abs.as_str())
        .unwrap_or_else(|| panic!("SourceFile not found: {}", abs.as_str()));
    for &stmt in sf.statements().nodes() {
        if is_variable_statement(stmt) {
            let list = stmt.as_variable_statement().declaration_list();
            for &decl in list.as_variable_declaration_list().declarations().nodes() {
                if is_variable_declaration(decl)
                    && decl.name().is_some_and(|n| n.text() == var_name)
                {
                    return decl;
                }
            }
        }
    }
    panic!("Variable '{var_name}' not found in {}", abs.as_str());
}
