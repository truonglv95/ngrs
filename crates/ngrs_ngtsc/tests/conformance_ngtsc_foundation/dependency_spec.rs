//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/scope/test/dependency_spec.ts`.

use indexmap::IndexMap;
use ngrs_compiler::output::output_ast::{Expression, ExternalReference};
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::imports::{
    AliasingHost, FnUnifiedModulesHost, OwningModule, Reference, UnifiedModulesAliasingHost,
};
use ngrs_ngtsc::metadata::DtsMetadataReader;
use ngrs_ngtsc::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
use ngrs_ngtsc::scope::{DtsModuleScopeResolver, ExportScope, MetadataDtsModuleScopeResolver};
use pretty_assertions::assert_eq;
use tsrs_ast::get_source_file_of_node;

use crate::util::{make_program, setup_mock_fs};

const PROLOG: &str = r"
export declare type ModuleMeta<A, B, C, D> = never;
export declare type ComponentMeta<A, B, C, D, E, F> = never;
export declare type DirectiveMeta<A, B, C, D, E, F> = never;
export declare type PipeMeta<A, B> = never;
";

fn test_unified_modules_host() -> FnUnifiedModulesHost<fn(&str, &str) -> String> {
    FnUnifiedModulesHost(|imported: &str, _containing: &str| {
        let suffix = "/index.d.ts";
        let without_suffix = imported
            .strip_suffix(suffix)
            .expect("expected .../node_modules/<pkg>/index.d.ts");
        let pkg = without_suffix
            .rsplit('/')
            .next()
            .expect("module segment");
        format!("root/{pkg}")
    })
}

fn make_test_env<'a>(
    modules: &[(&str, &str)],
    alias_generator: Option<Box<dyn AliasingHost + 'a>>,
) -> (
    MetadataDtsModuleScopeResolver<'a, DtsMetadataReader<TypeScriptReflectionHost<'static>>>,
    IndexMap<String, Reference<ClassDeclaration>>,
) {
    let _fs = setup_mock_fs();
    let owned_files: Vec<(String, String)> = modules
        .iter()
        .map(|&(module_name, body)| {
            let path = absolute_from(&format!("/node_modules/{module_name}/index.d.ts")).into_string();
            let contents = format!("{PROLOG}{body}");
            (path, contents)
        })
        .collect();
    let borrowed: Vec<(&str, &str)> = owned_files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let (program, _) = make_program(&borrowed);

    let reflector = TypeScriptReflectionHost::from_program(program);
    let mut refs = IndexMap::new();
    for &sf in program.get_source_files() {
        if let Some(exports) = reflector.get_exports_of_module(sf.as_node()) {
            for (name, decl) in exports {
                if let Some(cls) = ClassDeclaration::try_from_node(decl.node) {
                    refs.insert(name, Reference::new(cls));
                }
            }
        }
    }

    let resolver = MetadataDtsModuleScopeResolver::new(
        DtsMetadataReader::new(reflector),
        alias_generator,
    );
    (resolver, refs)
}

fn scope_to_refs(scope: &ExportScope) -> Vec<Reference<ClassDeclaration>> {
    let mut list: Vec<Reference<ClassDeclaration>> = scope
        .exported
        .dependencies
        .iter()
        .map(|dep| dep.ref_().clone())
        .collect();
    list.sort_by(|a, b| a.debug_name().unwrap().cmp(b.debug_name().unwrap()));
    list
}

fn get_alias(ref_: &Reference<ClassDeclaration>) -> Option<&ExternalReference> {
    match ref_.alias() {
        Some(Expression::External(ext)) => Some(&ext.value),
        _ => None,
    }
}

#[test]
fn metadata_dts_module_scope_resolver_should_produce_an_accurate_scope_for_a_basic_ng_module() {
    let (resolver, refs) = make_test_env(
        &[(
            "test",
            r"
        export declare class Dir {
          static ɵdir: DirectiveMeta<Dir, '[dir]', ['exportAs'], {'input': 'input2'},
            {'output': 'output2'}, ['query']>;
        }

        export declare class Module {
          static ɵmod: ModuleMeta<Module, [typeof Dir], never, [typeof Dir]>;
        }
      ",
        )],
        None,
    );
    let dir = &refs["Dir"];
    let module = &refs["Module"];
    let scope = resolver.resolve(module).unwrap();
    assert_eq!(scope_to_refs(&scope), vec![dir.clone()]);
}

#[test]
fn metadata_dts_module_scope_resolver_should_produce_an_accurate_scope_when_a_module_is_exported() {
    let (resolver, refs) = make_test_env(
        &[(
            "test",
            r"
        export declare class Dir {
          static ɵdir: DirectiveMeta<Dir, '[dir]', never, never, never, never>;
        }

        export declare class ModuleA {
          static ɵmod: ModuleMeta<ModuleA, [typeof Dir], never, [typeof Dir]>;
        }

        export declare class ModuleB {
          static ɵmod: ModuleMeta<ModuleB, never, never, [typeof ModuleA]>;
        }
      ",
        )],
        None,
    );
    let dir = &refs["Dir"];
    let module_b = &refs["ModuleB"];
    let scope = resolver.resolve(module_b).unwrap();
    assert_eq!(scope_to_refs(&scope), vec![dir.clone()]);
}

#[test]
fn metadata_dts_module_scope_resolver_should_resolve_correctly_across_modules() {
    let (resolver, refs) = make_test_env(
        &[
            (
                "declaration",
                r"
          export declare class Dir {
            static ɵdir: DirectiveMeta<Dir, '[dir]', never, never, never, never>;
          }

          export declare class ModuleA {
            static ɵmod: ModuleMeta<ModuleA, [typeof Dir], never, [typeof Dir]>;
          }
        ",
            ),
            (
                "exported",
                r"
          import * as d from 'declaration';

          export declare class ModuleB {
            static ɵmod: ModuleMeta<ModuleB, never, never, [typeof d.ModuleA]>;
          }
        ",
            ),
        ],
        None,
    );
    let dir = &refs["Dir"];
    let module_b = &refs["ModuleB"];
    let scope = resolver.resolve(module_b).unwrap();
    assert_eq!(
        scope_to_refs(&scope)
            .into_iter()
            .map(|r| r.node)
            .collect::<Vec<_>>(),
        vec![dir.node.clone()]
    );

    let module_b_sf = get_source_file_of_node(module_b.node.node).unwrap();
    assert_eq!(
        scope.exported.dependencies[0]
            .ref_()
            .best_guess_owning_module,
        Some(OwningModule::new("declaration", module_b_sf.file_name()))
    );
}

#[test]
fn metadata_dts_module_scope_resolver_should_write_correct_aliases_for_deep_dependencies() {
    let (resolver, refs) = make_test_env(
        &[
            (
                "deep",
                r"
            export declare class DeepDir {
              static ɵdir: DirectiveMeta<DeepDir, '[deep]', never, never, never, never>;
            }

            export declare class DeepModule {
              static ɵmod: ModuleMeta<DeepModule, [typeof DeepDir], never, [typeof DeepDir]>;
            }
      ",
            ),
            (
                "middle",
                r"
            import * as deep from 'deep';

            export declare class MiddleDir {
              static ɵdir: DirectiveMeta<MiddleDir, '[middle]', never, never, never, never>;
            }

            export declare class MiddleModule {
              static ɵmod: ModuleMeta<MiddleModule, [typeof MiddleDir], never, [typeof MiddleDir, typeof deep.DeepModule]>;
            }
      ",
            ),
            (
                "shallow",
                r"
            import * as middle from 'middle';

            export declare class ShallowDir {
              static ɵdir: DirectiveMeta<ShallowDir, '[middle]', never, never, never, never>;
            }

            export declare class ShallowModule {
              static ɵmod: ModuleMeta<ShallowModule, [typeof ShallowDir], never, [typeof ShallowDir, typeof middle.MiddleModule]>;
            }
      ",
            ),
        ],
        Some(Box::new(UnifiedModulesAliasingHost::new(
            test_unified_modules_host(),
        ))),
    );
    let shallow_module = &refs["ShallowModule"];
    let scope = resolver.resolve(shallow_module).unwrap();
    let sorted = scope_to_refs(&scope);
    assert_eq!(sorted.len(), 3);
    let deep_dir = &sorted[0];
    let middle_dir = &sorted[1];
    let shallow_dir = &sorted[2];

    assert_eq!(
        get_alias(deep_dir),
        Some(&ExternalReference::new(
            Some("root/shallow"),
            Some("ɵng$root$deep$$DeepDir")
        ))
    );
    assert_eq!(
        get_alias(middle_dir),
        Some(&ExternalReference::new(
            Some("root/shallow"),
            Some("ɵng$root$middle$$MiddleDir")
        ))
    );
    assert_eq!(get_alias(shallow_dir), None);
}

#[test]
fn metadata_dts_module_scope_resolver_should_write_correct_aliases_for_bare_directives_in_exports() {
    let (resolver, refs) = make_test_env(
        &[
            (
                "deep",
                r"
            export declare class DeepDir {
              static ɵdir: DirectiveMeta<DeepDir, '[deep]', never, never, never, never>;
            }

            export declare class DeepModule {
              static ɵmod: ModuleMeta<DeepModule, [typeof DeepDir], never, [typeof DeepDir]>;
            }
    ",
            ),
            (
                "middle",
                r"
            import * as deep from 'deep';

            export declare class MiddleDir {
              static ɵdir: DirectiveMeta<MiddleDir, '[middle]', never, never, never, never>;
            }

            export declare class MiddleModule {
              static ɵmod: ModuleMeta<MiddleModule, [typeof MiddleDir], [typeof deep.DeepModule], [typeof MiddleDir, typeof deep.DeepDir]>;
            }
    ",
            ),
            (
                "shallow",
                r"
            import * as middle from 'middle';

            export declare class ShallowDir {
              static ɵdir: DirectiveMeta<ShallowDir, '[middle]', never, never, never, never>;
            }

            export declare class ShallowModule {
              static ɵmod: ModuleMeta<ShallowModule, [typeof ShallowDir], never, [typeof ShallowDir, typeof middle.MiddleModule]>;
            }
    ",
            ),
        ],
        Some(Box::new(UnifiedModulesAliasingHost::new(
            test_unified_modules_host(),
        ))),
    );
    let shallow_module = &refs["ShallowModule"];
    let scope = resolver.resolve(shallow_module).unwrap();
    let sorted = scope_to_refs(&scope);
    assert_eq!(sorted.len(), 3);
    let deep_dir = &sorted[0];
    let middle_dir = &sorted[1];
    let shallow_dir = &sorted[2];

    assert_eq!(
        get_alias(deep_dir),
        Some(&ExternalReference::new(
            Some("root/shallow"),
            Some("ɵng$root$deep$$DeepDir")
        ))
    );
    assert_eq!(
        get_alias(middle_dir),
        Some(&ExternalReference::new(
            Some("root/shallow"),
            Some("ɵng$root$middle$$MiddleDir")
        ))
    );
    assert_eq!(get_alias(shallow_dir), None);
}

#[test]
fn metadata_dts_module_scope_resolver_should_not_use_an_alias_if_a_directive_is_declared_in_the_same_file_as_the_re_exporting_module()
{
    let (resolver, refs) = make_test_env(
        &[(
            "module",
            r"
                export declare class DeepDir {
                  static ɵdir: DirectiveMeta<DeepDir, '[deep]', never, never, never, never>;
                }

                export declare class DeepModule {
                  static ɵmod: ModuleMeta<DeepModule, [typeof DeepDir], never, [typeof DeepDir]>;
                }

                export declare class DeepExportModule {
                  static ɵmod: ModuleMeta<DeepExportModule, never, never, [typeof DeepModule]>;
                }
              ",
        )],
        Some(Box::new(UnifiedModulesAliasingHost::new(
            test_unified_modules_host(),
        ))),
    );
    let deep_export_module = &refs["DeepExportModule"];
    let scope = resolver.resolve(deep_export_module).unwrap();
    let sorted = scope_to_refs(&scope);
    assert_eq!(sorted.len(), 1);
    assert_eq!(get_alias(&sorted[0]), None);
}

#[test]
fn parallel_metadata_dts_module_scope_resolver_never_drops_shared_transitive_exports_under_concurrency()
{
    let modules = &[(
        "forms",
        r"
        export declare class MaxLengthValidator {
          static ɵdir: DirectiveMeta<MaxLengthValidator, '[maxlength]', never, {'maxlength': 'maxlength'}, never, never>;
        }
        export declare class FormControlDirective {
          static ɵdir: DirectiveMeta<FormControlDirective, '[formControl]', never, {'formControl': 'formControl'}, never, never>;
        }
        export declare class NgModel {
          static ɵdir: DirectiveMeta<NgModel, '[ngModel]', never, {'ngModel': 'ngModel'}, never, never>;
        }
        export declare class InternalFormsSharedModule {
          static ɵmod: ModuleMeta<InternalFormsSharedModule, [typeof MaxLengthValidator], never, [typeof MaxLengthValidator]>;
        }
        export declare class FormsModule {
          static ɵmod: ModuleMeta<FormsModule, [typeof NgModel], never, [typeof InternalFormsSharedModule, typeof NgModel]>;
        }
        export declare class ReactiveFormsModule {
          static ɵmod: ModuleMeta<ReactiveFormsModule, [typeof FormControlDirective], never, [typeof InternalFormsSharedModule, typeof FormControlDirective]>;
        }
      ",
    )];

    let _fs = setup_mock_fs();
    let owned_files: Vec<(String, String)> = modules
        .iter()
        .map(|&(module_name, body)| {
            let path =
                absolute_from(&format!("/node_modules/{module_name}/index.d.ts")).into_string();
            let contents = format!("{PROLOG}{body}");
            (path, contents)
        })
        .collect();
    let borrowed: Vec<(&str, &str)> = owned_files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    let (program, _) = make_program(&borrowed);
    let reflector = TypeScriptReflectionHost::from_program(program);
    let mut refs = IndexMap::new();
    for &sf in program.get_source_files() {
        if let Some(exports) = reflector.get_exports_of_module(sf.as_node()) {
            for (name, decl) in exports {
                if let Some(cls) = ClassDeclaration::try_from_node(decl.node) {
                    refs.insert(name, Reference::new(cls));
                }
            }
        }
    }
    let forms_cls = refs["FormsModule"].node.clone();
    let reactive_cls = refs["ReactiveFormsModule"].node.clone();
    let shared_cls = refs["InternalFormsSharedModule"].node.clone();
    let maxlen_cls = refs["MaxLengthValidator"].node.clone();
    let fc_cls = refs["FormControlDirective"].node.clone();
    let ngmodel_cls = refs["NgModel"].node.clone();

    // Pre-extract `NgModuleMeta` / `DirectiveMeta` on the main thread (honoring single-threaded
    // `MockFileSystem` TSRS rules) and serve them from a `Send + Sync` `MetadataReader` that yields
    // during `InternalFormsSharedModule` lookup to force concurrent overlap across threads!
    let seed_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    use ngrs_ngtsc::metadata::MetadataReader;
    let mut mod_map = std::collections::HashMap::new();
    for cls in [&forms_cls, &reactive_cls, &shared_cls] {
        let r = Reference::new(cls.clone());
        mod_map.insert(
            cls.clone(),
            seed_reader.get_ng_module_metadata(&r).unwrap(),
        );
    }
    let mut dir_map = std::collections::HashMap::new();
    for cls in [&maxlen_cls, &fc_cls, &ngmodel_cls] {
        let r = Reference::new(cls.clone());
        dir_map.insert(
            cls.clone(),
            seed_reader.get_directive_metadata(&r).unwrap(),
        );
    }

    // Wrap pre-extracted metadata in a Sync reader keyed by `source_file_path + name`? Even better:
    // `NgModuleMeta` / `DirectiveMeta` contain `Reference` (`!Sync`), so reconstruct fresh clones
    // inside each lookup from `(name, exports)`!
    struct YieldingDtsReader {
        forms_name: String,
        reactive_name: String,
        shared_name: String,
        shared_cls: ClassDeclaration,
        maxlen_cls: ClassDeclaration,
        fc_cls: ClassDeclaration,
        ngmodel_cls: ClassDeclaration,
    }
    // SAFETY: `ClassDeclaration` holds `P<Node>` (Copy arena pointer, read-only here) + `String`;
    // no `Checker` or `MockFileSystem` is touched inside `YieldingDtsReader`.
    unsafe impl Sync for YieldingDtsReader {}
    unsafe impl Send for YieldingDtsReader {}

    impl MetadataReader for &YieldingDtsReader {
        fn get_directive_metadata(
            &self,
            node: &Reference<ClassDeclaration>,
        ) -> Option<ngrs_ngtsc::metadata::DirectiveMeta> {
            let name = node.node.name.as_str();
            if !matches!(
                name,
                "MaxLengthValidator" | "FormControlDirective" | "NgModel"
            ) {
                return None;
            }
            std::thread::yield_now();
            let mut dm = ngrs_ngtsc::metadata::DirectiveMeta::new(node.clone());
            dm.selector = Some(format!("[{name}]"));
            Some(dm)
        }

        fn get_ng_module_metadata(
            &self,
            node: &Reference<ClassDeclaration>,
        ) -> Option<ngrs_ngtsc::metadata::NgModuleMeta> {
            let name = node.node.name.as_str();
            std::thread::yield_now();
            let exports = if name == self.forms_name {
                vec![
                    Reference::new(self.shared_cls.clone()),
                    Reference::new(self.ngmodel_cls.clone()),
                ]
            } else if name == self.reactive_name {
                vec![
                    Reference::new(self.shared_cls.clone()),
                    Reference::new(self.fc_cls.clone()),
                ]
            } else if name == self.shared_name {
                std::thread::yield_now();
                vec![Reference::new(self.maxlen_cls.clone())]
            } else {
                return None;
            };
            let mut mm = ngrs_ngtsc::metadata::NgModuleMeta::new(node.clone());
            mm.exports = exports;
            Some(mm)
        }

        fn get_pipe_metadata(
            &self,
            _node: &Reference<ClassDeclaration>,
        ) -> Option<ngrs_ngtsc::metadata::PipeMeta> {
            None
        }
    }

    let _ = (mod_map, dir_map);
    let reader = YieldingDtsReader {
        forms_name: "FormsModule".to_owned(),
        reactive_name: "ReactiveFormsModule".to_owned(),
        shared_name: "InternalFormsSharedModule".to_owned(),
        shared_cls,
        maxlen_cls,
        fc_cls,
        ngmodel_cls,
    };

    for round in 0..64 {
        let base = MetadataDtsModuleScopeResolver::new(&reader, None);
        let par_resolver = base
            .with_shared_cache(&reader)
            .expect("expected parallel resolver");

        std::thread::scope(|s| {
            let mut handles = Vec::new();
            for worker_id in 0..8 {
                let resolver_ref = &par_resolver;
                let target_cls = if worker_id % 2 == 0 {
                    forms_cls.clone()
                } else {
                    reactive_cls.clone()
                };
                handles.push(s.spawn(move || {
                    let target = Reference::new(target_cls);
                    let scope = resolver_ref
                        .resolve(&target)
                        .expect("expected resolved scope");
                    let names: Vec<String> = scope
                        .exported
                        .dependencies
                        .iter()
                        .filter_map(|d| d.ref_().debug_name().map(str::to_owned))
                        .collect();
                    (worker_id, names)
                }));
            }
            for h in handles {
                let (worker_id, names) = h.join().unwrap();
                assert!(
                    names.iter().any(|n| n == "MaxLengthValidator"),
                    "round {round} worker {worker_id} dropped MaxLengthValidator due to cross-thread race! got: {names:?}"
                );
            }
        });
    }
}
