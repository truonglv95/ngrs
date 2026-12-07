//! Port of `@angular/compiler-cli/src/ngtsc/entry_point/` built on `tsrs_compiler`,
//! `file_system`, `reflection`, and `diagnostics`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/entry_point/`

pub mod generator;
pub mod logic;
pub mod private_export_checker;
pub mod reference_graph;

pub use generator::{
    FlatIndexGenerator, flat_module_entry_point_source, resolve_flat_index_path,
};
pub use logic::{
    FLAT_MODULE_NO_INDEX_MESSAGE, find_flat_index_entry_point, normalize_entry_point_input_files,
    resolve_flat_module_entry_point,
};
pub use private_export_checker::{
    PrivateExportCheckError, PrivateExportChecker, check_for_private_exports,
    check_for_private_exports_with_checker, check_for_private_exports_with_host,
    try_check_for_private_exports, try_check_for_private_exports_with_checker,
};
pub use reference_graph::ReferenceGraph;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tsrs_ast::is_identifier;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::tspath::ComparePathsOptions;
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::file_system::testing::run_in_each_file_system;
    use crate::file_system::{AbsoluteFsPath, absolute_from, reset_file_system};
    use crate::reflection::{ClassDeclaration, DeclarationNode, TypeScriptReflectionHost};
    use crate::util::typescript::get_token_at_position;

    use super::*;

    fn make_program(files: &[(&str, &str)], root_files: &[&str]) -> &'static Program {
        let vfs = vfstest::from_map(files.iter().map(|&(k, v)| (k, v)), true);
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
            root_files.iter().map(|&f| f.to_owned()).collect(),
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

    fn get_class_node(program: &'static Program, file_name: &str, class_name: &str) -> DeclarationNode {
        let sf = program
            .get_source_file(file_name)
            .unwrap_or_else(|| panic!("missing source file {file_name}"));
        for &stmt in sf.statements.nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls.node;
            }
        }
        panic!("class {class_name} not found in {file_name}");
    }

    #[test]
    fn reference_graph_tracks_chains_cycles_and_paths() {
        let mut graph = ReferenceGraph::<&'static str>::new();
        assert!(graph.is_empty());
        graph.add("origin", "alpha");
        graph.add("alpha", "beta");
        graph.add("beta", "gamma");
        assert_eq!(graph.len(), 3);
        assert!(graph.has_direct_reference(&"origin", &"alpha"));
        assert!(!graph.has_direct_reference(&"origin", &"beta"));

        let sorted_refs = |g: &ReferenceGraph<&'static str>, target: &'static str| -> Vec<&'static str> {
            let mut v: Vec<&'static str> = g.transitive_references_of(&target).into_iter().collect();
            v.sort_unstable();
            v
        };

        // Simple chain: origin -> alpha -> beta -> gamma
        assert_eq!(sorted_refs(&graph, "origin"), vec!["alpha", "beta", "gamma"]);
        assert_eq!(sorted_refs(&graph, "beta"), vec!["gamma"]);

        // Cycle safety: beta -> origin
        let mut cyclic = graph.clone();
        cyclic.add("beta", "origin");
        assert_eq!(
            sorted_refs(&cyclic, "origin"),
            vec!["alpha", "beta", "gamma", "origin"]
        );

        // Path finding: beta -> delta -> alpha
        graph.add("beta", "delta");
        graph.add("delta", "alpha");
        assert_eq!(
            graph.path_from(&"origin", &"gamma"),
            Some(vec!["origin", "alpha", "beta", "gamma"])
        );
        assert_eq!(
            graph.path_from(&"beta", &"alpha"),
            Some(vec!["beta", "delta", "alpha"])
        );
        assert_eq!(graph.path_from(&"gamma", &"beta"), None);
    }

    #[test]
    fn find_flat_index_entry_point_and_resolution_helpers() {
        run_in_each_file_system(|_os| {
            // Single source file wins regardless of name (ignoring .d.ts files).
            assert_eq!(
                find_flat_index_entry_point(&[
                    absolute_from("/src/public_api.ts"),
                    absolute_from("/src/types.d.ts"),
                ]),
                Some(absolute_from("/src/public_api.ts"))
            );

            // Multiple source files: shortest `index.ts` wins.
            assert_eq!(
                find_flat_index_entry_point(&[
                    absolute_from("/src/deep/index.ts"),
                    absolute_from("/src/index.ts"),
                    absolute_from("/index.ts"),
                ]),
                Some(absolute_from("/index.ts"))
            );

            // Multiple non-index files -> None + NG4001 diagnostic when flatModuleOutFile is set.
            let files = normalize_entry_point_input_files(&["/src/a.ts", "/src/b.ts", "/src/c.d.ts"]);
            assert_eq!(files.len(), 2);
            assert_eq!(find_flat_index_entry_point(&files), None);

            assert_eq!(resolve_flat_module_entry_point(&files, None, None), Ok(None));
            assert_eq!(resolve_flat_module_entry_point(&files, Some(""), None), Ok(None));

            let err = resolve_flat_module_entry_point(&files, Some("my-flat.js"), Some("@my/lib"))
                .expect_err("expected NG4001 diagnostic");
            assert_eq!(err.code, ng_error_code(ErrorCode::ConfigFlatModuleNoIndex));
            assert_eq!(err.flatten_message(), FLAT_MODULE_NO_INDEX_MESSAGE);

            let resolved_gen = resolve_flat_module_entry_point(
                &[absolute_from("/pkg/src/public_api.ts")],
                Some("../flat_index.js"),
                Some("@my/lib"),
            )
            .expect("valid flat module")
            .expect("generator present");
            assert_eq!(resolved_gen.flat_index_path, absolute_from("/pkg/flat_index.ts"));
            assert_eq!(resolved_gen.module_name.as_deref(), Some("@my/lib"));
            assert!(resolved_gen.should_emit());
            assert_eq!(
                resolved_gen.source_text(),
                "/**\n * Generated bundle index. Do not edit.\n */\n\nexport * from './src/public_api';\n"
            );
            let shim_sf = resolved_gen.make_top_level_shim();
            assert_eq!(shim_sf.file_name(), resolved_gen.flat_index_path.as_str());
            assert_eq!(shim_sf.statements.nodes().len(), 1);
        });

        // Also verify standalone behavior when global FileSystem is unconfigured.
        reset_file_system();
        assert_eq!(
            find_flat_index_entry_point(&[AbsoluteFsPath::new_unchecked("/lib/entry.ts")]),
            Some(AbsoluteFsPath::new_unchecked("/lib/entry.ts"))
        );
        assert_eq!(
            flat_module_entry_point_source("/lib/flat_bundle.ts", "/lib/public_api.ts"),
            "/**\n * Generated bundle index. Do not edit.\n */\n\nexport * from './public_api';\n"
        );
    }

    #[test]
    fn private_export_checker_reports_direct_deep_and_deduplicated_private_exports() {
        let program = make_program(
            &[
                (
                    "/lib/internal.ts",
                    r"
                    export class PrivateDir {}
                    export class PrivateDirModule {}
                    export class ExportedPipe {}
                    ",
                ),
                (
                    "/lib/module.ts",
                    r"
                    import { PrivateDir, PrivateDirModule, ExportedPipe } from './internal';

                    export class PublicModule {
                        deps = [PrivateDirModule, ExportedPipe];
                    }
                    export class AnotherPublicModule {
                        deps = [PrivateDir];
                    }
                    export { PrivateDir, PrivateDirModule, ExportedPipe };
                    ",
                ),
                (
                    "/lib/public_api.ts",
                    r"
                    export { PublicModule, AnotherPublicModule } from './module';
                    export { ExportedPipe as AliasedPipe } from './internal';
                    ",
                ),
            ],
            &["/lib/public_api.ts"],
        );

        let public_mod = get_class_node(program, "/lib/module.ts", "PublicModule");
        let another_public_mod = get_class_node(program, "/lib/module.ts", "AnotherPublicModule");
        let private_dir_mod = get_class_node(program, "/lib/internal.ts", "PrivateDirModule");
        let private_dir = get_class_node(program, "/lib/internal.ts", "PrivateDir");
        let exported_pipe = get_class_node(program, "/lib/internal.ts", "ExportedPipe");

        // Visibility graph:
        // PublicModule -> PrivateDirModule -> PrivateDir
        // PublicModule -> ExportedPipe (exported via alias `AliasedPipe`, so NO error!)
        // AnotherPublicModule -> PrivateDir (already reported via PublicModule -> PrivateDirModule -> PrivateDir, so deduplicated!)
        let mut ref_graph = ReferenceGraph::new();
        ref_graph.add(public_mod, private_dir_mod);
        ref_graph.add(private_dir_mod, private_dir);
        ref_graph.add(public_mod, exported_pipe);
        ref_graph.add(another_public_mod, private_dir);

        let entry_sf = program
            .get_source_file("/lib/public_api.ts")
            .expect("public_api.ts");
        let checker = PrivateExportChecker::new(&ref_graph);
        let diags = checker.check(entry_sf, program);

        assert_eq!(diags.len(), 2);

        assert_eq!(diags[0].code, ng_error_code(ErrorCode::SymbolNotExported));
        assert_eq!(diags[0].file_name.as_deref(), Some("/lib/internal.ts"));
        assert_eq!(
            diags[0].flatten_message(),
            "Unsupported private class PrivateDirModule. This class is visible to consumers via PublicModule -> PrivateDirModule, but is not exported from the top-level library entrypoint."
        );
        let tok0 = get_token_at_position(diags[0].file.unwrap(), diags[0].start.unwrap());
        assert!(is_identifier(tok0));
        assert_eq!(tok0.text(), "PrivateDirModule");

        assert_eq!(diags[1].code, ng_error_code(ErrorCode::SymbolNotExported));
        assert_eq!(diags[1].file_name.as_deref(), Some("/lib/internal.ts"));
        assert_eq!(
            diags[1].flatten_message(),
            "Unsupported private class PrivateDir. This class is visible to consumers via PublicModule -> PrivateDirModule -> PrivateDir, but is not exported from the top-level library entrypoint."
        );
        let tok1 = get_token_at_position(diags[1].file.unwrap(), diags[1].start.unwrap());
        assert!(is_identifier(tok1));
        assert_eq!(tok1.text(), "PrivateDir");

        // Verify parity when driven via `TypeScriptReflectionHost`.
        let reflection_host = TypeScriptReflectionHost::from_program(program);
        let host_diags = checker.check_with_reflection_host(entry_sf, &reflection_host);
        assert_eq!(host_diags, diags);
    }

    #[test]
    fn private_export_checker_reports_missing_entrypoint_symbol_for_non_module_script() {
        let program = make_program(&[("/script.ts", "const x = 1;\n")], &["/script.ts"]);
        let sf = program.get_source_file("/script.ts").expect("script.ts");
        let graph = ReferenceGraph::new();

        let err = try_check_for_private_exports(sf, program, &graph)
            .expect_err("non-module script has no module symbol");
        assert_eq!(
            err,
            PrivateExportCheckError::MissingEntryPointSymbol {
                file_name: "/script.ts".to_owned()
            }
        );
        assert!(check_for_private_exports(sf, program, &graph).is_empty());
    }
}
