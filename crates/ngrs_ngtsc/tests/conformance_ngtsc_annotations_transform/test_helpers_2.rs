//! Shared single-threaded, `no_lib` `make_program` and AST lookup helpers for `annotations` and
//! `core` 1:1 conformance tests (Binary 2).

use std::sync::Arc;

use ngrs_ngtsc::diagnostics::NgDiagnostic;
use ngrs_ngtsc::file_system::testing::{MockOsKind, init_mock_file_system};
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, NgtscCompilerHost, absolute_from};
use ngrs_ngtsc::reflection::ClassDeclaration;
use tsrs_ast::{Node, is_class_declaration, is_variable_declaration, is_variable_statement};
use tsrs_compiler::{Context, Program, ProgramOptions, new_program};
use tsrs_core::tspath::ComparePathsOptions;
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
};
use tsrs_tsoptions::new_parsed_command_line;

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
    let program = new_program(prog_opts);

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
