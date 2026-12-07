//! Port of `@angular/compiler-cli/src/ngtsc/cycles/`
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/cycles/`

pub mod analyzer;
pub mod imports;

pub use analyzer::{Cycle, CycleAnalyzer, CycleHandlingStrategy};
pub use imports::ImportGraph;

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tsrs_ast::SourceFile;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::file_system::testing::run_in_each_file_system;
    use crate::file_system::{
        NgtscCompilerHost, absolute_from, get_file_system, get_source_file_or_error,
    };
    use crate::perf::{ActivePerfRecorder, PerfPhase, noop_perf_recorder};

    /// Builds a single-threaded, `no_lib` `tsrs_compiler::Program` from Angular's compact graph DSL:
    /// - `"a:b,c;b:c;c"` -> `a.ts` imports `b` & `c`, `b.ts` imports `c`, `c.ts` has no imports
    /// - `"*b"` -> `export { b } from './b';`
    /// - `"c!"` -> `import type { c } from './c';`
    /// - `"c?"` -> `import { type c } from './c';`
    fn make_program_from_graph(graph: &str) -> &'static Program {
        let mut files: Vec<(String, String)> = Vec::new();
        for segment in graph.split(';') {
            let (name, imports_part) = match segment.split_once(':') {
                Some((n, list)) => (n.trim(), Some(list)),
                None => (segment.trim(), None),
            };
            let mut contents = String::new();
            if let Some(list) = imports_part
                && !list.is_empty()
            {
                for raw in list.split(',') {
                    let item = raw.trim();
                    if let Some(sym) = item.strip_prefix('*') {
                        let _ = writeln!(contents, "export {{{sym}}} from './{sym}';");
                    } else if let Some(sym) = item.strip_suffix('!') {
                        let _ = writeln!(contents, "import type {{{sym}}} from './{sym}';");
                    } else if let Some(sym) = item.strip_suffix('?') {
                        let _ = writeln!(contents, "import {{ type {sym} }} from './{sym}';");
                    } else {
                        let _ = writeln!(contents, "import {{{item}}} from './{item}';");
                    }
                }
            }
            let _ = writeln!(contents, "export const {name} = '{name}';");
            files.push((format!("/{name}.ts"), contents));
        }

        let root_files: Vec<String> = files.iter().map(|(p, _)| p.clone()).collect();
        let vfs = vfstest::from_map(
            files.iter().map(|(k, v)| (k.as_str(), v.as_str())),
            true,
        );
        let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));

        let opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });

        let cmd = P::new(new_parsed_command_line(
            opts,
            root_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: "/".to_owned(),
            },
        ));

        let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
    }

    fn sf_stem(sf: P<SourceFile>) -> String {
        sf.file_name()
            .rsplit('/')
            .next()
            .unwrap_or(sf.file_name())
            .trim_end_matches(".ts")
            .to_owned()
    }

    fn format_path(files: &[P<SourceFile>]) -> String {
        files.iter().copied().map(sf_stem).collect::<Vec<_>>().join(",")
    }

    fn format_set(files: impl IntoIterator<Item = P<SourceFile>>) -> String {
        let mut names: Vec<String> = files.into_iter().map(sf_stem).collect();
        names.sort();
        names.join(",")
    }

    #[test]
    fn import_graph_direct_transitive_and_shortest_paths() {
        let program = make_program_from_graph("a:b;b:c;c");
        let perf = Arc::new(ActivePerfRecorder::zeroed_to_now());
        let graph = ImportGraph::from_program(program, Arc::clone(&perf) as _);

        let a = program.get_source_file("/a.ts").unwrap();
        let b = program.get_source_file("/b.ts").unwrap();
        let c = program.get_source_file("/c.ts").unwrap();

        assert_eq!(format_set(graph.imports_of(a)), "b");
        assert_eq!(format_set(graph.imports_of(b)), "c");
        assert_eq!(format_set(graph.imports_of(c)), "");
        assert_eq!(format_set(graph.transitive_imports_of(a)), "b,c");
        assert_eq!(format_set(graph.transitive_imports_of(b)), "c");
        assert_eq!(format_set(graph.transitive_imports_of(c)), "");
        let _ = perf.phase_micros(PerfPhase::CycleDetection);

        // Complex graph with re-exports (`*`)
        let program2 = make_program_from_graph("a:*b,*c;b:*e,*f;c:*g,*h;e:f;f;g:e;h:g");
        let graph2 = ImportGraph::from_program(program2, noop_perf_recorder());
        let a2 = program2.get_source_file("/a.ts").unwrap();
        let b2 = program2.get_source_file("/b.ts").unwrap();
        let c2 = program2.get_source_file("/c.ts").unwrap();
        let e2 = program2.get_source_file("/e.ts").unwrap();

        assert_eq!(format_path(&graph2.find_path(a2, a2).unwrap()), "a");
        assert_eq!(format_path(&graph2.find_path(a2, b2).unwrap()), "a,b");
        assert_eq!(format_path(&graph2.find_path(c2, e2).unwrap()), "c,g,e");
        assert!(graph2.find_path(e2, c2).is_none());
        assert!(graph2.find_path(b2, c2).is_none());

        // Graph containing internal cycles along the path from `a` to `d`
        let program3 = make_program_from_graph("a:b;b:a,c;c:a,d;d");
        let graph3 = ImportGraph::from_program_noop(program3);
        let a3 = program3.get_source_file("/a.ts").unwrap();
        let d3 = program3.get_source_file("/d.ts").unwrap();
        assert_eq!(format_path(&graph3.find_path(a3, d3).unwrap()), "a,b,c,d");
        assert_eq!(format_set(graph3.transitive_imports_of(a3)), "a,b,c,d");
    }

    #[test]
    fn cycle_analyzer_detects_three_node_cycles_reexports_synthetic_imports_and_ignores_type_only()
    {
        // Classic 3-node chain `a -> b -> c`: adding `c -> a` creates `c -> a -> b -> c`!
        let program = make_program_from_graph("a:b;b:c;c");
        let analyzer = CycleAnalyzer::new(ImportGraph::from_program_noop(program));
        let a = program.get_source_file("/a.ts").unwrap();
        let b = program.get_source_file("/b.ts").unwrap();
        let c = program.get_source_file("/c.ts").unwrap();

        assert!(analyzer.would_create_cycle(a, c).is_none());
        assert!(analyzer.would_create_cycle(b, c).is_none());
        let cycle_ca = analyzer
            .would_create_cycle(c, a)
            .expect("c -> a must create a cycle (A -> B -> C -> A)");
        assert_eq!(format_path(&cycle_ca.get_path()), "c,a,b,c");

        let cycle_ba = analyzer
            .would_create_cycle(b, a)
            .expect("b -> a must create a 2-node cycle");
        assert_eq!(format_path(&cycle_ba.get_path()), "b,a,b");

        // Pre-existing cycle in subgraph (`a -> b -> c -> d -> b`) must not loop infinitely
        let prog_existing = make_program_from_graph("a:b;b:c;c:d;d:b");
        let analyzer_existing = CycleAnalyzer::new(ImportGraph::from_program_noop(prog_existing));
        let ea = prog_existing.get_source_file("/a.ts").unwrap();
        let eb = prog_existing.get_source_file("/b.ts").unwrap();
        let ec = prog_existing.get_source_file("/c.ts").unwrap();
        let ed = prog_existing.get_source_file("/d.ts").unwrap();
        assert!(analyzer_existing.would_create_cycle(ea, eb).is_none());
        assert!(analyzer_existing.would_create_cycle(ea, ec).is_none());
        assert!(analyzer_existing.would_create_cycle(ea, ed).is_none());
        assert!(analyzer_existing.would_create_cycle(eb, ec).is_some());
        assert!(analyzer_existing.would_create_cycle(eb, ed).is_some());

        // Re-exports (`a:*b;b:c;c`) + complex graph (`a:*b,*c;b:*e,*f;c:*g,*h;e:f;f:c;g;h:g`)
        let prog_complex = make_program_from_graph("a:*b,*c;b:*e,*f;c:*g,*h;e:f;f:c;g;h:g");
        let analyzer_complex = CycleAnalyzer::new(ImportGraph::from_program_noop(prog_complex));
        let cb = prog_complex.get_source_file("/b.ts").unwrap();
        let cg = prog_complex.get_source_file("/g.ts").unwrap();
        assert!(analyzer_complex.would_create_cycle(cb, cg).is_none());
        let complex_cycle = analyzer_complex
            .would_create_cycle(cg, cb)
            .expect("g -> b creates g,b,f,c,g");
        assert_eq!(format_path(&complex_cycle.get_path()), "g,b,f,c,g");

        // Synthetic import recording invalidates cached `CycleResults` and detects newly formed cycles!
        let prog_syn = make_program_from_graph("a:b,c;b;c");
        let analyzer_syn = CycleAnalyzer::new(ImportGraph::from_program_noop(prog_syn));
        let sb = prog_syn.get_source_file("/b.ts").unwrap();
        let sc = prog_syn.get_source_file("/c.ts").unwrap();
        assert!(analyzer_syn.would_create_cycle(sb, sc).is_none());
        analyzer_syn.record_synthetic_import(sc, sb);
        let syn_cycle = analyzer_syn
            .would_create_cycle(sb, sc)
            .expect("synthetic c -> b makes b -> c cyclic");
        assert_eq!(format_path(&syn_cycle.get_path()), "b,c,b");

        // Type-only imports (`import type { c }` and `import { type d }`) are ignored!
        let prog_types = make_program_from_graph("a:b,c!,d?;b;c;d");
        let analyzer_types = CycleAnalyzer::new(ImportGraph::from_program_noop(prog_types));
        let ta = prog_types.get_source_file("/a.ts").unwrap();
        let tb = prog_types.get_source_file("/b.ts").unwrap();
        let tc = prog_types.get_source_file("/c.ts").unwrap();
        let td = prog_types.get_source_file("/d.ts").unwrap();
        assert!(analyzer_types.would_create_cycle(tc, ta).is_none());
        assert!(analyzer_types.would_create_cycle(td, ta).is_none());
        assert!(analyzer_types.would_create_cycle(tb, ta).is_some());

        assert_eq!(
            CycleHandlingStrategy::default(),
            CycleHandlingStrategy::UseRemoteScoping
        );
        assert_ne!(
            CycleHandlingStrategy::UseRemoteScoping,
            CycleHandlingStrategy::Error
        );
    }

    #[test]
    fn cycle_analyzer_works_across_mock_file_systems_and_skips_dts_files() {
        run_in_each_file_system(|_os| {
            let fs = get_file_system();
            let a_path = absolute_from("/a.ts");
            let b_path = absolute_from("/b.ts");
            let dts_path = absolute_from("/types.d.ts");

            fs.write_file_str(&a_path, "import { b } from './b';\nimport { T } from './types';\nexport const a = b;\n")
                .unwrap();
            fs.write_file_str(&b_path, "export const b = 1;\n").unwrap();
            fs.write_file_str(&dts_path, "export declare const T: number;\n")
                .unwrap();

            let opts = CompilerOptions {
                target: ScriptTarget::ES2022,
                module: ModuleKind::ES_NEXT,
                module_resolution: ModuleResolutionKind::BUNDLER,
                no_lib: Tristate::True,
                single_threaded: Tristate::True,
                ..CompilerOptions::default()
            };
            let host = NgtscCompilerHost::new(Arc::clone(&fs), opts.clone());
            let cmd = P::new(new_parsed_command_line(
                P::new(opts),
                vec![
                    a_path.as_str().to_owned(),
                    b_path.as_str().to_owned(),
                    dts_path.as_str().to_owned(),
                ],
                Vec::new(),
                ComparePathsOptions {
                    use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
                    current_directory: host.get_current_directory(),
                },
            ));
            let program = host.create_single_threaded_program(cmd);
            let a_sf = get_source_file_or_error(program, &a_path).unwrap();
            let b_sf = get_source_file_or_error(program, &b_path).unwrap();
            let dts_sf = get_source_file_or_error(program, &dts_path).unwrap();

            let analyzer = CycleAnalyzer::new(ImportGraph::from_program_noop(program));
            // `.d.ts` files are excluded from local `ImportGraph` edges
            assert!(!analyzer.import_graph().imports_of(a_sf).contains(&dts_sf));
            analyzer.record_synthetic_import(b_sf, dts_sf);
            assert!(!analyzer.import_graph().imports_of(b_sf).contains(&dts_sf));

            let cycle = analyzer.would_create_cycle(b_sf, a_sf).unwrap();
            assert_eq!(format_path(&cycle.get_path()), "b,a,b");
        });
    }
}
