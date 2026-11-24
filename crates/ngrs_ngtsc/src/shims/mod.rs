//! Per-file and top-level TypeScript shim generation, `SourceFile` extension tracking, and
//! `referencedFiles` tagging (`@angular/compiler-cli/src/ngtsc/shims/`).
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/`

pub mod adapter;
pub mod api;
pub mod expando;
pub mod reference_tagger;
pub mod util;

pub use adapter::{ShimAdapter, ShimGenerationResult};
pub use api::{PerFileShimGenerator, ShimHost, TopLevelShimGenerator};
pub use expando::{
    NG_EXTENSION, NgExtensionData, NgFileShimData, ShimMetadata, copy_file_shim_data,
    file_shim_data, is_extended, is_file_shim_source_file, is_shim, retag_all_ts_files,
    retag_ts_file, set_sf_extension_data, sf_extension_data, untag_all_ts_files, untag_ts_file,
    with_sf_extension_data_mut,
};
pub use reference_tagger::ShimReferenceTagger;
pub use util::{generated_module_name, make_shim_file_name};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tsrs_ast::{FileReference, SourceFile, SourceFileParseOptions};
    use tsrs_compiler::Program;
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ResolutionMode, ScriptKind,
        ScriptTarget, TextRange, Tristate, alloc_vec,
        tspath::{ComparePathsOptions, Path},
    };
    use tsrs_parser::parse_source_file;
    use tsrs_tsoptions::new_parsed_command_line;

    use crate::file_system::testing::run_in_each_file_system;
    use crate::file_system::{
        AbsoluteFsPath, NgtscCompilerHost, absolute_from, absolute_from_source_file,
        get_file_system,
    };
    use crate::util::typescript::is_dts_path;

    use super::*;

    struct TestShimGenerator;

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
            let orig_path = absolute_from_source_file(&sf);
            make_sf(
                gen_file_path,
                &format!("export const SHIM_FOR_FILE = '{orig_path}';\n"),
            )
        }
    }

    struct TestTopLevelShimGenerator {
        path: AbsoluteFsPath,
        should_emit: bool,
    }

    impl TopLevelShimGenerator for TestTopLevelShimGenerator {
        fn should_emit(&self) -> bool {
            self.should_emit
        }

        fn make_top_level_shim(&self) -> P<SourceFile> {
            make_sf(&self.path, "export const TOP_LEVEL_SHIM = true;\n")
        }
    }

    fn make_sf(file_name: &AbsoluteFsPath, contents: &str) -> P<SourceFile> {
        let opts = SourceFileParseOptions {
            file_name: file_name.as_str().to_owned(),
            path: Path::new(file_name.as_str()),
            ..Default::default()
        };
        let sf = parse_source_file(opts, contents, ScriptKind::TS);
        if is_dts_path(file_name.as_str()) {
            sf.is_declaration_file.set(true);
        }
        sf
    }

    fn make_arbitrary_sf(file_name: &AbsoluteFsPath) -> P<SourceFile> {
        let declare = if is_dts_path(file_name.as_str()) {
            "declare "
        } else {
            ""
        };
        make_sf(file_name, &format!("export {declare}const UNIMPORTANT = true;"))
    }

    fn make_fs_program(files: &[(&str, &str)]) -> (&'static Program, NgtscCompilerHost) {
        let fs = get_file_system();
        let mut root_files = Vec::new();
        for &(raw_path, contents) in files {
            let abs = absolute_from(raw_path);
            fs.ensure_dir(&abs.dirname()).unwrap();
            fs.write_file_str(&abs, contents).unwrap();
            root_files.push(abs.into_string());
        }

        let opts = CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        };
        let host = NgtscCompilerHost::new(Arc::clone(&fs), opts.clone());
        let cmd = P::new(new_parsed_command_line(
            P::new(opts),
            root_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
                current_directory: host.get_current_directory(),
            },
        ));
        let program = host.create_single_threaded_program(cmd);
        (program, host)
    }

    fn referenced_file_paths(sf: P<SourceFile>) -> Vec<AbsoluteFsPath> {
        let mut actual: Vec<AbsoluteFsPath> = sf
            .referenced_files()
            .iter()
            .map(|r| absolute_from(&r.file_name))
            .collect();
        actual.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        actual
    }

    fn expected_paths(files: &[&str]) -> Vec<AbsoluteFsPath> {
        let mut expected: Vec<AbsoluteFsPath> = files.iter().map(|f| absolute_from(f)).collect();
        expected.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        expected
    }

    #[test]
    fn shim_adapter_recognizes_shims_ignores_non_shims_and_reuses_prior_shims() {
        run_in_each_file_system(|_os| {
            let (program, host) = make_fs_program(&[
                ("/test.ts", "export class A {}"),
                ("/comp.tsx", "export const View = () => null;"),
            ]);

            let top_path = absolute_from("/__ng_top_shim__.ts");
            let mut adapter = ShimAdapter::new(
                &host,
                &[absolute_from("/test.ts")],
                vec![Box::new(TestTopLevelShimGenerator {
                    path: top_path.clone(),
                    should_emit: false,
                })],
                vec![Box::new(TestShimGenerator)],
                None,
            );

            assert_eq!(adapter.extension_prefixes, vec!["testshim".to_owned()]);
            assert_eq!(
                adapter.extra_input_files,
                vec![top_path.clone(), absolute_from("/test.testshim.ts")]
            );

            // Top-level shim is pre-generated, marked `is_shim`, and ignored for emit
            let top_sf = adapter
                .maybe_generate(&top_path)
                .as_source_file()
                .expect("top-level shim");
            assert!(is_shim(top_sf));
            assert!(sf_extension_data(top_sf).is_top_level_shim);
            assert!(!is_file_shim_source_file(top_sf));
            assert!(adapter.ignore_for_emit.contains(&top_sf));

            // 1. Recognizes basic `.ts` and `.tsx` per-file shims
            let shim_sf = adapter
                .maybe_generate(&absolute_from("/test.testshim.ts"))
                .as_source_file()
                .expect("generated testshim");
            assert_eq!(shim_sf.file_name(), absolute_from("/test.testshim.ts").as_str());
            assert!(shim_sf.text().contains("SHIM_FOR_FILE"));
            assert!(is_shim(shim_sf));
            assert!(is_file_shim_source_file(shim_sf));
            assert_eq!(
                sf_extension_data(shim_sf).file_shim,
                Some(NgFileShimData::new(absolute_from("/test.ts"), "testshim"))
            );
            assert!(adapter.ignore_for_emit.contains(&shim_sf));

            let tsx_shim = adapter
                .maybe_generate(&absolute_from("/comp.testshim.ts"))
                .as_source_file()
                .expect("generated tsx shim");
            assert!(tsx_shim.text().contains(absolute_from("/comp.tsx").as_str()));

            // 2. Normal `.ts` and `.d.ts` files return `NotShim` (`null` in TS)
            assert_eq!(
                adapter.maybe_generate(&absolute_from("/test.ts")),
                ShimGenerationResult::NotShim
            );
            assert_eq!(
                adapter.maybe_generate(&absolute_from("/types.d.ts")),
                ShimGenerationResult::NotShim
            );

            // 3. Shim-named path without an underlying `.ts`/`.tsx` source file returns `MissingBaseFile` (`undefined` in TS)
            assert_eq!(
                adapter.maybe_generate(&absolute_from("/other.testshim.ts")),
                ShimGenerationResult::MissingBaseFile
            );

            // 4. Incremental compilation reuses `priorShimSf` from previous program's source files
            let mut prior_files = program.get_source_files().to_vec();
            prior_files.push(shim_sf);
            let mut adapter2 = ShimAdapter::with_prior_source_files(
                &host,
                &[],
                Vec::new(),
                vec![Box::new(TestShimGenerator)],
                &prior_files,
            );
            let reused = adapter2
                .maybe_generate(&absolute_from("/test.testshim.ts"))
                .as_source_file()
                .expect("reused shim");
            assert_eq!(reused, shim_sf);

            // `copy_file_shim_data` copies `NgFileShimData` onto a replacement `SourceFile`
            let cloned_sf = make_sf(&absolute_from("/test.testshim.ts"), "export const V2 = 2;");
            assert!(!is_shim(cloned_sf));
            copy_file_shim_data(shim_sf, cloned_sf);
            assert!(is_shim(cloned_sf));
            assert_eq!(file_shim_data(cloned_sf), file_shim_data(shim_sf));
        });
    }

    #[test]
    fn shim_reference_tagger_tags_untags_retags_and_respects_exclusions() {
        run_in_each_file_system(|_os| {
            // 1. Tags `.ts` source file with all configured shim suffixes
            let mut tagger = ShimReferenceTagger::new(["test1", "test2"]);
            let sf = make_arbitrary_sf(&absolute_from("/file.ts"));
            assert!(sf.referenced_files().is_empty());

            tagger.tag(sf);
            assert_eq!(
                referenced_file_paths(sf),
                expected_paths(&["/file.test1.ts", "/file.test2.ts"])
            );

            // 2. Does NOT tag `.d.ts` files
            let dts_sf = make_arbitrary_sf(&absolute_from("/file.d.ts"));
            tagger.tag(dts_sf);
            assert!(dts_sf.referenced_files().is_empty());

            // 3. Does NOT tag `.js` files
            let js_sf = make_arbitrary_sf(&absolute_from("/file.js"));
            tagger.tag(js_sf);
            assert!(js_sf.referenced_files().is_empty());

            // 4. Does NOT tag shim files
            let (_program, host) =
                make_fs_program(&[("/file.ts", "export declare const UNIMPORTANT = true;")]);
            let mut shim_adapter = ShimAdapter::new(
                &host,
                &[],
                Vec::new(),
                vec![Box::new(TestShimGenerator)],
                None,
            );
            let shim_sf = shim_adapter
                .maybe_generate(&absolute_from("/file.testshim.ts"))
                .as_source_file()
                .unwrap();
            tagger.tag(shim_sf);
            assert!(shim_sf.referenced_files().is_empty());

            // 5. Does NOT tag after `finalize()`
            let mut finalized_tagger = ShimReferenceTagger::new(["test1", "test2"]);
            finalized_tagger.finalize();
            assert!(!finalized_tagger.is_enabled());
            let post_final_sf = make_arbitrary_sf(&absolute_from("/after.ts"));
            finalized_tagger.tag(post_final_sf);
            assert!(post_final_sf.referenced_files().is_empty());

            // 6. Preserves original `referencedFiles`, always tags against original, and supports untag/retag
            let with_orig = make_arbitrary_sf(&absolute_from("/with_ref.ts"));
            with_orig.referenced_files.set(alloc_vec(vec![P::new(FileReference {
                text_range: TextRange::new(0, 0),
                file_name: absolute_from("/other.ts").into_string(),
                resolution_mode: ResolutionMode::default(),
                preserve: false,
            })]));

            let mut tagger1 = ShimReferenceTagger::new(["test1"]);
            let mut tagger2 = ShimReferenceTagger::new(["test2"]);
            tagger1.tag(with_orig);
            assert_eq!(
                referenced_file_paths(with_orig),
                expected_paths(&["/other.ts", "/with_ref.test1.ts"])
            );

            // Second tagger tags against `originalReferencedFiles`, not `tagger1`'s output!
            tagger2.tag(with_orig);
            assert_eq!(
                referenced_file_paths(with_orig),
                expected_paths(&["/other.ts", "/with_ref.test2.ts"])
            );

            untag_ts_file(with_orig);
            assert_eq!(referenced_file_paths(with_orig), expected_paths(&["/other.ts"]));

            retag_ts_file(with_orig);
            assert_eq!(
                referenced_file_paths(with_orig),
                expected_paths(&["/other.ts", "/with_ref.test2.ts"])
            );

            // Program-wide `untag_all_ts_files` and `retag_all_ts_files`
            let (prog_for_all, _) = make_fs_program(&[("/prog_file.ts", "export const X = 1;")]);
            let prog_sf = prog_for_all
                .get_source_file(absolute_from("/prog_file.ts").as_str())
                .unwrap();
            let mut prog_tagger = ShimReferenceTagger::new(["ngtypecheck"]);
            prog_tagger.tag(prog_sf);
            assert_eq!(
                referenced_file_paths(prog_sf),
                expected_paths(&["/prog_file.ngtypecheck.ts"])
            );
            untag_all_ts_files(prog_for_all);
            assert!(prog_sf.referenced_files().is_empty());
            retag_all_ts_files(prog_for_all);
            assert_eq!(
                referenced_file_paths(prog_sf),
                expected_paths(&["/prog_file.ngtypecheck.ts"])
            );
        });
    }

    #[test]
    fn util_make_shim_file_name_and_generated_module_name() {
        run_in_each_file_system(|_os| {
            assert_eq!(
                make_shim_file_name(&absolute_from("/a/b.ts"), ".ngtypecheck.ts"),
                absolute_from("/a/b.ngtypecheck.ts")
            );
            assert_eq!(
                make_shim_file_name(&absolute_from("/a/b.tsx"), ".ngtypecheck.ts"),
                absolute_from("/a/b.ngtypecheck.ts")
            );
            assert_eq!(
                generated_module_name("@pkg/lib", "/src/index.ts", ".ngfactory"),
                "@pkg/lib/index.ngfactory"
            );
            assert_eq!(
                generated_module_name("@pkg/lib/foo", "/src/foo.ts", ".ngfactory"),
                "@pkg/lib/foo.ngfactory"
            );
        });
    }
}
