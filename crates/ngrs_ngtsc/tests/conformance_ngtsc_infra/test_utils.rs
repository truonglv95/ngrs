//! Shared test utilities for `conformance_ngtsc_infra`, mirroring:
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/testing/src/utils.ts` (`makeProgram`)
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/cycles/test/util.ts` (`makeProgramFromGraph`, `importPath`)
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/test/util.ts` (`TestShimGenerator`)

use std::fmt::Write as _;
use std::sync::Arc;

use ngrs_ngtsc::file_system::testing::TestFile;
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, NgtscCompilerHost, PathManipulation, absolute_from_source_file,
    get_file_system,
};
use ngrs_ngtsc::shims::PerFileShimGenerator;
use ngrs_ngtsc::util::typescript::is_dts_path;
use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_compiler::Program;
use tsrs_core::tspath::{ComparePathsOptions, Path};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptKind, ScriptTarget, Tristate,
};
use tsrs_parser::parse_source_file;
use tsrs_tsoptions::new_parsed_command_line;

/// Builds a single-threaded, `no_lib` TypeScript [`Program`] and [`NgtscCompilerHost`] over the
/// currently configured [`FileSystem`](ngrs_ngtsc::file_system::FileSystem).
///
/// Mirrors `makeProgram` in `_submodules/angular/packages/compiler-cli/src/ngtsc/testing/src/utils.ts`.
pub fn make_program(files: &[TestFile]) -> (&'static Program, NgtscCompilerHost, CompilerOptions) {
    let fs = get_file_system();
    let mut root_names = Vec::new();

    for file in files {
        fs.ensure_dir(&file.name.dirname())
            .expect("ensure parent dir for TestFile");
        fs.write_file_str(&file.name, &file.contents)
            .expect("write TestFile");
        if file.is_root.unwrap_or(true) {
            root_names.push(file.name.as_str().to_owned());
        }
    }

    let options = CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };

    let host = NgtscCompilerHost::new(Arc::clone(&fs), options.clone());
    let cmd = P::new(new_parsed_command_line(
        P::new(options.clone()),
        root_names,
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);
    (program, host, options)
}

/// Constructs a TS [`Program`] consisting of an import graph from Angular's compact string DSL:
/// - `"a:b,c;b;c"` -> `a.ts` imports `b` and `c`
/// - `"*b"` -> `export {b} from './b';`
/// - `"c!"` -> `import type {c} from './c';`
///
/// Mirrors `makeProgramFromGraph` in `_submodules/angular/packages/compiler-cli/src/ngtsc/cycles/test/util.ts`.
pub fn make_program_from_graph(
    fs: &dyn PathManipulation,
    graph: &str,
) -> (&'static Program, NgtscCompilerHost, CompilerOptions) {
    let files: Vec<TestFile> = graph
        .split(';')
        .map(|file_segment| {
            let (name, import_list) = match file_segment.split_once(':') {
                Some((n, list)) => (n, Some(list)),
                None => (file_segment, None),
            };
            let mut stmts = Vec::new();
            if let Some(list) = import_list
                && !list.is_empty()
            {
                for item in list.split(',') {
                    if let Some(sym) = item.strip_prefix('*') {
                        stmts.push(format!("export {{{sym}}} from './{sym}';"));
                    } else if let Some(sym) = item.strip_suffix('!') {
                        stmts.push(format!("import type {{{sym}}} from './{sym}';"));
                    } else {
                        stmts.push(format!("import {{{item}}} from './{item}';"));
                    }
                }
            }
            let mut contents = stmts.join("\n");
            let _ = writeln!(contents, "export const {name} = '{name}';");
            TestFile::new(fs.resolve(&[&format!("/{name}.ts")]), contents)
        })
        .collect();

    make_program(&files)
}

/// Formats a sequence of [`SourceFile`]s into comma-separated base names without `.ts`.
///
/// Mirrors `importPath` in `_submodules/angular/packages/compiler-cli/src/ngtsc/cycles/test/util.ts`.
pub fn import_path(files: &[P<SourceFile>]) -> String {
    let fs = get_file_system();
    files
        .iter()
        .map(|sf| {
            fs.basename(sf.file_name(), None)
                .as_str()
                .replace(".ts", "")
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Creates a standalone parsed [`SourceFile`] without spinning up a full [`Program`].
///
/// Mirrors `makeSf` in `shims/test/reference_tagger_spec.ts`.
pub fn make_sf(file_name: &AbsoluteFsPath, contents: &str) -> P<SourceFile> {
    let opts = SourceFileParseOptions {
        file_name: file_name.as_str().to_owned(),
        path: Path::new(file_name.as_str()),
        ..SourceFileParseOptions::default()
    };
    let sf = parse_source_file(opts, contents, ScriptKind::TS);
    if is_dts_path(file_name.as_str()) {
        sf.is_declaration_file.set(true);
    }
    sf
}

/// Per-file test shim generator mirroring `TestShimGenerator` in
/// `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/test/util.ts`.
pub struct TestShimGenerator;

impl PerFileShimGenerator for TestShimGenerator {
    fn should_emit(&self) -> bool {
        false
    }

    fn extension_prefix(&self) -> &'static str {
        "testshim"
    }

    fn generate_shim_for_file(
        &self,
        sf: P<SourceFile>,
        gen_file_path: &AbsoluteFsPath,
        prior_sf: Option<P<SourceFile>>,
    ) -> P<SourceFile> {
        if let Some(prior) = prior_sf {
            return prior;
        }
        let path = absolute_from_source_file(&sf);
        make_sf(
            gen_file_path,
            &format!("export const SHIM_FOR_FILE = '{path}';\n"),
        )
    }
}
