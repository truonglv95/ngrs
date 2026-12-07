//! Port of `@angular/compiler-cli/src/ngtsc/scope/`
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/scope/`

pub mod api;
pub mod component_scope;
pub mod dependency;
pub mod local;
pub mod standalone;
pub mod typecheck;
pub mod util;

pub use api::{
    ComponentScope, ComponentScopeKind, ComponentScopeReader, ExportScope, LocalModuleScope,
    RemoteScope, ScopeData, ScopeDependency, StandaloneScope, StandaloneScopeDependency,
};
pub use component_scope::CompoundComponentScopeReader;
pub use dependency::{DtsModuleScopeResolver, MetadataDtsModuleScopeResolver};
pub use local::{
    DeclarationData, FrozenLocalModuleScopeSnapshot, LocalModuleScopeLookup,
    LocalModuleScopeRegistry, LocalNgModuleData, RefEmitterHandle,
};
pub use standalone::StandaloneComponentScopeReader;
pub use typecheck::{
    HostDirectivesLookup, TypeCheckScope, TypeCheckScopeLookup, TypeCheckScopeRegistry,
};
pub use util::{
    NotStandaloneKind, get_diagnostic_node, make_not_standalone_diagnostic,
    make_unknown_component_deferred_import_diagnostic, make_unknown_component_import_diagnostic,
};

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use indexmap::IndexMap;
    use ngrs_compiler::directive_matching::CssSelector;
    use ngrs_compiler::output::output_ast::Expression;
    use pretty_assertions::assert_eq;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::imports::{
        FnUnifiedModulesHost, Reference, ReferenceEmitter, UnifiedModulesAliasingHost,
    };
    use crate::metadata::{
        CompoundMetadataReader, CompoundMetadataRegistry, DirectiveMeta, DtsMetadataReader,
        HostDirectivesResolver, LocalMetadataRegistry, MetadataRegistry, NgModuleMeta, PipeMeta,
    };
    use crate::reflection::{ClassDeclaration, TypeScriptReflectionHost};

    const PROLOG_DTS: &str = r"
        export type ModuleMeta<A, B, C, D> = unknown;
        export type DirectiveMeta<A, B, C, D, E, F, G = never, H = false, I = never> = unknown;
        export type PipeMeta<A, B, C = false> = unknown;
    ";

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

    struct NullDtsResolver;
    impl DtsModuleScopeResolver for NullDtsResolver {
        fn resolve(&self, _ref: &Reference<ClassDeclaration>) -> Option<ExportScope> {
            None
        }
    }

    fn make_dir(cls: ClassDeclaration, selector: &str, is_component: bool, standalone: bool) -> DirectiveMeta {
        let mut meta = DirectiveMeta::new(Reference::new(cls));
        meta.selector = Some(selector.to_owned());
        meta.is_component = is_component;
        meta.is_standalone = standalone;
        meta
    }

    fn make_pipe(cls: ClassDeclaration, name: &str, standalone: bool) -> PipeMeta {
        let mut meta = PipeMeta::new(Reference::new(cls), Some(name.to_owned()));
        meta.is_standalone = standalone;
        meta
    }

    fn dep_names(scope: &ScopeData) -> Vec<String> {
        let mut names: Vec<String> = scope
            .dependencies
            .iter()
            .map(|d| d.ref_().node.name.clone())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn local_module_scope_registry_handles_chains_dedup_cycles_duplicates_and_diagnostics() {
        let program = make_program(&[(
            "/app.ts",
            r"
            export class CmpA {}
            export class DirB {}
            export class DirCI {}
            export class DirCE {}
            export class PipeP {}
            export class StandaloneDir {}
            export class PlainClass {}
            export class ModuleA {}
            export class ModuleB {}
            export class ModuleC {}
            export class CycleMod1 {}
            export class CycleMod2 {}
            export class DupDir {}
            export class DupMod1 {}
            export class DupMod2 {}
            export class BadReexportMod {}
            ",
        )]);

        let cmp_a = get_class(program, "/app.ts", "CmpA");
        let dir_b = get_class(program, "/app.ts", "DirB");
        let dir_ci = get_class(program, "/app.ts", "DirCI");
        let dir_ce = get_class(program, "/app.ts", "DirCE");
        let pipe_p = get_class(program, "/app.ts", "PipeP");
        let standalone_dir = get_class(program, "/app.ts", "StandaloneDir");
        let plain_cls = get_class(program, "/app.ts", "PlainClass");
        let mod_a = get_class(program, "/app.ts", "ModuleA");
        let mod_b = get_class(program, "/app.ts", "ModuleB");
        let mod_c = get_class(program, "/app.ts", "ModuleC");
        let cycle1 = get_class(program, "/app.ts", "CycleMod1");
        let cycle2 = get_class(program, "/app.ts", "CycleMod2");
        let dup_dir = get_class(program, "/app.ts", "DupDir");
        let dup_mod1 = get_class(program, "/app.ts", "DupMod1");
        let dup_mod2 = get_class(program, "/app.ts", "DupMod2");
        let bad_reexport_mod = get_class(program, "/app.ts", "BadReexportMod");

        let local_meta = Rc::new(LocalMetadataRegistry::new());
        let scope_reg = Rc::new(LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&local_meta),
            NullDtsResolver,
            ReferenceEmitter::new(Vec::new()),
            None,
        ));
        let registry = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&scope_reg)),
        ]);

        registry.register_directive_metadata(make_dir(cmp_a.clone(), "cmp-a", true, false));
        registry.register_directive_metadata(make_dir(dir_b.clone(), "[dirB]", false, false));
        registry.register_directive_metadata(make_dir(dir_ci.clone(), "[dirCI]", false, false));
        registry.register_directive_metadata(make_dir(dir_ce.clone(), "[dirCE]", false, false));
        registry.register_pipe_metadata(make_pipe(pipe_p.clone(), "pipeP", false));
        registry.register_directive_metadata(make_dir(standalone_dir.clone(), "[saDir]", false, true));
        registry.register_directive_metadata(make_dir(dup_dir.clone(), "[dup]", false, false));

        // ModuleC declares [DirCI, DirCE], exports [DirCE]
        let mut meta_c = NgModuleMeta::new(Reference::new(mod_c.clone()));
        meta_c.declarations = vec![Reference::new(dir_ci), Reference::new(dir_ce.clone())];
        meta_c.exports = vec![Reference::new(dir_ce)];
        registry.register_ng_module_metadata(meta_c);

        // ModuleB declares [DirB, PipeP], exports [ModuleC, DirB, PipeP]
        let mut meta_b = NgModuleMeta::new(Reference::new(mod_b.clone()));
        meta_b.declarations = vec![Reference::new(dir_b.clone()), Reference::new(pipe_p.clone())];
        meta_b.exports = vec![
            Reference::new(mod_c),
            Reference::new(dir_b.clone()),
            Reference::new(pipe_p),
        ];
        registry.register_ng_module_metadata(meta_b);

        // ModuleA declares [CmpA], imports [ModuleB, StandaloneDir], exports [DirB]
        let mut meta_a = NgModuleMeta::new(Reference::new(mod_a.clone()));
        meta_a.declarations = vec![Reference::new(cmp_a.clone())];
        meta_a.imports = vec![Reference::new(mod_b), Reference::new(standalone_dir)];
        meta_a.exports = vec![Reference::new(dir_b.clone())];
        registry.register_ng_module_metadata(meta_a);

        // Cyclic modules: CycleMod1 <-> CycleMod2
        let mut meta_cyc1 = NgModuleMeta::new(Reference::new(cycle1.clone()));
        meta_cyc1.imports = vec![Reference::new(cycle2.clone())];
        registry.register_ng_module_metadata(meta_cyc1);

        let mut meta_cyc2 = NgModuleMeta::new(Reference::new(cycle2));
        meta_cyc2.imports = vec![Reference::new(cycle1.clone())];
        registry.register_ng_module_metadata(meta_cyc2);

        // Duplicate declarations: DupDir in both DupMod1 and DupMod2
        let mut meta_dup1 = NgModuleMeta::new(Reference::new(dup_mod1.clone()));
        meta_dup1.declarations = vec![Reference::new(dup_dir.clone())];
        registry.register_ng_module_metadata(meta_dup1);

        let mut meta_dup2 = NgModuleMeta::new(Reference::new(dup_mod2.clone()));
        meta_dup2.declarations = vec![Reference::new(dup_dir.clone())];
        registry.register_ng_module_metadata(meta_dup2);

        // Bad re-export + invalid declaration
        let mut meta_bad = NgModuleMeta::new(Reference::new(bad_reexport_mod.clone()));
        meta_bad.declarations = vec![Reference::new(plain_cls)];
        meta_bad.exports = vec![Reference::new(dir_b)];
        registry.register_ng_module_metadata(meta_bad);

        // Remote scoping
        scope_reg.set_component_remote_scope(
            cmp_a.clone(),
            vec![Reference::new(cmp_a.node)],
            Vec::new(),
        );
        assert_eq!(
            scope_reg.get_remote_scope(&cmp_a).unwrap().directives.len(),
            1
        );

        // Verify ModuleA compilation & export scopes + CmpA lookup
        let scope_a = scope_reg.get_scope_of_module(&mod_a).expect("ModuleA scope");
        assert!(!scope_a.compilation.is_poisoned);
        assert_eq!(
            dep_names(&scope_a.compilation),
            vec!["CmpA", "DirB", "DirCE", "PipeP", "StandaloneDir"]
        );
        assert_eq!(dep_names(&scope_a.exported), vec!["DirB"]);
        assert!(scope_reg.get_diagnostics_of_module(&mod_a).is_none());

        let cmp_scope = scope_reg
            .get_scope_for_component(&cmp_a)
            .expect("CmpA scope");
        assert_eq!(cmp_scope.kind(), ComponentScopeKind::NgModule);

        // Verify cycle detection & diagnostic
        let cyc1_scope = scope_reg.get_scope_of_module(&cycle1).expect("CycleMod1");
        assert!(cyc1_scope.compilation.is_poisoned);
        let cyc_diags = scope_reg
            .get_diagnostics_of_module(&cycle1)
            .expect("cycle diagnostics");
        assert!(
            cyc_diags
                .iter()
                .any(|d| d.code == ng_error_code(ErrorCode::NgModuleInvalidImport))
        );

        // Verify duplicate declaration tracking & poisoning
        assert_eq!(scope_reg.get_duplicate_declarations(&dup_dir).unwrap().len(), 2);
        assert!(scope_reg.get_scope_of_module(&dup_mod1).unwrap().compilation.is_poisoned);
        assert!(scope_reg.get_scope_of_module(&dup_mod2).unwrap().compilation.is_poisoned);
        let dup_diags = scope_reg.get_duplicate_declaration_diagnostics();
        assert_eq!(dup_diags.len(), 1);
        assert_eq!(
            dup_diags[0].code,
            ng_error_code(ErrorCode::NgModuleDeclarationNotUnique)
        );

        // Verify invalid declaration & invalid re-export diagnostics
        let bad_diags = scope_reg
            .get_diagnostics_of_module(&bad_reexport_mod)
            .expect("bad module diagnostics");
        assert_eq!(bad_diags.len(), 2);
        assert_eq!(
            bad_diags[0].code,
            ng_error_code(ErrorCode::NgModuleInvalidDeclaration)
        );
        assert_eq!(
            bad_diags[1].code,
            ng_error_code(ErrorCode::NgModuleInvalidReexport)
        );
    }

    #[test]
    fn dts_scope_resolver_standalone_scope_reader_and_typecheck_scope_registry() {
        let program = make_program(&[
            (
                "/node_modules/deep/index.d.ts",
                &format!(
                    "{PROLOG_DTS}\nexport declare class DeepDir {{\n  static ɵdir: DirectiveMeta<DeepDir, '[deep]', never, {{ 'deepIn': 'deepIn' }}, {{}}, never>;\n}}\nexport declare class DeepModule {{\n  static ɵmod: ModuleMeta<DeepModule, [typeof DeepDir], never, [typeof DeepDir]>;\n}}"
                ),
            ),
            (
                "/node_modules/shallow/index.d.ts",
                &format!(
                    "{PROLOG_DTS}\nimport * as deep from 'deep';\nexport declare class ShallowPipe {{\n  static ɵpipe: PipeMeta<ShallowPipe, 'shallowPipe', false>;\n}}\nexport declare class ShallowModule {{\n  static ɵmod: ModuleMeta<ShallowModule, [typeof ShallowPipe], never, [typeof ShallowPipe, typeof deep.DeepModule]>;\n}}"
                ),
            ),
            (
                "/app.ts",
                r"
                import { ShallowModule } from 'shallow';
                export class EagerDir {}
                export class DeferredCmp {}
                export class DeferredPipe {}
                export class NonStandaloneDir {}
                export class StandaloneHostCmp {}
                export class BrokenStandaloneCmp {}
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let dts_reader = Rc::new(DtsMetadataReader::new(host));
        let local_meta = Rc::new(LocalMetadataRegistry::new());
        let full_reader = Rc::new(CompoundMetadataReader::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&dts_reader)),
        ]));

        let aliasing_host = UnifiedModulesAliasingHost::new(FnUnifiedModulesHost(
            |imported: &str, _containing: &str| {
                let trimmed = imported
                    .strip_prefix("/node_modules/")
                    .and_then(|s| s.strip_suffix("/index.d.ts"))
                    .unwrap_or(imported);
                format!("root/{trimmed}")
            },
        ));
        let dts_scope_resolver = Rc::new(MetadataDtsModuleScopeResolver::new(
            Rc::clone(&dts_reader),
            Some(Box::new(aliasing_host)),
        ));

        // Verify `.d.ts` transitive `ExportScope` + UnifiedModules aliasing
        let shallow_mod = get_class(program, "/node_modules/shallow/index.d.ts", "ShallowModule");
        let dts_export = dts_scope_resolver
            .resolve(&Reference::new(shallow_mod.clone()))
            .expect("ShallowModule export scope");
        assert_eq!(dts_export.exported.dependencies.len(), 2);
        let deep_dep = dts_export
            .exported
            .dependencies
            .iter()
            .find(|d| d.ref_().node.name == "DeepDir")
            .expect("DeepDir exported");
        match deep_dep.ref_().alias() {
            Some(Expression::External(ext)) => {
                assert_eq!(ext.value.module_name.as_deref(), Some("root/shallow"));
                assert_eq!(ext.value.name.as_deref(), Some("ɵng$root$deep$$DeepDir"));
            }
            other => panic!("expected ExternalExpr alias on DeepDir, got {other:?}"),
        }

        // Register local standalone & non-standalone traits
        let eager_dir = get_class(program, "/app.ts", "EagerDir");
        let deferred_cmp = get_class(program, "/app.ts", "DeferredCmp");
        let deferred_pipe = get_class(program, "/app.ts", "DeferredPipe");
        let non_sa_dir = get_class(program, "/app.ts", "NonStandaloneDir");
        let host_cmp = get_class(program, "/app.ts", "StandaloneHostCmp");
        let broken_cmp = get_class(program, "/app.ts", "BrokenStandaloneCmp");

        local_meta.register_directive_metadata(make_dir(eager_dir.clone(), "[eagerDir]", false, true));
        local_meta.register_directive_metadata(make_dir(
            deferred_cmp.clone(),
            "deferred-cmp",
            true,
            true,
        ));
        local_meta.register_pipe_metadata(make_pipe(deferred_pipe.clone(), "defPipe", true));
        local_meta.register_directive_metadata(make_dir(non_sa_dir.clone(), "[nonSa]", false, false));

        let mut host_meta = make_dir(host_cmp.clone(), "app-host", true, true);
        host_meta.imports = Some(vec![
            Reference::new(eager_dir),
            Reference::new(shallow_mod),
        ]);
        host_meta.deferred_imports = Some(vec![
            Reference::new(deferred_cmp),
            Reference::new(deferred_pipe),
        ]);
        host_meta.deferred_imports_by_block = Some(IndexMap::from([(
            "heroBlock".to_owned(),
            vec![Reference::new(get_class(program, "/app.ts", "DeferredCmp"))],
        )]));
        local_meta.register_directive_metadata(host_meta);

        let mut broken_meta = make_dir(broken_cmp.clone(), "broken-cmp", true, true);
        broken_meta.imports = Some(vec![Reference::new(non_sa_dir)]);
        local_meta.register_directive_metadata(broken_meta);

        let local_mod_reg = LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_reader),
            Rc::clone(&dts_scope_resolver),
            ReferenceEmitter::new(Vec::new()),
            None,
        );
        let standalone_reader = Rc::new(StandaloneComponentScopeReader::new(
            Rc::clone(&full_reader),
            &local_mod_reg,
            Rc::clone(&dts_scope_resolver),
        ));

        let st_scope = standalone_reader
            .get_standalone_scope(&host_cmp)
            .expect("StandaloneHostCmp scope");
        assert!(!st_scope.is_poisoned);
        assert!(standalone_reader.get_diagnostics_for_component(&host_cmp).is_none());

        let mut st_dep_names: Vec<String> = st_scope
            .dependencies
            .iter()
            .map(|d| d.ref_().node.name.clone())
            .collect();
        st_dep_names.sort();
        assert_eq!(
            st_dep_names,
            vec![
                "DeepDir",
                "EagerDir",
                "ShallowModule",
                "ShallowPipe",
                "StandaloneHostCmp"
            ]
        );
        assert_eq!(st_scope.deferred_dependencies.len(), 2);

        // Broken standalone component importing non-standalone directive -> poisoned + diagnostic
        let broken_scope = standalone_reader
            .get_standalone_scope(&broken_cmp)
            .expect("BrokenStandaloneCmp scope");
        assert!(broken_scope.is_poisoned);
        let broken_diags = standalone_reader
            .get_diagnostics_for_component(&broken_cmp)
            .expect("broken standalone diagnostics");
        assert_eq!(broken_diags.len(), 1);
        assert_eq!(
            broken_diags[0].code,
            ng_error_code(ErrorCode::ComponentImportNotStandalone)
        );

        // Combine scope readers & test `TypeCheckScopeRegistry`
        let compound_scope_reader = CompoundComponentScopeReader::new(vec![
            Box::new(&local_mod_reg),
            Box::new(Rc::clone(&standalone_reader)),
        ]);
        let host_dir_resolver = HostDirectivesResolver::new(Rc::clone(&full_reader));
        let tc_registry = TypeCheckScopeRegistry::new(
            &compound_scope_reader,
            Rc::clone(&full_reader),
            &host_dir_resolver,
        );

        let tc_scope = tc_registry.get_type_check_scope(&Reference::new(host_cmp));
        assert!(!tc_scope.is_poisoned);
        assert!(tc_scope.pipes.contains_key("shallowPipe"));
        assert!(tc_scope.pipes.contains_key("defPipe"));
        assert!(tc_scope.pipes.get("defPipe").unwrap().is_explicitly_deferred);

        let matcher = tc_scope.matcher.as_ref().expect("SelectorMatcher");
        let deep_matches = matcher.match_all(&CssSelector::parse("[deep]").unwrap()[0]);
        assert_eq!(deep_matches.len(), 1);
        assert_eq!(deep_matches[0].1[0].name, "DeepDir");

        let def_matches = matcher.match_all(&CssSelector::parse("deferred-cmp").unwrap()[0]);
        assert_eq!(def_matches.len(), 1);
        assert!(def_matches[0].1[0].is_explicitly_deferred);
        assert!(
            def_matches[0].1[0]
                .deferred_blocks
                .as_ref()
                .unwrap()
                .contains("heroBlock")
        );

        let tcb_pipes = tc_scope.to_tcb_pipes();
        assert_eq!(tcb_pipes.len(), 2);
        assert!(tc_scope.to_tcb_selector_matcher().is_some());
    }
}
