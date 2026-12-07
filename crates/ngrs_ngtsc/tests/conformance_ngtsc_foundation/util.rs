//! Shared test helpers for the `ngtsc` semantic foundation conformance suites.
//!
//! Mirrors `@angular/compiler-cli/src/ngtsc/testing/src/utils.ts` and
//! `@angular/compiler-cli/src/ngtsc/partial_evaluator/test/utils.ts` while strictly enforcing
//! `no_lib: Tristate::True` and `single_threaded: Tristate::True` on all `tsrs` `Program`s.

#![allow(dead_code)]

use std::rc::Rc;
use std::sync::Arc;

use ngrs_ngtsc::file_system::testing::{MockOsKind, init_mock_file_system};
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileSystem, NgtscCompilerHost, absolute_from, dirname, get_file_system,
    get_source_file_or_error,
};
use tsrs_ast::{
    ExternalModuleIndicatorOptions, Node, SourceFile, SourceFileParseOptions, is_identifier,
    is_import_declaration, is_variable_statement,
};
use tsrs_checker::CheckerSlot;
use tsrs_compiler::{Context, Program};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, NewLineKind, P, ScriptKind, ScriptTarget,
    Tristate, tspath::ComparePathsOptions,
};
use tsrs_parser::parse_source_file;
use tsrs_printer::{EmitContext, PrintHandlers, PrinterOptions, new_emit_context, new_printer};
use tsrs_transformers::{
    ReferenceResolverRef, Resolver, TransformOptions, estransforms, moduletransforms, tstransforms,
};
use tsrs_tsoptions::new_parsed_command_line;

/// Lightweight `@angular/core` `.d.ts` stub for `DtsMetadataReader` tests without loading full
/// bundled `lib.dom.d.ts`.
pub const ANGULAR_CORE_DTS_STUB: &str = r"
export declare abstract class ViewContainerRef {}
export declare abstract class TemplateRef<C = any> {}
export declare interface ModuleWithProviders<T> {
    ngModule: T;
    providers?: any[];
}
export type ɵɵDirectiveDeclaration<
    T,
    Selector,
    ExportAs,
    Inputs,
    Outputs,
    Queries,
    NgContentSelectors = never,
    IsStandalone = false,
    HostDirectives = never,
    IsSignal = false
> = unknown;
export type ɵɵComponentDeclaration<
    T,
    Selector,
    ExportAs,
    Inputs,
    Outputs,
    Queries,
    NgContentSelectors,
    IsStandalone = false,
    HostDirectives = never,
    IsSignal = false
> = unknown;
export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = unknown;
export type ɵɵPipeDeclaration<T, Name, IsStandalone = false> = unknown;
";

/// Installs a fresh POSIX mock file system (`MockOsKind::Unix`) for deterministic unit tests.
pub fn setup_mock_fs() -> Arc<dyn FileSystem> {
    init_mock_file_system(MockOsKind::Unix, None)
}

/// Loads our lightweight `@angular/core` `.d.ts` stub into the active mock [`FileSystem`].
pub fn load_angular_core_stub() {
    let fs = get_file_system();
    let core_dts = absolute_from("/node_modules/@angular/core/index.d.ts");
    fs.ensure_dir(&dirname(&core_dts))
        .expect("ensure @angular/core dir");
    fs.write_file_str(&core_dts, ANGULAR_CORE_DTS_STUB)
        .expect("write @angular/core/index.d.ts");
}

/// Test file entry mirroring Angular's `TestFile`.
#[derive(Clone, Debug)]
pub struct SpecFile<'a> {
    pub name: AbsoluteFsPath,
    pub contents: &'a str,
    pub is_root: bool,
}

impl<'a> SpecFile<'a> {
    pub fn new(raw_path: &str, contents: &'a str) -> Self {
        Self {
            name: absolute_from(raw_path),
            contents,
            is_root: true,
        }
    }

    pub fn non_root(raw_path: &str, contents: &'a str) -> Self {
        Self {
            name: absolute_from(raw_path),
            contents,
            is_root: false,
        }
    }
}

/// Default `CompilerOptions` mirroring Angular's `makeProgram` (`no_lib: true`,
/// `single_threaded: true`, `experimental_decorators: true`, `module_resolution: Bundler`).
pub fn default_compiler_options() -> CompilerOptions {
    CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict: Tristate::False,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    }
}

/// Builds a single-threaded, `no_lib` `tsrs_compiler::Program` wired to the active `FileSystem`.
///
/// Mirrors `makeProgram` in `@angular/compiler-cli/src/ngtsc/testing/src/utils.ts`.
pub fn make_program(files: &[(&str, &str)]) -> (&'static Program, NgtscCompilerHost) {
    make_program_with_options(files, default_compiler_options())
}

/// Builds a single-threaded, `no_lib` `tsrs_compiler::Program` with custom [`CompilerOptions`],
/// enforcing `no_lib = Tristate::True` and `single_threaded = Tristate::True`.
pub fn make_program_with_options(
    files: &[(&str, &str)],
    mut options: CompilerOptions,
) -> (&'static Program, NgtscCompilerHost) {
    options.no_lib = Tristate::True;
    options.single_threaded = Tristate::True;

    let spec_files: Vec<SpecFile<'_>> = files
        .iter()
        .map(|&(path, contents)| SpecFile::new(path, contents))
        .collect();
    make_program_from_spec_files(&spec_files, options)
}

/// Builds a single-threaded, `no_lib` `tsrs_compiler::Program` from [`SpecFile`] entries.
pub fn make_program_from_spec_files(
    files: &[SpecFile<'_>],
    mut options: CompilerOptions,
) -> (&'static Program, NgtscCompilerHost) {
    options.no_lib = Tristate::True;
    options.single_threaded = Tristate::True;

    let fs = get_file_system();
    for file in files {
        fs.ensure_dir(&dirname(&file.name))
            .expect("ensure parent directory");
        fs.write_file_str(&file.name, file.contents)
            .expect("write test file");
    }

    let host = NgtscCompilerHost::new(Arc::clone(&fs), options.clone());
    let root_names: Vec<String> = files
        .iter()
        .filter(|f| f.is_root)
        .map(|f| host.get_canonical_file_name(f.name.as_str()))
        .collect();

    let cmd = P::new(new_parsed_command_line(
        P::new(options),
        root_names,
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);
    (program, host)
}

/// Parses a standalone TypeScript source file without creating a `Program`.
pub fn parse_standalone_ts(file_name: &str, contents: &str) -> P<SourceFile> {
    let opts = SourceFileParseOptions {
        file_name: file_name.to_owned(),
        path: tsrs_core::tspath::Path::new(file_name),
        external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
    };
    parse_source_file(opts, contents, ScriptKind::TS)
}

/// Prints a `SourceFile` with LF newlines using `tsrs_printer`.
pub fn print_source_file_lf(sf: P<SourceFile>, emit_context: Option<P<EmitContext>>) -> String {
    let printer_opts = PrinterOptions {
        new_line: NewLineKind::LF,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(printer_opts, PrintHandlers::default(), emit_context);
    printer.emit_source_file(sf)
}

/// Emits all non-`.d.ts` source files in `program` into `host`'s `FileSystem` after running custom
/// `before` `SourceFile` transformers, using `tsrs`'s full `EmitResolver` + `ImportElision` +
/// ES2015/CommonJS module transformer pipeline.
///
/// Mirrors `program.emit(undefined, undefined, undefined, undefined, { before: [...] })` in TypeScript.
pub fn emit_program_with_before_transformers<F>(
    program: &'static Program,
    host: &NgtscCompilerHost,
    mut before: F,
) where
    F: FnMut(P<EmitContext>, P<SourceFile>) -> P<SourceFile>,
{
    let options = program.options();
    let module_kind = options.get_emit_module_kind();

    for &sf in program.get_source_files() {
        if sf.is_declaration_file() {
            continue;
        }
        let emit_context = new_emit_context();
        let js_text = {
            let mut checker = program.get_type_checker(&Context::default());
            let emit_resolver_raw = checker.new_emit_resolver(emit_context);
            let checker_slot = P::new(CheckerSlot::default());
            let resolver = Resolver::new(emit_resolver_raw, checker_slot);

            checker_slot.lend(&mut checker, || {
                // Pre-mark linked references on the original parse-tree `SourceFile` BEFORE custom
                // `before` transformers run (matching TypeScript's pre-transform alias usage analysis!).
                checker_slot.with(|c| {
                    emit_resolver_raw.mark_linked_references_recursively(c, Some(sf));
                });
                let mut current = before(emit_context, sf);

                let tx_opts = TransformOptions {
                    context: emit_context,
                    compiler_options: options,
                    resolver: ReferenceResolverRef::Emit(resolver),
                    emit_resolver: Some(resolver),
                    get_emit_module_format_of_file: Rc::new(move |_| module_kind),
                    content_mapper_extension_rewrites: Vec::new(),
                    content_mapper_extension_for_file_name: None,
                    use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
                };

                if let Some(tx) = tstransforms::new_type_eraser_transformer(&tx_opts) {
                    current = tx.transform_source_file(current);
                }
                if let Some(tx) = tstransforms::new_import_elision_transformer(&tx_opts) {
                    current = tx.transform_source_file(current);
                }
                if let Some(tx) = tstransforms::new_runtime_syntax_transformer(&tx_opts) {
                    current = tx.transform_source_file(current);
                }
                if options.experimental_decorators.is_true()
                    && let Some(tx) = tstransforms::new_legacy_decorators_transformer(&tx_opts)
                {
                    current = tx.transform_source_file(current);
                }
                if let Some(tx) = estransforms::get_es_transformer(&tx_opts) {
                    current = tx.transform_source_file(current);
                }
                if let Some(tx) = estransforms::new_use_strict_transformer(&tx_opts) {
                    current = tx.transform_source_file(current);
                }
                let mod_tx = match module_kind {
                    ModuleKind::COMMON_JS => {
                        moduletransforms::new_common_js_module_transformer(&tx_opts)
                    }
                    ModuleKind::PRESERVE => moduletransforms::new_es_module_transformer(&tx_opts),
                    _ => moduletransforms::new_implied_module_transformer(&tx_opts),
                };
                if let Some(tx) = mod_tx {
                    current = tx.transform_source_file(current);
                }

                let printer_opts = PrinterOptions {
                    new_line: NewLineKind::LF,
                    target: options.target,
                    ..PrinterOptions::default()
                };
                let mut printer =
                    new_printer(printer_opts, PrintHandlers::default(), Some(emit_context));
                printer.emit_source_file(current)
            })
        };

        let js_path = sf
            .file_name()
            .strip_suffix(".tsx")
            .or_else(|| sf.file_name().strip_suffix(".ts"))
            .map_or_else(|| format!("{}.js", sf.file_name()), |stem| format!("{stem}.js"));
        let abs_js = absolute_from(&js_path);
        let fs = get_file_system();
        fs.ensure_dir(&dirname(&abs_js))
            .expect("ensure js output dir");
        fs.write_file_str(&abs_js, &js_text)
            .expect("write emitted js");
    }
}

/// Unwraps `get_source_file_or_error(program, file_name)` into `P<SourceFile>`.
pub fn source_file_or_error(program: &Program, file_name: &AbsoluteFsPath) -> P<SourceFile> {
    get_source_file_or_error(program, file_name).expect("expected source file in program")
}

/// Searches `file_name` in `program` for a declaration named `name` matching `predicate`.
///
/// Mirrors `getDeclaration` in `@angular/compiler-cli/src/ngtsc/testing/src/utils.ts`.
pub fn get_declaration(
    program: &Program,
    file_name: &AbsoluteFsPath,
    name: &str,
    predicate: fn(P<Node>) -> bool,
) -> P<Node> {
    let sf = source_file_or_error(program, file_name);
    let mut decls = Vec::new();
    walk_for_declarations(name, sf.as_node(), &mut decls);
    assert!(
        !decls.is_empty(),
        "No such symbol: {name} in {file_name}"
    );
    decls
        .into_iter()
        .find(|&n| predicate(n))
        .unwrap_or_else(|| panic!("No declaration named {name} in {file_name} matched predicate"))
}

fn walk_for_declarations(name: &str, root_node: P<Node>, chosen: &mut Vec<P<Node>>) {
    root_node.for_each_child(&mut |node| {
        if is_variable_statement(node) {
            let list = node.as_variable_statement().declaration_list();
            for &decl in list.as_variable_declaration_list().declarations().nodes() {
                let matches = decl
                    .name()
                    .is_some_and(|n| is_identifier(n) && n.text() == name);
                if matches {
                    chosen.push(decl);
                    if let Some(init) = decl.initializer() {
                        walk_for_declarations(name, init, chosen);
                    }
                } else {
                    walk_for_declarations(name, node, chosen);
                }
            }
        } else if node.name().is_some_and(is_identifier) {
            if node.name().is_some_and(|n| n.text() == name) {
                chosen.push(node);
            }
            walk_for_declarations(name, node, chosen);
        } else if is_import_declaration(node)
            && let Some(clause) = node.as_import_declaration().import_clause()
            && clause
                .as_import_clause()
                .name()
                .is_some_and(|n| n.text() == name)
        {
            chosen.push(clause);
        } else {
            walk_for_declarations(name, node, chosen);
        }
        false
    });
}
