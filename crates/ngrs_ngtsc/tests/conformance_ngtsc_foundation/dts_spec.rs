//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/metadata/test/dts_spec.ts`.

use indexmap::IndexMap;
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::imports::{OwningModule, Reference};
use ngrs_ngtsc::metadata::{
    BaseClass, DtsMetadataReader, MetadataReader, flatten_inherited_directive_metadata,
    is_host_directive_meta_for_global_mode,
};
use ngrs_ngtsc::reflection::{
    ClassDeclaration, TypeScriptReflectionHost, is_named_class_declaration,
};
use pretty_assertions::assert_eq;
use tsrs_core::Tristate;

use crate::util::{
    default_compiler_options, load_angular_core_stub, make_program_with_options, setup_mock_fs,
    source_file_or_error,
};

fn setup_dts_test() {
    let _fs = setup_mock_fs();
    load_angular_core_stub();
}

fn dts_options() -> tsrs_core::CompilerOptions {
    let mut opts = default_compiler_options();
    opts.skip_lib_check = Tristate::True;
    opts
}

#[test]
fn dts_metadata_reader_should_not_assume_directives_are_structural() {
    setup_dts_test();
    let main_path = absolute_from("/main.d.ts");
    let (program, _) = make_program_with_options(
        &[(
            main_path.as_str(),
            r#"
          import {ViewContainerRef} from '@angular/core';
          import * as i0 from '@angular/core';

          export declare class TestDir {
            constructor(p0: ViewContainerRef);
            static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[test]", never, {}, {}, never>
          }
        "#,
        )],
        dts_options(),
    );

    let sf = source_file_or_error(program, &main_path);
    let stmt = sf.statements().nodes()[2];
    assert!(is_named_class_declaration(stmt));
    let clazz = ClassDeclaration::try_from_node(stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let meta = dts_reader
        .get_directive_metadata(&Reference::new(clazz))
        .unwrap();
    assert!(!meta.is_structural);
}

#[test]
fn dts_metadata_reader_should_identify_a_structural_directive_by_its_constructor() {
    setup_dts_test();
    let main_path = absolute_from("/main.d.ts");
    let (program, _) = make_program_with_options(
        &[(
            main_path.as_str(),
            r#"
          import {TemplateRef, ViewContainerRef} from '@angular/core';
          import * as i0 from '@angular/core';

          export declare class TestDir {
            constructor(p0: ViewContainerRef, p1: TemplateRef);
            static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[test]", never, {}, {}, never>
          }
        "#,
        )],
        dts_options(),
    );

    let sf = source_file_or_error(program, &main_path);
    let stmt = sf.statements().nodes()[2];
    assert!(is_named_class_declaration(stmt));
    let clazz = ClassDeclaration::try_from_node(stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let meta = dts_reader
        .get_directive_metadata(&Reference::new(clazz))
        .unwrap();
    assert!(meta.is_structural);
}

#[test]
fn dts_metadata_reader_should_retain_an_absolute_owning_module_for_relative_imports() {
    setup_dts_test();
    let external_path = absolute_from("/external.d.ts");
    let relative_path = absolute_from("/relative.d.ts");
    let absolute_path = absolute_from("/node_modules/absolute.d.ts");

    let (program, _) = make_program_with_options(
        &[
            (
                external_path.as_str(),
                r"
          import * as i0 from '@angular/core';
          import * as i1 from 'absolute';
          import * as i2 from './relative';

          export declare class ExternalModule {
            static ɵmod: i0.ɵɵNgModuleDeclaration<RelativeModule, [typeof i2.RelativeDir], never, [typeof i1.AbsoluteDir, typeof i2.RelativeDir]>;
          }
        ",
            ),
            (
                relative_path.as_str(),
                r"
          import * as i0 from '@angular/core';

          export declare class RelativeDir {
            static ɵdir: i0.ɵɵDirectiveDeclaration<RelativeDir, '[dir]', never, never, never, never>;
          }
        ",
            ),
            (
                absolute_path.as_str(),
                r"
          import * as i0 from '@angular/core';

          export declare class AbsoluteDir {
            static ɵdir: i0.ɵɵDirectiveDeclaration<ExternalDir, '[dir]', never, never, never, never>;
          }
        ",
            ),
        ],
        dts_options(),
    );

    let external_sf = source_file_or_error(program, &external_path);
    let stmt = external_sf.statements().nodes()[3];
    assert!(is_named_class_declaration(stmt));
    let clazz = ClassDeclaration::try_from_node(stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));

    let without_owning_module = dts_reader
        .get_ng_module_metadata(&Reference::new(clazz.clone()))
        .unwrap();
    assert_eq!(without_owning_module.exports.len(), 2);

    assert_eq!(
        without_owning_module.exports[0].best_guess_owning_module,
        Some(OwningModule::new("absolute", external_sf.file_name()))
    );
    assert_eq!(without_owning_module.exports[1].best_guess_owning_module, None);

    let owning_module = OwningModule::new("module", absolute_from("/context.ts").as_str());
    let with_owning_module = dts_reader
        .get_ng_module_metadata(&Reference::with_owning_module(
            clazz,
            Some(owning_module.clone()),
        ))
        .unwrap();
    assert_eq!(with_owning_module.exports.len(), 2);

    assert_eq!(
        with_owning_module.exports[0].best_guess_owning_module,
        Some(OwningModule::new("absolute", external_sf.file_name()))
    );
    assert_eq!(
        with_owning_module.exports[1].best_guess_owning_module,
        Some(owning_module)
    );
}

#[test]
fn dts_metadata_reader_should_identify_host_directives() {
    setup_dts_test();
    let main_path = absolute_from("/main.d.ts");
    let (program, _) = make_program_with_options(
        &[(
            main_path.as_str(),
            r#"
            import * as i0 from '@angular/core';

            export declare class SimpleHostDir {
              static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[test]", never, {}, {}, never, never, true, never>
            }

            export declare class AdvancedHostDir {
              static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[test]", never, {"input": "inputAlias"}, {"output": "outputAlias"}, never, never, true, never>
            }

            export declare class Dir {
              static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[test]", never, {}, {}, never, never, true, [
                {directive: typeof SimpleHostDir; inputs: {}; outputs: {};},
                {directive: typeof AdvancedHostDir; inputs: { "inputAlias": "customInputAlias"; }; outputs: { "outputAlias": "customOutputAlias"; };}
              ]>
            }
          "#,
        )],
        dts_options(),
    );

    let sf = source_file_or_error(program, &main_path);
    let stmt = sf.statements().nodes()[3];
    assert!(is_named_class_declaration(stmt));
    let clazz = ClassDeclaration::try_from_node(stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let meta = dts_reader
        .get_directive_metadata(&Reference::new(clazz))
        .unwrap();
    let host_directives = meta.host_directives.as_ref().expect("hostDirectives");
    assert_eq!(host_directives.len(), 2);

    assert!(is_host_directive_meta_for_global_mode(&host_directives[0]));
    assert_eq!(
        host_directives[0]
            .directive
            .as_reference()
            .and_then(Reference::debug_name),
        Some("SimpleHostDir")
    );
    assert_eq!(host_directives[0].inputs, Some(IndexMap::new()));
    assert_eq!(host_directives[0].outputs, Some(IndexMap::new()));

    assert!(is_host_directive_meta_for_global_mode(&host_directives[1]));
    assert_eq!(
        host_directives[1]
            .directive
            .as_reference()
            .and_then(Reference::debug_name),
        Some("AdvancedHostDir")
    );
    let mut expected_inputs = IndexMap::new();
    expected_inputs.insert("inputAlias".to_owned(), "customInputAlias".to_owned());
    let mut expected_outputs = IndexMap::new();
    expected_outputs.insert("outputAlias".to_owned(), "customOutputAlias".to_owned());
    assert_eq!(host_directives[1].inputs, Some(expected_inputs));
    assert_eq!(host_directives[1].outputs, Some(expected_outputs));
}

#[test]
fn dts_metadata_reader_should_read_the_post_v16_inputs_map_syntax() {
    setup_dts_test();
    let main_path = absolute_from("/main.d.ts");
    let (program, _) = make_program_with_options(
        &[(
            main_path.as_str(),
            r#"
            import * as i0 from '@angular/core';

            export declare class TestDir {
              static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[test]", never, {
                "input": {"alias": "input", "required": false},
                "otherInput": {"alias": "alias", "required": true}
              }, {}, never>
            }
          "#,
        )],
        dts_options(),
    );

    let sf = source_file_or_error(program, &main_path);
    let stmt = sf.statements().nodes()[1];
    assert!(is_named_class_declaration(stmt));
    let clazz = ClassDeclaration::try_from_node(stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let meta = dts_reader
        .get_directive_metadata(&Reference::new(clazz))
        .unwrap();

    let mut expected_direct = IndexMap::new();
    expected_direct.insert("input".to_owned(), "input".to_owned());
    expected_direct.insert("otherInput".to_owned(), "alias".to_owned());
    assert_eq!(meta.inputs.to_direct_mapped_object(), expected_direct);

    let required_props: Vec<&str> = (&meta.inputs)
        .into_iter()
        .filter(|i| i.required)
        .map(|i| i.class_property_name.as_str())
        .collect();
    assert_eq!(required_props, vec!["otherInput"]);
}

#[test]
fn dts_metadata_reader_should_read_the_pre_v16_inputs_map_syntax() {
    setup_dts_test();
    let main_path = absolute_from("/main.d.ts");
    let (program, _) = make_program_with_options(
        &[(
            main_path.as_str(),
            r#"
            import * as i0 from '@angular/core';

            export declare class TestDir {
              static ɵdir: i0.ɵɵDirectiveDeclaration<TestDir, "[test]", never, {
                "input": "input",
                "otherInput": "alias"
              }, {}, never>
            }
          "#,
        )],
        dts_options(),
    );

    let sf = source_file_or_error(program, &main_path);
    let stmt = sf.statements().nodes()[1];
    assert!(is_named_class_declaration(stmt));
    let clazz = ClassDeclaration::try_from_node(stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let meta = dts_reader
        .get_directive_metadata(&Reference::new(clazz))
        .unwrap();

    let mut expected_direct = IndexMap::new();
    expected_direct.insert("input".to_owned(), "input".to_owned());
    expected_direct.insert("otherInput".to_owned(), "alias".to_owned());
    assert_eq!(meta.inputs.to_direct_mapped_object(), expected_direct);

    let required_props: Vec<&str> = (&meta.inputs)
        .into_iter()
        .filter(|i| i.required)
        .map(|i| i.class_property_name.as_str())
        .collect();
    assert!(required_props.is_empty());
}

#[test]
fn dts_metadata_reader_should_not_fail_fatal_at_runtime_when_reference_cannot_be_resolved() {
    setup_dts_test();
    let external_path = absolute_from("/external.d.ts");
    let (program, _) = make_program_with_options(
        &[(
            external_path.as_str(),
            r"
            import * as i0 from '@angular/core';
            import * as i2 from './relative';

            export class ValidRef {}

            export declare class ExternalModule {
              static ɵmod: i0.ɵɵNgModuleDeclaration<RelativeModule, [], never, [typeof i2.InvalidTypesForIt, typeof ValidRef]>;
            }
          ",
        )],
        dts_options(),
    );

    let external_sf = source_file_or_error(program, &external_path);
    let stmt = external_sf.statements().nodes()[3];
    assert!(is_named_class_declaration(stmt));
    let clazz = ClassDeclaration::try_from_node(stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let without_owning_module = dts_reader
        .get_ng_module_metadata(&Reference::new(clazz))
        .unwrap();
    assert_eq!(without_owning_module.exports.len(), 1);
    assert!(without_owning_module.is_poisoned);
}

#[test]
fn dts_metadata_reader_should_resolve_base_class_defined_via_intermediate_variable_declaration() {
    setup_dts_test();
    let main_path = absolute_from("/main.d.ts");
    let (program, _) = make_program_with_options(
        &[(
            main_path.as_str(),
            r#"
            import * as i0 from '@angular/core';

            export declare class BaseDir {
              static ɵdir: i0.ɵɵDirectiveDeclaration<BaseDir, "[base]", never, {"baseInput": "baseInput"}, {}, never>
            }

            declare const BaseDir_base: typeof BaseDir;

            export declare class ChildDir extends BaseDir_base {
              static ɵdir: i0.ɵɵDirectiveDeclaration<ChildDir, "[child]", never, {}, {}, never>
            }
          "#,
        )],
        dts_options(),
    );

    let sf = source_file_or_error(program, &main_path);
    let base_stmt = sf.statements().nodes()[1];
    let child_stmt = sf.statements().nodes()[3];
    assert!(is_named_class_declaration(base_stmt) && is_named_class_declaration(child_stmt));
    let base_clazz = ClassDeclaration::try_from_node(base_stmt).unwrap();
    let child_clazz = ClassDeclaration::try_from_node(child_stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let meta = dts_reader
        .get_directive_metadata(&Reference::new(child_clazz.clone()))
        .unwrap();
    match &meta.base_class {
        Some(BaseClass::Reference(base_ref)) => assert_eq!(base_ref.node, base_clazz),
        other => panic!("Expected BaseClass::Reference, got {other:?}"),
    }

    let flattened =
        flatten_inherited_directive_metadata(&dts_reader, &Reference::new(child_clazz)).unwrap();
    assert_eq!(flattened.base_class, None);
    assert!(flattened.inputs.get_by_binding_property_name("baseInput").is_some());
}

#[test]
fn dts_metadata_reader_should_resolve_base_class_defined_via_intersection_with_mixin() {
    setup_dts_test();
    let main_path = absolute_from("/main.d.ts");
    let (program, _) = make_program_with_options(
        &[(
            main_path.as_str(),
            r#"
            import * as i0 from '@angular/core';

            export declare class BaseDir {
              static ɵdir: i0.ɵɵDirectiveDeclaration<BaseDir, "[base]", never, {"baseInput": "baseInput"}, {}, never>
            }

            export interface CanDisable {
              disabled: boolean;
            }
            export type Constructor<T> = new (...args: any[]) => T;

            declare const BaseDirWithMixin: typeof BaseDir & Constructor<CanDisable>;

            export declare class ChildDir extends BaseDirWithMixin {
              static ɵdir: i0.ɵɵDirectiveDeclaration<ChildDir, "[child]", never, {}, {}, never>
            }
          "#,
        )],
        dts_options(),
    );

    let sf = source_file_or_error(program, &main_path);
    let base_stmt = sf.statements().nodes()[1];
    let child_stmt = sf.statements().nodes()[5];
    assert!(is_named_class_declaration(base_stmt) && is_named_class_declaration(child_stmt));
    let base_clazz = ClassDeclaration::try_from_node(base_stmt).unwrap();
    let child_clazz = ClassDeclaration::try_from_node(child_stmt).unwrap();

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let meta = dts_reader
        .get_directive_metadata(&Reference::new(child_clazz.clone()))
        .unwrap();
    match &meta.base_class {
        Some(BaseClass::Reference(base_ref)) => assert_eq!(base_ref.node, base_clazz),
        other => panic!("Expected BaseClass::Reference, got {other:?}"),
    }

    let flattened =
        flatten_inherited_directive_metadata(&dts_reader, &Reference::new(child_clazz)).unwrap();
    assert_eq!(flattened.base_class, None);
    assert!(flattened.inputs.get_by_binding_property_name("baseInput").is_some());
}
