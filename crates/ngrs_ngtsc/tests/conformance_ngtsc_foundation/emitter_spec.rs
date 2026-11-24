//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/imports/test/emitter_spec.ts`.

use indexmap::IndexMap;
use ngrs_compiler::output::output_ast::Expression;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{LogicalFileSystem, absolute_from, basename};
use ngrs_ngtsc::imports::{
    AbsoluteModuleStrategy, EmittedReference, FnUnifiedModulesHost, ImportFlags,
    LogicalProjectStrategy, ModuleResolver, OwningModule, Reference, ReferenceEmitKind,
    ReferenceEmitResult, ReferenceEmitStrategy, RelativePathStrategy, UnifiedModulesStrategy,
};
use ngrs_ngtsc::reflection::{
    ClassDeclaration, ClassMember, CtorParameter, Declaration, DeclarationNode, Decorator,
    FunctionDefinition, Import, ReflectionHost, TypeScriptReflectionHost,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{Node, get_source_file_of_node, is_class_declaration, is_interface_declaration};
use tsrs_compiler::Program;
use tsrs_core::P;

use crate::util::{get_declaration, make_program};

fn make_strategy(
    files: &[(&str, &str)],
) -> (
    AbsoluteModuleStrategy<TypeScriptReflectionHost<'static>>,
    &'static Program,
) {
    let (program, _) = make_program(files);
    let module_resolver = ModuleResolver::from_program(program);
    let strategy = AbsoluteModuleStrategy::new(
        program,
        module_resolver,
        TypeScriptReflectionHost::from_program(program),
    );
    (strategy, program)
}

struct TestHost<'a>(TypeScriptReflectionHost<'a>);

impl ReflectionHost for TestHost<'_> {
    fn get_decorators_of_declaration(&self, declaration: DeclarationNode) -> Option<Vec<Decorator>> {
        self.0.get_decorators_of_declaration(declaration)
    }

    fn get_members_of_class(&self, clazz: &ClassDeclaration) -> Vec<ClassMember> {
        self.0.get_members_of_class(clazz)
    }

    fn get_constructor_parameters(&self, clazz: &ClassDeclaration) -> Option<Vec<CtorParameter>> {
        self.0.get_constructor_parameters(clazz)
    }

    fn get_definition_of_function(&self, fn_node: P<Node>) -> Option<FunctionDefinition> {
        self.0.get_definition_of_function(fn_node)
    }

    fn get_import_of_identifier(&self, id: P<Node>) -> Option<Import> {
        self.0.get_import_of_identifier(id)
    }

    fn get_declaration_of_identifier(&self, id: P<Node>) -> Option<Declaration> {
        self.0.get_declaration_of_identifier(id)
    }

    fn get_exports_of_module(&self, module: P<Node>) -> Option<IndexMap<String, Declaration>> {
        let real_exports = self.0.get_exports_of_module(module)?;
        let mut fake_exports = IndexMap::with_capacity(real_exports.len());
        for (name, decl) in real_exports {
            fake_exports.insert(format!("test{name}"), decl);
        }
        Some(fake_exports)
    }

    fn is_class(&self, node: P<Node>) -> bool {
        self.0.is_class(node)
    }

    fn has_base_class(&self, clazz: &ClassDeclaration) -> bool {
        self.0.has_base_class(clazz)
    }

    fn get_base_class_expression(&self, clazz: &ClassDeclaration) -> Option<P<Node>> {
        self.0.get_base_class_expression(clazz)
    }

    fn get_generic_arity_of_class(&self, clazz: &ClassDeclaration) -> Option<usize> {
        self.0.get_generic_arity_of_class(clazz)
    }

    fn get_variable_value(&self, declaration: P<Node>) -> Option<P<Node>> {
        self.0.get_variable_value(declaration)
    }

    fn is_statically_exported(&self, decl: P<Node>) -> bool {
        self.0.is_statically_exported(decl)
    }

    fn get_adjacent_name_of_class(&self, clazz: &ClassDeclaration) -> P<Node> {
        self.0.get_adjacent_name_of_class(clazz)
    }
}

// ============================================================================
// AbsoluteModuleStrategy
// ============================================================================

#[test]
fn absolute_module_strategy_should_not_generate_an_import_for_a_reference_without_owning_module() {
    run_in_each_file_system(|_os| {
        let (strategy, program) = make_strategy(&[
            ("/node_modules/external.d.ts", "export declare class Foo {}"),
            ("/context.ts", "export class Context {}"),
        ]);
        let decl = get_declaration(
            program,
            &absolute_from("/node_modules/external.d.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();

        let reference = Reference::new(decl);
        let emitted = strategy.emit(&reference, context, ImportFlags::None);
        assert_eq!(emitted, None);
    });
}

#[test]
fn absolute_module_strategy_should_prefer_non_aliased_exports() {
    run_in_each_file_system(|_os| {
        let (strategy, program) = make_strategy(&[
            (
                "/node_modules/external.d.ts",
                r"
             declare class Foo {}
             export {Foo as A};
             export {Foo};
             export {Foo as B};
           ",
            ),
            ("/context.ts", "export class Context {}"),
        ]);
        let decl = get_declaration(
            program,
            &absolute_from("/node_modules/external.d.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();

        let reference = Reference::with_owning_module(
            decl,
            Some(OwningModule::new("external", context.file_name())),
        );
        let emitted = strategy
            .emit(&reference, context, ImportFlags::None)
            .expect("Reference should be emitted");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Success);
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = emitted
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("Foo"));
        assert_eq!(ext.value.module_name.as_deref(), Some("external"));
    });
}

#[test]
fn absolute_module_strategy_should_generate_an_import_using_the_exported_name_of_the_declaration() {
    run_in_each_file_system(|_os| {
        let (strategy, program) = make_strategy(&[
            (
                "/node_modules/external.d.ts",
                r"
            declare class Foo {}
            export {Foo as Bar};
          ",
            ),
            ("/context.ts", "export class Context {}"),
        ]);
        let decl = get_declaration(
            program,
            &absolute_from("/node_modules/external.d.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();

        let reference = Reference::with_owning_module(
            decl,
            Some(OwningModule::new("external", context.file_name())),
        );
        let emitted = strategy
            .emit(&reference, context, ImportFlags::None)
            .expect("Reference should be emitted");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Success);
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = emitted
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("Bar"));
        assert_eq!(ext.value.module_name.as_deref(), Some("external"));
    });
}

#[test]
#[should_panic(
    expected = "Importing a type-only declaration of type InterfaceDeclaration in a value position is not allowed."
)]
fn absolute_module_strategy_should_throw_when_generating_an_import_to_a_type_only_declaration_when_not_allowed()
{
    run_in_each_file_system(|_os| {
        let (strategy, program) = make_strategy(&[
            (
                "/node_modules/external.d.ts",
                "export declare interface Foo {}",
            ),
            ("/context.ts", "export class Context {}"),
        ]);
        let decl = get_declaration(
            program,
            &absolute_from("/node_modules/external.d.ts"),
            "Foo",
            is_interface_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();

        let reference = Reference::with_owning_module(
            decl,
            Some(OwningModule::new("external", context.file_name())),
        );
        let _ = strategy.emit(&reference, context, ImportFlags::None);
    });
}

#[test]
fn absolute_module_strategy_should_generate_an_import_to_a_type_only_declaration_when_allowed() {
    run_in_each_file_system(|_os| {
        let (strategy, program) = make_strategy(&[
            (
                "/node_modules/external.d.ts",
                "export declare interface Foo {}",
            ),
            ("/context.ts", "export class Context {}"),
        ]);
        let decl = get_declaration(
            program,
            &absolute_from("/node_modules/external.d.ts"),
            "Foo",
            is_interface_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();

        let reference = Reference::with_owning_module(
            decl,
            Some(OwningModule::new("external", context.file_name())),
        );
        let emitted = strategy
            .emit(&reference, context, ImportFlags::AllowTypeImports)
            .expect("Reference should be emitted");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Success);
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = emitted
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("Foo"));
        assert_eq!(ext.value.module_name.as_deref(), Some("external"));
    });
}

// ============================================================================
// LogicalProjectStrategy
// ============================================================================

#[test]
fn logical_project_strategy_should_enumerate_exports_with_the_reflection_host() {
    run_in_each_file_system(|_os| {
        let (program, host) = make_program(&[
            ("/index.ts", "export class Foo {}"),
            ("/context.ts", "export class Context {}"),
        ]);
        let logical_fs = LogicalFileSystem::new(vec![absolute_from("/")], &host);
        let strategy = LogicalProjectStrategy::new(
            TestHost(TypeScriptReflectionHost::from_program(program)),
            logical_fs,
        );
        let decl = get_declaration(
            program,
            &absolute_from("/index.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();
        let ref_ = strategy
            .emit(&Reference::new(decl), context, ImportFlags::None)
            .expect("Reference should be emitted");
        assert_eq!(ref_.kind(), ReferenceEmitKind::Success);
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = ref_
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("testFoo"));
    });
}

#[test]
fn logical_project_strategy_should_prefer_non_aliased_exports() {
    run_in_each_file_system(|_os| {
        let (program, host) = make_program(&[
            (
                "/index.ts",
                r"
             declare class Foo {}
             export {Foo as A};
             export {Foo};
             export {Foo as B};
           ",
            ),
            ("/context.ts", "export class Context {}"),
        ]);
        let logical_fs = LogicalFileSystem::new(vec![absolute_from("/")], &host);
        let strategy =
            LogicalProjectStrategy::new(TypeScriptReflectionHost::from_program(program), logical_fs);
        let decl = get_declaration(
            program,
            &absolute_from("/index.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();
        let emitted = strategy
            .emit(&Reference::new(decl), context, ImportFlags::None)
            .expect("Reference should be emitted");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Success);
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = emitted
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("Foo"));
        assert_eq!(ext.value.module_name.as_deref(), Some("./index"));
    });
}

#[test]
fn logical_project_strategy_should_never_use_relative_imports_outside_of_the_logical_filesystem_for_source_files()
{
    run_in_each_file_system(|_os| {
        let (program, host) = make_program(&[
            ("/app/context.ts", "export {};"),
            ("/foo.ts", "export declare class Foo {}"),
        ]);
        let logical_fs = LogicalFileSystem::new(vec![absolute_from("/app")], &host);
        let strategy =
            LogicalProjectStrategy::new(TypeScriptReflectionHost::from_program(program), logical_fs);
        let decl = get_declaration(
            program,
            &absolute_from("/foo.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/app/context.ts").as_str())
            .unwrap();
        let emitted = strategy
            .emit(
                &Reference::new(decl),
                context,
                ImportFlags::AllowRelativeDtsImports,
            )
            .expect("Reference emit should have failed");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Failed);
        let decl_sf = get_source_file_of_node(decl).unwrap();
        assert_eq!(
            emitted.as_failed().unwrap().reason,
            format!(
                "The file {} is outside of the configured 'rootDir'.",
                decl_sf.file_name()
            )
        );
    });
}

#[test]
fn logical_project_strategy_should_use_relative_imports_outside_of_the_logical_filesystem_for_declaration_files_if_allowed()
{
    run_in_each_file_system(|_os| {
        let (program, host) = make_program(&[
            ("/app/context.ts", "export {};"),
            ("/foo.d.ts", "export declare class Foo {}"),
        ]);
        let logical_fs = LogicalFileSystem::new(vec![absolute_from("/app")], &host);
        let strategy =
            LogicalProjectStrategy::new(TypeScriptReflectionHost::from_program(program), logical_fs);
        let decl = get_declaration(
            program,
            &absolute_from("/foo.d.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/app/context.ts").as_str())
            .unwrap();
        let emitted = strategy
            .emit(
                &Reference::new(decl),
                context,
                ImportFlags::AllowRelativeDtsImports,
            )
            .expect("Reference should be emitted");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Success);
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = emitted
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("Foo"));
        assert_eq!(ext.value.module_name.as_deref(), Some("../foo"));
    });
}

#[test]
fn logical_project_strategy_should_not_use_relative_imports_outside_of_the_logical_filesystem_for_declaration_files_if_not_allowed()
{
    run_in_each_file_system(|_os| {
        let (program, host) = make_program(&[
            ("/app/context.ts", "export {};"),
            ("/foo.d.ts", "export declare class Foo {}"),
        ]);
        let logical_fs = LogicalFileSystem::new(vec![absolute_from("/app")], &host);
        let strategy =
            LogicalProjectStrategy::new(TypeScriptReflectionHost::from_program(program), logical_fs);
        let decl = get_declaration(
            program,
            &absolute_from("/foo.d.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/app/context.ts").as_str())
            .unwrap();
        let emitted = strategy
            .emit(&Reference::new(decl), context, ImportFlags::None)
            .expect("Reference emit should have failed");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Failed);
        let decl_sf = get_source_file_of_node(decl).unwrap();
        assert_eq!(
            emitted.as_failed().unwrap().reason,
            format!(
                "The file {} is outside of the configured 'rootDir'.",
                decl_sf.file_name()
            )
        );
    });
}

// ============================================================================
// RelativePathStrategy
// ============================================================================

#[test]
fn relative_path_strategy_should_prefer_non_aliased_exports() {
    run_in_each_file_system(|_os| {
        let (program, _) = make_program(&[
            (
                "/index.ts",
                r"
             declare class Foo {}
             export {Foo as A};
             export {Foo};
             export {Foo as B};
           ",
            ),
            ("/context.ts", "export class Context {}"),
        ]);
        let strategy = RelativePathStrategy::new(TypeScriptReflectionHost::from_program(program));
        let decl = get_declaration(
            program,
            &absolute_from("/index.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();
        let emitted = strategy
            .emit_relative(&Reference::new(decl), context)
            .expect("Reference should be emitted");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Success);
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = emitted
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("Foo"));
        assert_eq!(ext.value.module_name.as_deref(), Some("./index"));
    });
}

#[test]
fn relative_path_strategy_should_drop_tsx_extension() {
    run_in_each_file_system(|_os| {
        let (program, _) = make_program(&[
            ("/index.tsx", "export class Foo {}"),
            ("/context.ts", "export class Context {}"),
        ]);
        let strategy = RelativePathStrategy::new(TypeScriptReflectionHost::from_program(program));
        let decl = get_declaration(
            program,
            &absolute_from("/index.tsx"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();
        let emitted = strategy
            .emit_relative(&Reference::new(decl), context)
            .expect("Reference should be emitted");
        assert_eq!(emitted.kind(), ReferenceEmitKind::Success);
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = emitted
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("Foo"));
        assert_eq!(ext.value.module_name.as_deref(), Some("./index"));
    });
}

// ============================================================================
// UnifiedModulesStrategy
// ============================================================================

#[test]
fn unified_modules_strategy_should_prefer_non_aliased_exports() {
    run_in_each_file_system(|_os| {
        let (program, _) = make_program(&[
            (
                "/index.ts",
                r"
             declare class Foo {}
             export {Foo as A};
             export {Foo};
             export {Foo as B};
           ",
            ),
            ("/context.ts", "export class Context {}"),
        ]);
        let host = FnUnifiedModulesHost(|imported_file_path: &str, _containing: &str| {
            basename(imported_file_path, Some(".ts")).into_string()
        });
        let strategy =
            UnifiedModulesStrategy::new(TypeScriptReflectionHost::from_program(program), host);
        let decl = get_declaration(
            program,
            &absolute_from("/index.ts"),
            "Foo",
            is_class_declaration,
        );
        let context = program
            .get_source_file(absolute_from("/context.ts").as_str())
            .unwrap();
        let emitted = strategy
            .emit(&Reference::new(decl), context, ImportFlags::None)
            .expect("Reference should be emitted");
        let ReferenceEmitResult::Emitted(EmittedReference {
            expression: Expression::External(ext),
            ..
        }) = emitted
        else {
            panic!("Reference should be emitted as ExternalExpr");
        };
        assert_eq!(ext.value.name.as_deref(), Some("Foo"));
        assert_eq!(ext.value.module_name.as_deref(), Some("index"));
    });
}
