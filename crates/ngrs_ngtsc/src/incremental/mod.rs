//! Port of `@angular/compiler-cli/src/ngtsc/incremental/`
//!
//! Provides incremental build tracking, physical-to-logical file & resource dependency graphs,
//! semantic symbol diffing (`Component`, `Directive`, `Pipe`, `NgModule`, `Injectable`),
//! build state persistence strategies, and `IncrementalCompilation` reconciliation.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/incremental/`

pub mod api;
pub mod dependency_tracking;
#[allow(clippy::module_inception)]
pub mod incremental;
pub mod noop;
pub mod semantic_graph;
pub mod state;
pub mod strategy;

pub use api::{
    AnalyzedRecordsProvider, DependencyTracker, IncrementalBuild, ReusableTypeCheckData,
    SourceFileKey, path_str_to_abs_path, source_file_to_abs_path,
};
pub use dependency_tracking::FileDependencyGraph;
pub use incremental::IncrementalCompilation;
pub use noop::{NOOP_INCREMENTAL_BUILD, NoopIncrementalBuild};
pub use state::{
    AnalyzedIncrementalState, DeltaIncrementalState, IncrementalState, IncrementalStateKind,
};
pub use strategy::{
    IncrementalBuildStrategy, NoopIncrementalBuildStrategy, PatchedProgramIncrementalBuildStrategy,
    TrackedIncrementalBuildStrategy,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use indexmap::{IndexMap, IndexSet};
    use ngrs_compiler::output::output_ast::{ExternalReference, import_expr};
    use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput, MappedPropertyValue};
    use pretty_assertions::assert_eq;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::semantic_graph::{
        ComponentSymbol, DirectiveSymbol, InjectableSymbol, NgModuleSymbol, PipeSymbol,
        SemanticDepGraphUpdater, SemanticReference, SemanticTypeParameter,
        are_type_parameters_equal, extract_semantic_type_parameters,
    };
    use super::*;
    use crate::file_system::testing::run_in_each_file_system;
    use crate::file_system::{
        AbsoluteFsPath, NgtscCompilerHost, absolute_from, get_file_system, get_source_file_or_error,
        into_tsrs_vfs,
    };
    use crate::metadata::{DirectiveTypeCheckMeta, InputMapping};
    use crate::perf::NOOP_PERF_RECORDER;
    use crate::reflection::ClassDeclaration;

    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let root_files: Vec<String> = files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
            .collect();
        let vfs = vfstest::from_map(files.iter().map(|&(k, v)| (k, v)), true);
        let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));

        let opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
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

    fn get_class(program: &'static Program, file_name: &str, class_name: &str) -> ClassDeclaration {
        let sf = program
            .get_source_file(file_name)
            .unwrap_or_else(|| panic!("missing source file {file_name}"));
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
        }
        panic!("class {class_name} not found in {file_name}");
    }

    fn make_inputs(pairs: &[(&str, &str, bool)]) -> ClassPropertyMapping<InputMapping> {
        let mut map = IndexMap::new();
        for &(class_prop, binding_prop, required) in pairs {
            map.insert(
                class_prop.to_owned(),
                MappedPropertyValue::Entry(InputMapping::new(
                    class_prop,
                    binding_prop,
                    false,
                    required,
                    None,
                )),
            );
        }
        ClassPropertyMapping::from_mapped_object(map)
    }

    fn make_outputs(pairs: &[(&str, &str)]) -> ClassPropertyMapping<InputOrOutput> {
        let mut map = IndexMap::new();
        for &(class_prop, binding_prop) in pairs {
            map.insert(
                class_prop.to_owned(),
                MappedPropertyValue::Entry(InputOrOutput::new(class_prop, binding_prop, false)),
            );
        }
        ClassPropertyMapping::from_mapped_object(map)
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct MockTcbData {
        code: String,
        has_inlines: bool,
    }

    impl ReusableTypeCheckData for MockTcbData {
        fn has_inlines(&self) -> bool {
            self.has_inlines
        }
    }

    #[test]
    fn treats_source_files_with_changed_versions_as_changed() {
        run_in_each_file_system(|_os| {
            let fs = get_file_system();
            let foo_path = absolute_from("/foo.ts");
            fs.write_file_str(&foo_path, "export const FOO = true;")
                .unwrap();

            let _ng_host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));
            let opts = P::new(CompilerOptions {
                target: ScriptTarget::ES2022,
                module: ModuleKind::ES_NEXT,
                no_lib: Tristate::True,
                single_threaded: Tristate::True,
                ..CompilerOptions::default()
            });
            let cmd = P::new(new_parsed_command_line(
                opts,
                vec![foo_path.as_str().to_owned()],
                Vec::new(),
                ComparePathsOptions {
                    use_case_sensitive_file_names: fs.is_case_sensitive(),
                    current_directory: fs.pwd().into_string(),
                },
            ));
            let ts_host = new_compiler_host(
                fs.pwd().as_str(),
                into_tsrs_vfs(Arc::clone(&fs)),
                &bundled::default_lib_path(),
                None,
                None,
                None,
            );
            let mut prog_opts = ProgramOptions::new(cmd, ts_host);
            prog_opts.single_threaded = Tristate::True;
            let program = new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled");

            let foo_sf = get_source_file_or_error(program, &foo_path).unwrap();
            let empty_records: IndexMap<_, Vec<String>> = IndexMap::new();

            let v1 = IndexMap::from([(foo_path.clone(), "version.1".to_owned())]);
            let first = IncrementalCompilation::<String, ()>::fresh(Some(v1));
            first.record_successful_analysis(&empty_records);
            first.record_successful_emit(foo_sf);

            // Same version -> safe to skip emit!
            let v1_same = IndexMap::from([(foo_path.clone(), "version.1".to_owned())]);
            let unchanged = IncrementalCompilation::reconcile(
                program,
                Some(v1_same),
                program,
                &first.state(),
                None,
                &NOOP_PERF_RECORDER,
            );
            unchanged.record_successful_analysis(&empty_records);
            assert!(unchanged.safe_to_skip_emit(foo_sf));

            // Changed version -> NOT safe to skip emit!
            let v2 = IndexMap::from([(foo_path, "version.2".to_owned())]);
            let second = IncrementalCompilation::incremental(
                program,
                Some(v2),
                program,
                &first.state(),
                None,
                &NOOP_PERF_RECORDER,
            );
            assert!(
                !second.is_fresh(),
                "expected incremental build (not fresh bailout) when unversioned .d.ts/lib files are unchanged"
            );
            second.record_successful_analysis(&empty_records);
            assert!(!second.safe_to_skip_emit(foo_sf));
        });
    }

    #[test]
    fn semantic_graph_invalidates_consumer_when_directive_selector_or_inputs_change_but_not_private_impl()
    {
        // Build 1: ExportedDir with selector '[myDir]' and @Input('dirAlias') value: string
        let prog1 = make_program(&[
            (
                "/dir.ts",
                "export class ExportedDir { value = ''; private helper() { return 1; } }\n",
            ),
            ("/cmp.ts", "export class AppCmp {}\n"),
        ]);
        let dir1 = get_class(prog1, "/dir.ts", "ExportedDir");
        let cmp1 = get_class(prog1, "/cmp.ts", "AppCmp");
        let dir1_sf = prog1.get_source_file("/dir.ts").unwrap();
        let cmp1_sf = prog1.get_source_file("/cmp.ts").unwrap();

        let build1 = IncrementalCompilation::<String, MockTcbData>::fresh(None);
        build1.with_semantic_dep_graph_updater(|updater| {
            let dir_sym = updater.register(DirectiveSymbol::new(
                dir1.clone(),
                Some("[myDir]".to_owned()),
                make_inputs(&[("value", "dirAlias", false)]),
                make_outputs(&[]),
                Some(vec!["myDir".to_owned()]),
                DirectiveTypeCheckMeta::default(),
                extract_semantic_type_parameters(dir1.node),
            ));
            let cmp_sym = ComponentSymbol::new(
                cmp1.clone(),
                Some("app-cmp".to_owned()),
                ClassPropertyMapping::empty(),
                ClassPropertyMapping::empty(),
                None,
                DirectiveTypeCheckMeta::default(),
                None,
            );
            cmp_sym.set_used_directives(vec![SemanticReference::local(dir_sym)]);
            updater.register(cmp_sym);
        });
        let records1 = IndexMap::from([
            (dir1_sf, vec!["ExportedDir#v1".to_owned()]),
            (cmp1_sf, vec!["AppCmp#v1".to_owned()]),
        ]);
        build1.record_successful_analysis(&records1);
        build1.record_successful_type_check(IndexMap::from([(
            AbsoluteFsPath::new_unchecked("/cmp.ts"),
            MockTcbData {
                code: "tcb_v1".to_owned(),
                has_inlines: false,
            },
        )]));
        build1.record_successful_emit(dir1_sf);
        build1.record_successful_emit(cmp1_sf);

        // Build 2: ONLY private implementation inside `/dir.ts` changes!
        // Note: `/cmp.ts` is untouched (`cmp1_sf` reused or unchanged), and `ExportedDir`'s
        // selector, inputs, outputs, exportAs, and class property names are unchanged.
        let prog2 = make_program(&[
            (
                "/dir.ts",
                "export class ExportedDir { value = 'updated'; private helper() { return 2; } }\n",
            ),
            ("/cmp.ts", "export class AppCmp {}\n"),
        ]);
        // Simulate `/dir.ts` physically changing while `/cmp.ts` is unchanged by using version map:
        let v_initial = IndexMap::from([
            (AbsoluteFsPath::new_unchecked("/dir.ts"), "1".to_owned()),
            (AbsoluteFsPath::new_unchecked("/cmp.ts"), "1".to_owned()),
        ]);
        let build1_versioned = IncrementalCompilation::<String, MockTcbData>::fresh(Some(v_initial));
        build1_versioned.with_semantic_dep_graph_updater(|updater| {
            let dir_sym = updater.register(DirectiveSymbol::new(
                dir1,
                Some("[myDir]".to_owned()),
                make_inputs(&[("value", "dirAlias", false)]),
                make_outputs(&[]),
                Some(vec!["myDir".to_owned()]),
                DirectiveTypeCheckMeta::default(),
                None,
            ));
            let cmp_sym = ComponentSymbol::new(
                cmp1,
                Some("app-cmp".to_owned()),
                ClassPropertyMapping::empty(),
                ClassPropertyMapping::empty(),
                None,
                DirectiveTypeCheckMeta::default(),
                None,
            );
            cmp_sym.set_used_directives(vec![SemanticReference::local(dir_sym)]);
            updater.register(cmp_sym);
        });
        build1_versioned.record_successful_analysis(&records1);
        build1_versioned.record_successful_type_check(IndexMap::from([(
            AbsoluteFsPath::new_unchecked("/cmp.ts"),
            MockTcbData {
                code: "tcb_v1".to_owned(),
                has_inlines: false,
            },
        )]));
        build1_versioned.record_successful_emit(dir1_sf);
        build1_versioned.record_successful_emit(cmp1_sf);

        // Reconcile Build 2 where `/dir.ts` changed (new AST in prog2), `/cmp.ts` kept AST from prog1:
        let dir2 = get_class(prog2, "/dir.ts", "ExportedDir");
        let cmp2 = get_class(prog2, "/cmp.ts", "AppCmp");
        let dir2_sf = prog2.get_source_file("/dir.ts").unwrap();

        // Test semantic graph updater directly first, and through `IncrementalCompilation`:
        let mut updater_private_change = SemanticDepGraphUpdater::new(Some(
            build1_versioned
                .state()
                .as_analyzed()
                .unwrap()
                .semantic_dep_graph
                .clone(),
        ));
        let dir2_sym = updater_private_change.register(DirectiveSymbol::new(
            dir2.clone(),
            Some("[myDir]".to_owned()),
            make_inputs(&[("value", "dirAlias", false)]),
            make_outputs(&[]),
            Some(vec!["myDir".to_owned()]),
            DirectiveTypeCheckMeta::default(),
            None,
        ));
        let cmp2_sym = ComponentSymbol::new(
            cmp2.clone(),
            Some("app-cmp".to_owned()),
            ClassPropertyMapping::empty(),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            None,
        );
        cmp2_sym.set_used_directives(vec![SemanticReference::local(dir2_sym)]);
        updater_private_change.register(cmp2_sym);

        let private_res = updater_private_change.finalize();
        // Private implementation change in ExportedDir MUST NOT invalidate `/cmp.ts` emit or TCB!
        assert!(
            private_res.needs_emit.is_empty(),
            "expected no semantic emit invalidation on private change, got {:?}",
            private_res.needs_emit
        );
        assert!(
            private_res.needs_type_check_emit.is_empty(),
            "expected no TCB invalidation on private change, got {:?}",
            private_res.needs_type_check_emit
        );

        // Case B: Backing class property name changes (`value` -> `renamedProp`), keeping public binding alias `'dirAlias'`!
        // Public API (`selector` + `bindingPropertyName`) is UNAFFECTED (so JS emit of `/cmp.ts` is NOT invalidated),
        // BUT TypeCheck API IS affected (because TCB writes to `dir.renamedProp`)!
        let mut updater_backing_field_change =
            SemanticDepGraphUpdater::new(Some(private_res.new_graph.clone()));
        let dir_backing_sym = updater_backing_field_change.register(DirectiveSymbol::new(
            dir2.clone(),
            Some("[myDir]".to_owned()),
            make_inputs(&[("renamedProp", "dirAlias", false)]),
            make_outputs(&[]),
            Some(vec!["myDir".to_owned()]),
            DirectiveTypeCheckMeta::default(),
            None,
        ));
        let cmp_backing_sym = ComponentSymbol::new(
            cmp2.clone(),
            Some("app-cmp".to_owned()),
            ClassPropertyMapping::empty(),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            None,
        );
        cmp_backing_sym.set_used_directives(vec![SemanticReference::local(dir_backing_sym)]);
        updater_backing_field_change.register(cmp_backing_sym);

        let backing_res = updater_backing_field_change.finalize();
        assert!(
            backing_res.needs_emit.is_empty(),
            "backing field rename with same alias should not invalidate component JS emit"
        );
        assert_eq!(
            backing_res.needs_type_check_emit,
            IndexSet::from([AbsoluteFsPath::new_unchecked("/cmp.ts")])
        );

        // Case C: Exported directive's selector OR public input binding name changes!
        // BOTH `needs_emit` AND `needs_type_check_emit` MUST include `/cmp.ts`!
        let mut updater_selector_change =
            SemanticDepGraphUpdater::new(Some(private_res.new_graph));
        let dir_sel_sym = updater_selector_change.register(DirectiveSymbol::new(
            dir2,
            Some("[myChangedDir]".to_owned()),
            make_inputs(&[("value", "newAlias", true)]),
            make_outputs(&[]),
            Some(vec!["myDir".to_owned()]),
            DirectiveTypeCheckMeta::default(),
            None,
        ));
        let cmp_sel_sym = ComponentSymbol::new(
            cmp2,
            Some("app-cmp".to_owned()),
            ClassPropertyMapping::empty(),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            None,
        );
        cmp_sel_sym.set_used_directives(vec![SemanticReference::local(dir_sel_sym)]);
        updater_selector_change.register(cmp_sel_sym);

        let selector_res = updater_selector_change.finalize();
        assert_eq!(
            selector_res.needs_emit,
            IndexSet::from([AbsoluteFsPath::new_unchecked("/cmp.ts")])
        );
        assert_eq!(
            selector_res.needs_type_check_emit,
            IndexSet::from([AbsoluteFsPath::new_unchecked("/cmp.ts")])
        );
        let _ = dir2_sf;
    }

    #[test]
    fn semantic_graph_handles_pipe_ng_module_injectable_inheritance_and_type_params() {
        let prog = make_program(&[
            ("/pipe.ts", "export class FmtPipe {}\n"),
            ("/mod.ts", "export class SharedModule {}\n"),
            ("/svc.ts", "export class DataSvc {}\n"),
            (
                "/generics.ts",
                "export class UnboundedDir<T> {}\nexport class BoundedDir<T extends object> {}\n",
            ),
            ("/cmp.ts", "export class HostCmp {}\n"),
        ]);

        let pipe_cls = get_class(prog, "/pipe.ts", "FmtPipe");
        let mod_cls = get_class(prog, "/mod.ts", "SharedModule");
        let svc_cls = get_class(prog, "/svc.ts", "DataSvc");
        let unbounded_cls = get_class(prog, "/generics.ts", "UnboundedDir");
        let bounded_cls = get_class(prog, "/generics.ts", "BoundedDir");
        let cmp_cls = get_class(prog, "/cmp.ts", "HostCmp");

        // Verify `extract_semantic_type_parameters` & `are_type_parameters_equal`
        let tp_unbounded = extract_semantic_type_parameters(unbounded_cls.node);
        assert_eq!(tp_unbounded, Some(vec![SemanticTypeParameter::new(false)]));
        assert!(are_type_parameters_equal(
            tp_unbounded.as_deref(),
            tp_unbounded.as_deref()
        ));

        let tp_bounded = extract_semantic_type_parameters(bounded_cls.node);
        assert_eq!(tp_bounded, Some(vec![SemanticTypeParameter::new(true)]));
        // Bounded type parameters conservatively always report unequal across rebuilds!
        assert!(!are_type_parameters_equal(
            tp_bounded.as_deref(),
            tp_bounded.as_deref()
        ));

        // Initial graph
        let mut updater1 = SemanticDepGraphUpdater::new(None);
        let pipe_ext_expr = import_expr(ExternalReference::new(Some("pkg/pipes"), Some("FmtPipe")));
        let _ = updater1.register(PipeSymbol::new(pipe_cls.clone(), "fmt"));
        let pipe_ref1 = updater1.get_semantic_reference(pipe_cls.clone(), &pipe_ext_expr);

        let base_sym1 = updater1.register(DirectiveSymbol::new(
            unbounded_cls.clone(),
            Some("[base]".to_owned()),
            make_inputs(&[("x", "x", false)]),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            tp_unbounded.clone(),
        ));
        let child_dir1 = DirectiveSymbol::new(
            bounded_cls.clone(),
            Some("[child]".to_owned()),
            ClassPropertyMapping::empty(),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            None,
        );
        child_dir1.set_base_class(Some(base_sym1));
        let child_sym1 = updater1.register(child_dir1);

        let cmp1 = ComponentSymbol::new(
            cmp_cls.clone(),
            Some("host-cmp".to_owned()),
            ClassPropertyMapping::empty(),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            None,
        );
        cmp1.set_used_directives(vec![SemanticReference::local(child_sym1)]);
        cmp1.set_used_pipes(vec![pipe_ref1]);
        let cmp_sym1 = updater1.register(cmp1);

        let ng_mod1 = NgModuleSymbol::new(mod_cls.clone(), false);
        ng_mod1.add_transitive_import_from_standalone_component(cmp_sym1);
        updater1.register(ng_mod1);
        updater1.register(InjectableSymbol::new(svc_cls.clone(), Some("root".to_owned())));

        let res1 = updater1.finalize();

        // Rebuild 2:
        // - `UnboundedDir` (base class of `child_dir`) adds a required input -> invalidates `HostCmp` TCB via inheritance chain!
        // - `FmtPipe` changes name `"fmt"` -> `"format"` -> invalidates `HostCmp` emit & TCB!
        // - `HostCmp` changes selector `"host-cmp"` -> `"new-host-cmp"` -> invalidates `SharedModule` emit via transitive standalone import!
        let mut updater2 = SemanticDepGraphUpdater::new(Some(res1.new_graph));
        let _ = updater2.register(PipeSymbol::new(pipe_cls.clone(), "format"));
        let pipe_ref2 = updater2.get_semantic_reference(pipe_cls, &pipe_ext_expr);

        let base_sym2 = updater2.register(DirectiveSymbol::new(
            unbounded_cls,
            Some("[base]".to_owned()),
            make_inputs(&[("x", "x", true)]),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            tp_unbounded,
        ));
        let child_dir2 = DirectiveSymbol::new(
            bounded_cls,
            Some("[child]".to_owned()),
            ClassPropertyMapping::empty(),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            None,
        );
        child_dir2.set_base_class(Some(base_sym2));
        let child_sym2 = updater2.register(child_dir2);

        let cmp2 = ComponentSymbol::new(
            cmp_cls,
            Some("new-host-cmp".to_owned()),
            ClassPropertyMapping::empty(),
            ClassPropertyMapping::empty(),
            None,
            DirectiveTypeCheckMeta::default(),
            None,
        );
        cmp2.set_used_directives(vec![SemanticReference::local(child_sym2)]);
        cmp2.set_used_pipes(vec![pipe_ref2]);
        let cmp_sym2 = updater2.register(cmp2);

        let ng_mod2 = NgModuleSymbol::new(mod_cls, false);
        ng_mod2.add_transitive_import_from_standalone_component(cmp_sym2);
        updater2.register(ng_mod2);
        updater2.register(InjectableSymbol::new(svc_cls, Some("root".to_owned())));

        let res2 = updater2.finalize();
        assert!(res2.needs_emit.contains(&AbsoluteFsPath::new_unchecked("/cmp.ts")));
        assert!(res2.needs_emit.contains(&AbsoluteFsPath::new_unchecked("/mod.ts")));
        assert!(
            res2.needs_type_check_emit
                .contains(&AbsoluteFsPath::new_unchecked("/cmp.ts"))
        );
    }

    #[test]
    fn file_dependency_graph_tracks_ts_and_resource_dependencies_and_delta_recovery() {
        let prog = make_program(&[
            ("/const.ts", "export const TEMPLATE_TITLE = 'Hi';\n"),
            ("/cmp.ts", "import { TEMPLATE_TITLE } from './const';\nexport class Cmp { t = TEMPLATE_TITLE; }\n"),
            ("/other.ts", "export class UnrelatedCmp {}\n"),
        ]);
        let const_sf = prog.get_source_file("/const.ts").unwrap();
        let cmp_sf = prog.get_source_file("/cmp.ts").unwrap();
        let other_sf = prog.get_source_file("/other.ts").unwrap();
        let tpl_path = AbsoluteFsPath::new_unchecked("/cmp.html");

        let v1 = IndexMap::from([
            (AbsoluteFsPath::new_unchecked("/const.ts"), "1".to_owned()),
            (AbsoluteFsPath::new_unchecked("/cmp.ts"), "1".to_owned()),
            (AbsoluteFsPath::new_unchecked("/other.ts"), "1".to_owned()),
        ]);

        // Build 1 (Analyzed)
        let build1 = IncrementalCompilation::<String, MockTcbData>::fresh(Some(v1.clone()));
        build1.dep_graph.add_dependency(cmp_sf, const_sf);
        build1
            .dep_graph
            .add_resource_dependency(cmp_sf, tpl_path.clone());
        assert_eq!(
            build1.dep_graph.get_resource_dependencies(&cmp_sf),
            vec![tpl_path.clone()]
        );

        let records1 = IndexMap::from([
            (cmp_sf, vec!["CmpAnalysis".to_owned()]),
            (other_sf, vec!["OtherAnalysis".to_owned()]),
        ]);
        build1.record_successful_analysis(&records1);
        build1.record_successful_type_check(IndexMap::from([
            (
                AbsoluteFsPath::new_unchecked("/cmp.ts"),
                MockTcbData {
                    code: "cmp_tcb".to_owned(),
                    has_inlines: false,
                },
            ),
            (
                AbsoluteFsPath::new_unchecked("/other.ts"),
                MockTcbData {
                    code: "other_tcb".to_owned(),
                    has_inlines: false,
                },
            ),
        ]));
        build1.record_successful_emit(const_sf);
        build1.record_successful_emit(cmp_sf);
        build1.record_successful_emit(other_sf);

        // Build 2: `/cmp.html` external template changes, AND Build 2 fails BEFORE `record_successful_analysis`
        // (leaving `build2.state()` in `IncrementalState::Delta`!).
        let modified_res = IndexSet::from([tpl_path]);
        let build2_failed = IncrementalCompilation::incremental(
            prog,
            Some(v1.clone()),
            prog,
            &build1.state(),
            Some(&modified_res),
            &NOOP_PERF_RECORDER,
        );
        assert_eq!(build2_failed.state().kind(), IncrementalStateKind::Delta);
        // `/cmp.ts` logically changed due to `/cmp.html`, while `/other.ts` can reuse prior analysis!
        assert_eq!(build2_failed.prior_analysis_for(cmp_sf), None);
        assert_eq!(
            build2_failed.prior_analysis_for(other_sf),
            Some(vec!["OtherAnalysis".to_owned()])
        );

        // Build 3: No new changes, reconciling against `build2_failed.state()` (Delta)!
        // Must STILL remember `/cmp.html` changed since `build1`!
        let build3 = IncrementalCompilation::incremental(
            prog,
            Some(v1),
            prog,
            &build2_failed.state(),
            None,
            &NOOP_PERF_RECORDER,
        );
        assert_eq!(build3.prior_analysis_for(cmp_sf), None);
        assert_eq!(
            build3.prior_analysis_for(other_sf),
            Some(vec!["OtherAnalysis".to_owned()])
        );
        build3.record_successful_analysis(&records1);
        assert!(!build3.safe_to_skip_emit(cmp_sf));
        assert!(build3.safe_to_skip_emit(other_sf));
        assert_eq!(build3.prior_type_checking_results_for(cmp_sf), None);
        assert_eq!(
            build3.prior_type_checking_results_for(other_sf),
            Some(MockTcbData {
                code: "other_tcb".to_owned(),
                has_inlines: false,
            })
        );
    }

    #[test]
    fn strategies_and_noop_incremental_build_behave_as_expected() {
        let prog = make_program(&[("/a.ts", "export const A = 1;\n")]);
        let a_sf = prog.get_source_file("/a.ts").unwrap();

        assert_eq!(
            <NoopIncrementalBuild as IncrementalBuild<String, ()>>::prior_analysis_for(
                &NOOP_INCREMENTAL_BUILD,
                a_sf
            ),
            None
        );
        assert_eq!(
            <NoopIncrementalBuild as IncrementalBuild<String, ()>>::prior_type_checking_results_for(
                &NOOP_INCREMENTAL_BUILD,
                a_sf
            ),
            None
        );

        let noop_strat = NoopIncrementalBuildStrategy::new();
        <NoopIncrementalBuildStrategy as IncrementalBuildStrategy<String, ()>>::set_incremental_state(
            &noop_strat,
            IncrementalState::Fresh,
            prog,
        );
        assert!(
            <NoopIncrementalBuildStrategy as IncrementalBuildStrategy<String, ()>>::get_incremental_state(
                &noop_strat,
                prog
            )
            .is_none()
        );

        let tracked = TrackedIncrementalBuildStrategy::<String, ()>::new();
        // Before `set_incremental_state`, `to_next_build_strategy` carries over `None`.
        assert!(tracked.next_tracked_strategy().state().is_none());
        tracked.set_incremental_state(IncrementalState::Fresh, prog);
        let next_tracked = tracked.next_tracked_strategy();
        assert_eq!(
            next_tracked.get_incremental_state(prog).map(|s| s.kind()),
            Some(IncrementalStateKind::Fresh)
        );

        let patched = PatchedProgramIncrementalBuildStrategy::<String, ()>::new();
        assert!(patched.get_incremental_state(prog).is_none());
        patched.set_incremental_state(IncrementalState::Fresh, prog);
        assert_eq!(
            patched.get_incremental_state(prog).map(|s| s.kind()),
            Some(IncrementalStateKind::Fresh)
        );
    }
}
