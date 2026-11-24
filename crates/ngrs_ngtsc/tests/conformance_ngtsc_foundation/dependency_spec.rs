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
