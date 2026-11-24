//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/cycles/test/analyzer_spec.ts`.

use ngrs_ngtsc::cycles::{CycleAnalyzer, ImportGraph};
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{absolute_from, get_file_system, get_source_file_or_error};
use ngrs_ngtsc::perf::noop_perf_recorder;
use pretty_assertions::assert_eq;
use tsrs_compiler::Program;

use crate::test_utils::{import_path, make_program_from_graph};

fn make_analyzer(graph: &str) -> (&'static Program, CycleAnalyzer<'static>) {
    let fs = get_file_system();
    let (program, _host, _opts) = make_program_from_graph(&*fs, graph);
    let analyzer = CycleAnalyzer::new(ImportGraph::from_program(program, noop_perf_recorder()));
    (program, analyzer)
}

#[test]
fn should_not_detect_a_cycle_when_there_isnt_one() {
    run_in_each_file_system(|_os| {
        let (program, analyzer) = make_analyzer("a:b,c;b;c");
        let b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        let c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        assert!(analyzer.would_create_cycle(b, c).is_none());
        assert!(analyzer.would_create_cycle(c, b).is_none());
    });
}

#[test]
fn should_detect_a_simple_cycle_between_two_files() {
    run_in_each_file_system(|_os| {
        let (program, analyzer) = make_analyzer("a:b;b");
        let a = get_source_file_or_error(program, &absolute_from("/a.ts")).unwrap();
        let b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        assert!(analyzer.would_create_cycle(a, b).is_none());
        let cycle = analyzer.would_create_cycle(b, a).expect("expected Cycle");
        assert_eq!(import_path(&cycle.get_path()), "b,a,b");
    });
}

#[test]
fn should_deal_with_cycles() {
    run_in_each_file_system(|_os| {
        // a -> b -> c -> d
        //      ^---------/
        let (program, analyzer) = make_analyzer("a:b;b:c;c:d;d:b");
        let a = get_source_file_or_error(program, &absolute_from("/a.ts")).unwrap();
        let b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        let c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        let d = get_source_file_or_error(program, &absolute_from("/d.ts")).unwrap();
        assert!(analyzer.would_create_cycle(a, b).is_none());
        assert!(analyzer.would_create_cycle(a, c).is_none());
        assert!(analyzer.would_create_cycle(a, d).is_none());
        assert!(analyzer.would_create_cycle(b, a).is_some());
        assert!(analyzer.would_create_cycle(b, c).is_some());
        assert!(analyzer.would_create_cycle(b, d).is_some());
    });
}

#[test]
fn should_detect_a_cycle_with_a_re_export_in_the_chain() {
    run_in_each_file_system(|_os| {
        let (program, analyzer) = make_analyzer("a:*b;b:c;c");
        let a = get_source_file_or_error(program, &absolute_from("/a.ts")).unwrap();
        let _b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        let c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        assert!(analyzer.would_create_cycle(a, c).is_none());
        let cycle = analyzer.would_create_cycle(c, a).expect("expected Cycle");
        assert_eq!(import_path(&cycle.get_path()), "c,a,b,c");
    });
}

#[test]
fn should_detect_a_cycle_in_a_more_complex_program() {
    run_in_each_file_system(|_os| {
        let (program, analyzer) = make_analyzer("a:*b,*c;b:*e,*f;c:*g,*h;e:f;f:c;g;h:g");
        let b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        let _c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        let _e = get_source_file_or_error(program, &absolute_from("/e.ts")).unwrap();
        let _f = get_source_file_or_error(program, &absolute_from("/f.ts")).unwrap();
        let g = get_source_file_or_error(program, &absolute_from("/g.ts")).unwrap();
        assert!(analyzer.would_create_cycle(b, g).is_none());
        let cycle = analyzer.would_create_cycle(g, b).expect("expected Cycle");
        assert_eq!(import_path(&cycle.get_path()), "g,b,f,c,g");
    });
}

#[test]
fn should_detect_a_cycle_caused_by_a_synthetic_edge() {
    run_in_each_file_system(|_os| {
        let (program, analyzer) = make_analyzer("a:b,c;b;c");
        let b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        let c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        assert!(analyzer.would_create_cycle(b, c).is_none());
        analyzer.record_synthetic_import(c, b);
        let cycle = analyzer.would_create_cycle(b, c).expect("expected Cycle");
        assert_eq!(import_path(&cycle.get_path()), "b,c,b");
    });
}

#[test]
fn should_not_consider_type_only_imports() {
    run_in_each_file_system(|_os| {
        let (program, analyzer) = make_analyzer("a:b,c!;b;c");
        let a = get_source_file_or_error(program, &absolute_from("/a.ts")).unwrap();
        let b = get_source_file_or_error(program, &absolute_from("/b.ts")).unwrap();
        let c = get_source_file_or_error(program, &absolute_from("/c.ts")).unwrap();
        assert!(analyzer.would_create_cycle(c, a).is_none());
        let cycle = analyzer.would_create_cycle(b, a).expect("expected Cycle");
        assert_eq!(import_path(&cycle.get_path()), "b,a,b");
    });
}
