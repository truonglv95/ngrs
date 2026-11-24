//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/reflection/test/ts_host_spec.ts`.

use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::reflection::{
    ClassDeclaration, ClassMember, ClassMemberKind, CtorParameter, Declaration, Import,
    ReflectionHost, TypeScriptReflectionHost, TypeValueReference, ViaModule,
    is_named_class_declaration,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{
    Node, get_source_file_of_node, is_class_declaration, is_identifier, is_import_declaration,
    is_property_access_expression, is_qualified_name, is_type_reference_node,
    is_variable_declaration,
};
use tsrs_compiler::Program;
use tsrs_core::P;

use crate::util::{get_declaration, make_program, setup_mock_fs, source_file_or_error};

fn find_first_import_declaration(node: P<Node>) -> Option<P<Node>> {
    fn visit(node: P<Node>, found: &mut Option<P<Node>>) {
        if found.is_some() {
            return;
        }
        if is_import_declaration(node) {
            *found = Some(node);
            return;
        }
        node.for_each_child(&mut |child| {
            visit(child, found);
            found.is_some()
        });
    }
    let mut found: Option<P<Node>> = None;
    visit(node, &mut found);
    found
}

#[derive(Clone, Copy, Debug)]
enum ExpectedParamType<'a> {
    Local(&'a str),
    Imported {
        module_name: &'a str,
        name: &'a str,
    },
}

fn arg_expression_to_string(name: P<Node>) -> String {
    if is_identifier(name) {
        name.text().to_owned()
    } else if is_property_access_expression(name) {
        let pa = name.as_property_access_expression();
        format!(
            "{}.{}",
            arg_expression_to_string(pa.expression()),
            pa.name().text()
        )
    } else {
        panic!("Unexpected node in arg expression: {:?}", name.kind());
    }
}

fn expect_parameter(
    param: &CtorParameter,
    name: &str,
    expected_type: Option<ExpectedParamType<'_>>,
    decorator: Option<&str>,
    decorator_from: Option<&str>,
) {
    assert_eq!(param.name.as_deref(), Some(name));
    match expected_type {
        None => assert!(param.type_value_reference.is_unresolved()),
        Some(exp) => {
            assert!(
                !param.type_value_reference.is_unresolved(),
                "Expected parameter {name} to have a typeValueReference, got {:?}",
                param.type_value_reference
            );
            match (&param.type_value_reference, exp) {
                (
                    TypeValueReference::Local { expression, .. },
                    ExpectedParamType::Local(type_str),
                ) => {
                    assert_eq!(arg_expression_to_string(*expression), type_str);
                }
                (
                    TypeValueReference::Imported {
                        module_name,
                        imported_name,
                        ..
                    },
                    ExpectedParamType::Imported {
                        module_name: exp_mod,
                        name: exp_name,
                    },
                ) => {
                    assert_eq!(module_name, exp_mod);
                    assert_eq!(imported_name, exp_name);
                }
                (actual, exp) => panic!(
                    "Mismatch between typeValueReference and expected type: {:?} / {actual:?} vs {exp:?}",
                    param.name
                ),
            }
        }
    }
    if let Some(dec_name) = decorator {
        let decs = param
            .decorators
            .as_ref()
            .expect("Expected parameter decorators");
        assert!(!decs.is_empty());
        assert!(decs.iter().any(|dec| {
            dec.name == dec_name
                && dec
                    .import
                    .as_ref()
                    .is_some_and(|imp| Some(imp.from.as_str()) == decorator_from)
        }));
    }
}

fn get_class_decl(program: &'static Program, raw_path: &str, name: &str) -> ClassDeclaration {
    let node = get_declaration(program, &absolute_from(raw_path), name, is_named_class_declaration);
    ClassDeclaration::try_from_node(node).expect("ClassDeclaration")
}

fn get_members(program: &'static Program) -> Vec<ClassMember> {
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    host.get_members_of_class(&clazz)
}

fn expect_member(member: &ClassMember, name: &str, kind: ClassMemberKind) {
    assert_eq!(member.name, name);
    assert_eq!(member.kind, kind);
}

// ============================================================================
// reflector -> getConstructorParameters()
// ============================================================================

#[test]
fn get_constructor_parameters_should_reflect_a_single_argument() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            class Bar {}

            class Foo {
              constructor(bar: Bar) {}
            }
        ",
    )]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 1);
    expect_parameter(
        &args[0],
        "bar",
        Some(ExpectedParamType::Local("Bar")),
        None,
        None,
    );
}

#[test]
fn get_constructor_parameters_should_reflect_a_decorated_argument() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        (
            "/dec.ts",
            r"
          export function dec(target: any, key: string, index: number) {
          }
        ",
        ),
        (
            "/entry.ts",
            r"
            import {dec} from './dec';
            class Bar {}

            class Foo {
              constructor(@dec bar: Bar) {}
            }
        ",
        ),
    ]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 1);
    expect_parameter(
        &args[0],
        "bar",
        Some(ExpectedParamType::Local("Bar")),
        Some("dec"),
        Some("./dec"),
    );
}

#[test]
fn get_constructor_parameters_should_reflect_a_decorated_argument_with_a_call() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        (
            "/dec.ts",
            r"
          export function dec(target: any, key: string, index: number) {
          }
        ",
        ),
        (
            "/entry.ts",
            r"
            import {dec} from './dec';
            class Bar {}

            class Foo {
              constructor(@dec bar: Bar) {}
            }
        ",
        ),
    ]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 1);
    expect_parameter(
        &args[0],
        "bar",
        Some(ExpectedParamType::Local("Bar")),
        Some("dec"),
        Some("./dec"),
    );
}

#[test]
fn get_constructor_parameters_should_reflect_a_decorated_argument_with_an_indirection() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        (
            "/bar.ts",
            r"
          export class Bar {}
        ",
        ),
        (
            "/entry.ts",
            r"
            import {Bar} from './bar';
            import * as star from './bar';

            class Foo {
              constructor(bar: Bar, otherBar: star.Bar) {}
            }
        ",
        ),
    ]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 2);
    expect_parameter(
        &args[0],
        "bar",
        Some(ExpectedParamType::Imported {
            module_name: "./bar",
            name: "Bar",
        }),
        None,
        None,
    );
    expect_parameter(
        &args[1],
        "otherBar",
        Some(ExpectedParamType::Imported {
            module_name: "./bar",
            name: "Bar",
        }),
        None,
        None,
    );
}

#[test]
fn get_constructor_parameters_should_reflect_an_argument_from_an_aliased_import() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        (
            "/bar.ts",
            r"
          export class Bar {}
        ",
        ),
        (
            "/entry.ts",
            r"
            import {Bar as LocalBar} from './bar';

            class Foo {
              constructor(bar: LocalBar) {}
            }
        ",
        ),
    ]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 1);
    expect_parameter(
        &args[0],
        "bar",
        Some(ExpectedParamType::Imported {
            module_name: "./bar",
            name: "Bar",
        }),
        None,
        None,
    );
}

#[test]
fn get_constructor_parameters_should_reflect_an_argument_from_a_namespace_declarations() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            export declare class Bar {}
            declare namespace i1 {
              export {
                Bar,
              }
            }

            class Foo {
              constructor(bar: i1.Bar) {}
            }
        ",
    )]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 1);
    expect_parameter(
        &args[0],
        "bar",
        Some(ExpectedParamType::Local("i1.Bar")),
        None,
        None,
    );
}

#[test]
fn get_constructor_parameters_should_reflect_an_argument_from_a_default_import() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        (
            "/bar.ts",
            r"
          export default class Bar {}
        ",
        ),
        (
            "/entry.ts",
            r"
            import Bar from './bar';

            class Foo {
              constructor(bar: Bar) {}
            }
        ",
        ),
    ]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 1);
    match &args[0].type_value_reference {
        TypeValueReference::Local {
            default_import_statement,
            ..
        } => {
            assert!(default_import_statement.is_some());
        }
        other => panic!("Expected local parameter, got {other:?}"),
    }
}

#[test]
fn get_constructor_parameters_should_reflect_a_nullable_argument() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        (
            "/bar.ts",
            r"
          export class Bar {}
        ",
        ),
        (
            "/entry.ts",
            r"
            import {Bar} from './bar';

            class Foo {
              constructor(bar: Bar|null) {}
            }
        ",
        ),
    ]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 1);
    expect_parameter(
        &args[0],
        "bar",
        Some(ExpectedParamType::Imported {
            module_name: "./bar",
            name: "Bar",
        }),
        None,
        None,
    );
}

#[test]
fn get_constructor_parameters_should_reflect_the_arguments_from_an_overloaded_constructor() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            class Bar {}
            class Baz {}

            class Foo {
              constructor(bar: Bar);
              constructor(bar: Bar, baz?: Baz) {}
            }
        ",
    )]);
    let clazz = get_class_decl(program, "/entry.ts", "Foo");
    let host = TypeScriptReflectionHost::from_program(program);
    let args = host.get_constructor_parameters(&clazz).unwrap();
    assert_eq!(args.len(), 2);
    expect_parameter(
        &args[0],
        "bar",
        Some(ExpectedParamType::Local("Bar")),
        None,
        None,
    );
    expect_parameter(
        &args[1],
        "baz",
        Some(ExpectedParamType::Local("Baz")),
        None,
        None,
    );
}

// ============================================================================
// reflector -> getImportOfIdentifier()
// ============================================================================

#[test]
fn get_import_of_identifier_should_resolve_a_direct_import() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        ("/node_modules/absolute/index.ts", "export class Target {}"),
        (
            "/entry.ts",
            r"
            import {Target} from 'absolute';
            let foo: Target;
        ",
        ),
    ]);
    let host = TypeScriptReflectionHost::from_program(program);
    let foo = get_declaration(program, &absolute_from("/entry.ts"), "foo", is_variable_declaration);
    let foo_type = foo.type_node().expect("foo.type");
    assert!(is_type_reference_node(foo_type));
    let target_id = foo_type.as_type_reference_node().type_name();
    assert!(is_identifier(target_id));

    let direct_import = host.get_import_of_identifier(target_id);
    let sf = get_source_file_of_node(foo).unwrap();
    let import_decl = find_first_import_declaration(sf.as_node()).unwrap();
    assert_eq!(
        direct_import,
        Some(Import {
            name: "Target".to_owned(),
            from: "absolute".to_owned(),
            node: import_decl,
        })
    );
}

#[test]
fn get_import_of_identifier_should_resolve_a_namespaced_import() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        ("/node_modules/absolute/index.ts", "export class Target {}"),
        (
            "/entry.ts",
            r"
            import * as abs from 'absolute';
            let foo: abs.Target;
        ",
        ),
    ]);
    let host = TypeScriptReflectionHost::from_program(program);
    let foo = get_declaration(program, &absolute_from("/entry.ts"), "foo", is_variable_declaration);
    let foo_type = foo.type_node().expect("foo.type");
    assert!(is_type_reference_node(foo_type));
    let type_name = foo_type.as_type_reference_node().type_name();
    assert!(is_qualified_name(type_name));
    let target_id = type_name.as_qualified_name().right();

    let namespaced_import = host.get_import_of_identifier(target_id);
    let sf = get_source_file_of_node(foo).unwrap();
    let import_decl = find_first_import_declaration(sf.as_node()).unwrap();
    assert_eq!(
        namespaced_import,
        Some(Import {
            name: "Target".to_owned(),
            from: "absolute".to_owned(),
            node: import_decl,
        })
    );
}

// ============================================================================
// reflector -> getDeclarationOfIdentifier()
// ============================================================================

#[test]
fn get_declaration_of_identifier_should_reflect_a_re_export() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        ("/node_modules/absolute/index.ts", "export class Target {}"),
        (
            "/local1.ts",
            "export {Target as AliasTarget} from 'absolute';",
        ),
        (
            "/local2.ts",
            "export {AliasTarget as Target} from './local1';",
        ),
        (
            "/entry.ts",
            r"
            import {Target} from './local2';
            import {Target as DirectTarget} from 'absolute';

            const target = Target;
            const directTarget = DirectTarget;
        ",
        ),
    ]);
    let target = get_declaration(
        program,
        &absolute_from("/entry.ts"),
        "target",
        is_variable_declaration,
    );
    let target_id = target.initializer().expect("target initializer");
    assert!(is_identifier(target_id));

    let direct_target = get_declaration(
        program,
        &absolute_from("/entry.ts"),
        "directTarget",
        is_variable_declaration,
    );
    let direct_target_id = direct_target
        .initializer()
        .expect("directTarget initializer");
    assert!(is_identifier(direct_target_id));

    let host = TypeScriptReflectionHost::from_program(program);
    let target_decl = host
        .get_declaration_of_identifier(target_id)
        .expect("No declaration found for Target");
    let direct_target_decl = host
        .get_declaration_of_identifier(direct_target_id)
        .expect("No declaration found for DirectTarget");

    assert_eq!(
        get_source_file_of_node(target_decl.node),
        Some(source_file_or_error(
            program,
            &absolute_from("/node_modules/absolute/index.ts")
        ))
    );
    assert!(is_class_declaration(target_decl.node));
    assert_eq!(direct_target_decl.via_module_name(), Some("absolute"));
    assert_eq!(direct_target_decl.node, target_decl.node);
}

#[test]
fn get_declaration_of_identifier_should_resolve_a_direct_import() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        ("/node_modules/absolute/index.ts", "export class Target {}"),
        (
            "/entry.ts",
            r"
            import {Target} from 'absolute';
            let foo: Target;
        ",
        ),
    ]);
    let host = TypeScriptReflectionHost::from_program(program);
    let target_decl = get_declaration(
        program,
        &absolute_from("/node_modules/absolute/index.ts"),
        "Target",
        is_class_declaration,
    );
    let foo = get_declaration(program, &absolute_from("/entry.ts"), "foo", is_variable_declaration);
    let foo_type = foo.type_node().expect("foo.type");
    assert!(is_type_reference_node(foo_type));
    let target_id = foo_type.as_type_reference_node().type_name();
    assert!(is_identifier(target_id));

    let decl = host.get_declaration_of_identifier(target_id);
    assert_eq!(
        decl,
        Some(Declaration {
            node: target_decl,
            via_module: Some(ViaModule::Module("absolute".to_owned())),
            identity: None,
        })
    );
}

#[test]
fn get_declaration_of_identifier_should_resolve_a_namespaced_import() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        ("/node_modules/absolute/index.ts", "export class Target {}"),
        (
            "/entry.ts",
            r"
            import * as abs from 'absolute';
            let foo: abs.Target;
        ",
        ),
    ]);
    let host = TypeScriptReflectionHost::from_program(program);
    let target_decl = get_declaration(
        program,
        &absolute_from("/node_modules/absolute/index.ts"),
        "Target",
        is_class_declaration,
    );
    let foo = get_declaration(program, &absolute_from("/entry.ts"), "foo", is_variable_declaration);
    let foo_type = foo.type_node().expect("foo.type");
    assert!(is_type_reference_node(foo_type));
    let type_name = foo_type.as_type_reference_node().type_name();
    assert!(is_qualified_name(type_name));
    let target_id = type_name.as_qualified_name().right();

    let decl = host.get_declaration_of_identifier(target_id);
    assert_eq!(
        decl,
        Some(Declaration {
            node: target_decl,
            via_module: Some(ViaModule::Module("absolute".to_owned())),
            identity: None,
        })
    );
}

// ============================================================================
// reflector -> getExportsOfModule()
// ============================================================================

#[test]
fn get_exports_of_module_should_handle_simple_exports() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            export const x = 10;
            export function foo() {}
            export type T = string;
            export interface I {}
            export enum E {}
        ",
    )]);
    let host = TypeScriptReflectionHost::from_program(program);
    let sf = program
        .get_source_file(absolute_from("/entry.ts").as_str())
        .unwrap();
    let exported_declarations = host.get_exports_of_module(sf.as_node()).unwrap();
    assert_eq!(
        exported_declarations
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["foo", "x", "T", "I", "E"]
    );
    assert_eq!(
        exported_declarations
            .values()
            .map(|v| v.via_module.clone())
            .collect::<Vec<_>>(),
        vec![None, None, None, None, None]
    );
}

#[test]
fn get_exports_of_module_should_handle_re_exports() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[
        ("/node_modules/absolute/index.ts", "export class Target {}"),
        (
            "/local1.ts",
            "export {Target as AliasTarget} from 'absolute';",
        ),
        (
            "/local2.ts",
            "export {AliasTarget as Target} from './local1';",
        ),
        (
            "/entry.ts",
            r"
            export {Target as Target1} from 'absolute';
            export {AliasTarget} from './local1';
            export {Target as AliasTarget2} from './local2';
            export * from 'absolute';
        ",
        ),
    ]);
    let host = TypeScriptReflectionHost::from_program(program);
    let sf = program
        .get_source_file(absolute_from("/entry.ts").as_str())
        .unwrap();
    let exported_declarations = host.get_exports_of_module(sf.as_node()).unwrap();
    assert_eq!(
        exported_declarations
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["Target1", "AliasTarget", "AliasTarget2", "Target"]
    );
    assert_eq!(
        exported_declarations
            .values()
            .map(|v| v.via_module.clone())
            .collect::<Vec<_>>(),
        vec![None, None, None, None]
    );
}

// ============================================================================
// reflector -> getMembersOfClass()
// ============================================================================

#[test]
fn get_members_of_class_should_get_string_literal_members_of_class() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            class Foo {
              'string-literal-property-member' = 'my value';
            }
        ",
    )]);
    let members = get_members(program);
    assert_eq!(members.len(), 1);
    expect_member(
        &members[0],
        "string-literal-property-member",
        ClassMemberKind::Property,
    );
}

#[test]
fn get_members_of_class_should_retrieve_method_members() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            class Foo {
              myMethod(): void {
              }
            }
        ",
    )]);
    let members = get_members(program);
    assert_eq!(members.len(), 1);
    expect_member(&members[0], "myMethod", ClassMemberKind::Method);
}

#[test]
fn get_members_of_class_should_retrieve_constructor_as_member() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            class Foo {
              constructor() {}
            }
        ",
    )]);
    let members = get_members(program);
    assert_eq!(members.len(), 1);
    expect_member(&members[0], "constructor", ClassMemberKind::Constructor);
}

#[test]
fn get_members_of_class_should_retrieve_decorators_of_member() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            declare var Input;

            class Foo {
              @Input()
              prop: string;
            }
        ",
    )]);
    let members = get_members(program);
    assert_eq!(members.len(), 1);
    let decorators = members[0].decorators.as_ref().expect("decorators");
    assert_eq!(decorators[0].name, "Input");
}

#[test]
fn get_members_of_class_identifies_static_members() {
    let _fs = setup_mock_fs();
    let (program, _) = make_program(&[(
        "/entry.ts",
        r"
            class Foo {
              static staticMember = '';
            }
        ",
    )]);
    let members = get_members(program);
    assert_eq!(members.len(), 1);
    assert!(members[0].is_static);
}
