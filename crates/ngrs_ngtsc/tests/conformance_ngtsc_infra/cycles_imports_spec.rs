//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/cycles/test/imports_spec.ts`.

use indexmap::IndexSet;
use ngrs_ngtsc::cycles::ImportGraph;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{absolute_from, get_file_system, get_source_file_or_error};
use ngrs_ngtsc::perf::noop_perf_recorder;
use pretty_assertions::assert_eq;
use tsrs_ast::SourceFile;
use tsrs_compiler::Program;
use tsrs_core::P;

use crate::test_utils::{import_path, make_program_from_graph};

fn make_import_graph(graph: &str) -> (&'static Program, ImportGraph<'static>) {
    let fs = get_file_system();
    let (program, _host, _opts) = make_program_from_graph(&*fs, graph);
    let import_graph = ImportGraph::from_program(program, noop_perf_recorder());
    (program, import_graph)
}

fn imports_to_string(imports: &IndexSet<P<SourceFile>>) -> String {
    let fs = get_file_system();
    let mut names: Vec<String> = imports
        .iter()
        .map(|sf| {
            fs.basename(sf.file_name(), None)
                .as_str()
                .replace(".ts", "")
        })
        .collect();
    names.sort();
    names.join(",")
}

#[test]
fn imports_of_should_record_imports_of_a_simple_program() {
    run_in_each_file_system(|_os| {
        let (program, graph) = make_import_graph("a:b;b:c;c");
        let a = get_source_file_or_error(program, &absolute_from("/a.ts")).unwrap();
        let b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        let _c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        assert_eq!(imports_to_string(&graph.imports_of(a)), "b");
        assert_eq!(imports_to_string(&graph.imports_of(b)), "c");
    });
}

#[test]
fn find_path_should_be_able_to_compute_the_path_between_two_source_files_if_there_is_a_cycle() {
    run_in_each_file_system(|_os| {
        let (program, graph) = make_import_graph("a:*b,*c;b:*e,*f;c:*g,*h;e:f;f;g:e;h:g");
        let a = get_source_file_or_error(program, &absolute_from("/a.ts")).unwrap();
        let b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        let c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        let e = get_source_file_or_error(program, &absolute_from("/e.ts")).unwrap();
        assert_eq!(import_path(&graph.find_path(a, a).unwrap()), "a");
        assert_eq!(import_path(&graph.find_path(a, b).unwrap()), "a,b");
        assert_eq!(import_path(&graph.find_path(c, e).unwrap()), "c,g,e");
        assert!(graph.find_path(e, c).is_none());
        assert!(graph.find_path(b, c).is_none());
    });
}

#[test]
fn find_path_should_handle_circular_dependencies_within_the_path_between_from_and_to() {
    run_in_each_file_system(|_os| {
        // a -> b -> c -> d
        // ^----/    |
        // ^---------/
        let (program, graph) = make_import_graph("a:b;b:a,c;c:a,d;d");
        let a = get_source_file_or_error(program, &absolute_from("/a.ts")).unwrap();
        let _c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        let d = get_source_file_or_error(program, &absolute_from("/d.ts")).unwrap();
        assert_eq!(import_path(&graph.find_path(a, d).unwrap()), "a,b,c,d");
    });
}
