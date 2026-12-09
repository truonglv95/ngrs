//! Port of `@angular/compiler-cli/src/ngtsc/imports/` and `ImportManager`.
//!
//! Reference:
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/imports/`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/translator/src/import_manager/`

pub mod alias;
pub mod core;
pub mod core_symbols;
pub mod default;
pub mod deferred_symbol_tracker;
pub mod emitter;
pub mod find_export;
pub mod imported_symbols_tracker;
pub mod local_compilation_extra_imports_tracker;
pub mod manager;
pub mod patch_alias_reference_resolution;
pub mod reexport;
pub mod references;
pub mod resolver;

pub use alias::{
    AliasStrategy, AliasingHost, PrivateExportAliasingHost, UnifiedModulesAliasingHost,
};
pub use core::{
    ImportRewriter, NoopImportRewriter, R3SymbolsImportRewriter, validate_and_rewrite_core_symbol,
};
pub use core_symbols::{
    CORE_MODULE, CORE_SUPPORTED_SYMBOLS, lookup_core_symbol, try_validate_and_rewrite_core_symbol,
};
pub use default::{
    DefaultImportTracker, attach_alias_import_declaration, attach_default_import_declaration,
    get_alias_import_declaration, get_default_import_declaration,
};
pub use deferred_symbol_tracker::DeferredSymbolTracker;
pub use emitter::{
    AbsoluteModuleStrategy, EmittedReference, FailedEmitResult, FnUnifiedModulesHost, ImportFlags,
    ImportedFile, LocalIdentifierStrategy, LogicalProjectStrategy, ReferenceEmitKind,
    ReferenceEmitResult, ReferenceEmitStrategy, ReferenceEmitter, RelativePathStrategy,
    UnifiedModulesHost, UnifiedModulesStrategy, assert_successful_reference_emit,
};
pub use find_export::find_exported_name_of_node;
pub use imported_symbols_tracker::ImportedSymbolsTracker;
pub use local_compilation_extra_imports_tracker::LocalCompilationExtraImportsTracker;
pub use manager::{
    FinalizedImports, ImportGenerator, ImportManager, ImportManagerConfig, ImportRequest,
};
pub use patch_alias_reference_resolution::{
    AliasImportDeclaration, ReferencedAliasDeclarations, is_alias_import_declaration,
};
pub use reexport::Reexport;
pub use references::{OwningModule, Reference, ReferenceNode};
pub use resolver::ModuleResolver;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use indexmap::IndexMap;
    use ngrs_compiler::output::output_ast::{
        Expression, ExternalExpr, ExternalReference, WrappedNodeExpr,
    };
    use pretty_assertions::assert_eq;
    use tsrs_ast::{
        Node, SourceFile, SourceFileParseOptions, is_class_declaration, is_identifier,
        is_import_declaration, is_interface_declaration, is_property_access_expression,
        is_qualified_name,
    };
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptKind, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_parser::parse_source_file;
    use tsrs_printer::{PrintHandlers, PrinterOptions, new_printer};
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::file_system::testing::run_in_each_file_system;
    use crate::file_system::{
        LogicalFileSystem, NgtscCompilerHost, absolute_from, basename, get_file_system,
    };
    use crate::reflection::{
        ClassDeclaration, Declaration, DeclarationNode, ReflectionHost, TypeScriptReflectionHost,
    };

    /// Creates a lightweight single-threaded, `no_lib` `tsrs_compiler::Program` over virtual files.
    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let root_files: Vec<String> = files.iter().map(|(p, _)| (*p).to_owned()).collect();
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

    /// Creates a single-threaded, `no_lib` `Program` wired to the active `ngrs_ngtsc` `FileSystem`.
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
            experimental_decorators: Tristate::True,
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

    fn parse_ts(file_name: &str, code: &str) -> P<SourceFile> {
        let opts = SourceFileParseOptions {
            file_name: file_name.to_owned(),
            path: tsrs_core::tspath::Path::new(file_name),
            ..Default::default()
        };
        parse_source_file(opts, code, ScriptKind::TS)
    }

    fn print_sf(sf: P<SourceFile>) -> String {
        let mut printer = new_printer(PrinterOptions::default(), PrintHandlers::default(), None);
        printer.emit_source_file(sf)
    }

    fn print_expr_or_type(node: P<Node>) -> String {
        if is_identifier(node) {
            node.text().to_owned()
        } else if is_property_access_expression(node) {
            let pa = node.as_property_access_expression();
            format!("{}.{}", print_expr_or_type(pa.expression()), pa.name().text())
        } else if is_qualified_name(node) {
            let qn = node.as_qualified_name();
            format!("{}.{}", print_expr_or_type(qn.left()), qn.right().text())
        } else {
            panic!("unexpected node kind: {:?}", node.kind())
        }
    }

    fn find_decl(
        program: &'static Program,
        file_name: &str,
        name: &str,
        pred: fn(P<Node>) -> bool,
    ) -> P<Node> {
        let sf = program
            .get_source_file(file_name)
            .unwrap_or_else(|| panic!("missing source file {file_name}"));
        for &stmt in sf.statements().nodes() {
            if pred(stmt) && stmt.name().is_some_and(|n| n.text() == name) {
                return stmt;
            }
        }
        panic!("declaration {name} not found in {file_name}");
    }

    #[test]
    fn references_track_identities_ambient_aliases_and_clones() {
        let decl_sf = parse_ts("/lib/widget.ts", "export class Widget {}");
        let use_sf = parse_ts("/app/main.ts", "const arr = [Foo, Widget, Baz];");
        let widget_decl = decl_sf.statements().nodes()[0];

        let array_lit = use_sf.statements().nodes()[0]
            .as_variable_statement()
            .declaration_list()
            .as_variable_declaration_list()
            .declarations()
            .nodes()[0]
            .initializer()
            .unwrap();
        let elems = array_lit.as_array_literal_expression().elements().nodes();
        let widget_in_app = elems[1];

        let mut r = Reference::with_owning_module(
            widget_decl,
            Some(OwningModule::new("@my/lib", "/app/main.ts")),
        );
        assert_eq!(r.debug_name(), Some("Widget"));
        assert_eq!(r.owned_by_module_guess(), Some("@my/lib"));
        assert!(r.has_owning_module_guess());
        assert!(!r.is_ambient);
        assert!(!r.synthetic);
        assert!(r.get_identity_in(decl_sf).is_some());
        assert!(r.get_identity_in(use_sf).is_none());

        r.add_identifier(widget_in_app);
        assert_eq!(r.get_identity_in(use_sf), Some(widget_in_app));
        assert_eq!(r.get_identity_in_expression(array_lit), Some(widget_in_app));
        assert_eq!(
            r.get_origin_for_diagnostics(array_lit, None),
            widget_in_app
        );

        let alias_expr = Expression::External(ExternalExpr::new(
            ExternalReference::new(Some("@my/lib"), Some("ɵWidget")),
            None,
            None,
            None,
        ));
        let aliased = r.clone_with_alias(alias_expr.clone());
        assert_eq!(aliased.alias(), Some(&alias_expr));
        assert_eq!(aliased.get_identity_in(use_sf), Some(widget_in_app));

        let stripped = aliased.clone_with_no_identifiers();
        assert_eq!(stripped.alias(), Some(&alias_expr));
        assert!(stripped.get_identity_in(decl_sf).is_none());
        assert!(stripped.get_identity_in(use_sf).is_none());

        let ambient_ref = Reference::ambient(widget_decl);
        assert!(ambient_ref.is_ambient);
        assert_eq!(ambient_ref.owned_by_module_guess(), None);
    }

    #[test]
    fn absolute_module_strategy_handles_owning_modules_aliases_and_type_declarations() {
        let program = make_program(&[
            (
                "/node_modules/external/index.d.ts",
                r"
                declare class Foo {}
                export { Foo as A };
                export { Foo };
                export { Foo as B };
                declare class OnlyAliased {}
                export { OnlyAliased as PublicBar };
                export declare interface MyInterface {}
                ",
            ),
            ("/context.ts", "export class Context {}"),
        ]);

        let resolver = ModuleResolver::from_program(program);
        let host = TypeScriptReflectionHost::from_program(program);
        let strategy = AbsoluteModuleStrategy::new(program, resolver, host);
        let context = program.get_source_file("/context.ts").unwrap();

        let foo_decl = find_decl(
            program,
            "/node_modules/external/index.d.ts",
            "Foo",
            is_class_declaration,
        );
        // Without owning module -> None
        assert!(
            strategy
                .emit(&Reference::new(foo_decl), context, ImportFlags::None)
                .is_none()
        );

        // Prefers non-aliased `Foo` over `A` and `B`
        let foo_ref = Reference::with_owning_module(
            foo_decl,
            Some(OwningModule::new("external", "/context.ts")),
        );
        let emitted = strategy
            .emit(&foo_ref, context, ImportFlags::None)
            .expect("emitted Foo");
        match emitted {
            ReferenceEmitResult::Emitted(EmittedReference {
                expression: Expression::External(ext),
                imported_file,
            }) => {
                assert_eq!(ext.value.module_name.as_deref(), Some("external"));
                assert_eq!(ext.value.name.as_deref(), Some("Foo"));
                let imp_sf = imported_file.as_source_file();
                assert_eq!(
                    imp_sf.as_deref().map(SourceFile::file_name),
                    Some("/node_modules/external/index.d.ts")
                );
            }
            other => panic!("unexpected result: {other:?}"),
        }

        // Uses aliased export name `PublicBar` when `OnlyAliased` is only exported under an alias
        let aliased_decl = find_decl(
            program,
            "/node_modules/external/index.d.ts",
            "OnlyAliased",
            is_class_declaration,
        );
        let aliased_ref = Reference::with_owning_module(
            aliased_decl,
            Some(OwningModule::new("external", "/context.ts")),
        );
        let emitted_alias = strategy
            .emit(&aliased_ref, context, ImportFlags::None)
            .expect("emitted PublicBar");
        match emitted_alias {
            ReferenceEmitResult::Emitted(EmittedReference {
                expression: Expression::External(ext),
                ..
            }) => {
                assert_eq!(ext.value.module_name.as_deref(), Some("external"));
                assert_eq!(ext.value.name.as_deref(), Some("PublicBar"));
            }
            other => panic!("unexpected result: {other:?}"),
        }

        // Type-only declaration succeeds when `AllowTypeImports` is set
        let iface_decl = find_decl(
            program,
            "/node_modules/external/index.d.ts",
            "MyInterface",
            is_interface_declaration,
        );
        let iface_ref = Reference::with_owning_module(
            iface_decl,
            Some(OwningModule::new("external", "/context.ts")),
        );
        let iface_emitted = strategy
            .emit(&iface_ref, context, ImportFlags::AllowTypeImports)
            .expect("emitted interface");
        assert!(iface_emitted.is_success());

        // Missing module produces `FailedEmitResult` and `assert_successful_reference_emit` produces NG3004
        let missing_ref = Reference::with_owning_module(
            foo_decl,
            Some(OwningModule::new("non-existent-pkg", "/context.ts")),
        );
        let failed = strategy
            .emit(&missing_ref, context, ImportFlags::None)
            .expect("failed result");
        assert!(failed.is_failed());
        let fatal =
            assert_successful_reference_emit(failed, context.as_node(), "class").unwrap_err();
        assert_eq!(
            fatal.to_diagnostic().code,
            ng_error_code(ErrorCode::ImportGenerationFailure)
        );
    }

    #[test]
    #[should_panic(
        expected = "Importing a type-only declaration of type InterfaceDeclaration in a value position is not allowed."
    )]
    fn absolute_module_strategy_panics_on_type_declaration_without_flag() {
        let program = make_program(&[
            (
                "/node_modules/external/index.d.ts",
                "export declare interface Foo {}",
            ),
            ("/context.ts", "export class Context {}"),
        ]);
        let strategy = AbsoluteModuleStrategy::new(
            program,
            ModuleResolver::from_program(program),
            TypeScriptReflectionHost::from_program(program),
        );
        let iface_decl = find_decl(
            program,
            "/node_modules/external/index.d.ts",
            "Foo",
            is_interface_declaration,
        );
        let context = program.get_source_file("/context.ts").unwrap();
        let ref_ = Reference::with_owning_module(
            iface_decl,
            Some(OwningModule::new("external", "/context.ts")),
        );
        let _ = strategy.emit(&ref_, context, ImportFlags::None);
    }

    #[test]
    fn logical_project_relative_and_unified_modules_strategies_work_across_filesystems() {
        struct PrefixedHost<'a>(TypeScriptReflectionHost<'a>);
        impl ReflectionHost for PrefixedHost<'_> {
            fn get_decorators_of_declaration(
                &self,
                d: DeclarationNode,
            ) -> Option<Vec<crate::reflection::Decorator>> {
                self.0.get_decorators_of_declaration(d)
            }
            fn get_members_of_class(
                &self,
                c: &ClassDeclaration,
            ) -> Vec<crate::reflection::ClassMember> {
                self.0.get_members_of_class(c)
            }
            fn get_constructor_parameters(
                &self,
                c: &ClassDeclaration,
            ) -> Option<Vec<crate::reflection::CtorParameter>> {
                self.0.get_constructor_parameters(c)
            }
            fn get_definition_of_function(
                &self,
                f: P<Node>,
            ) -> Option<crate::reflection::FunctionDefinition> {
                self.0.get_definition_of_function(f)
            }
            fn get_import_of_identifier(&self, id: P<Node>) -> Option<crate::reflection::Import> {
                self.0.get_import_of_identifier(id)
            }
            fn get_declaration_of_identifier(&self, id: P<Node>) -> Option<Declaration> {
                self.0.get_declaration_of_identifier(id)
            }
            fn get_exports_of_module(
                &self,
                module: P<Node>,
            ) -> Option<IndexMap<String, Declaration>> {
                let real = self.0.get_exports_of_module(module)?;
                Some(
                    real.into_iter()
                        .map(|(k, v)| (format!("test{k}"), v))
                        .collect(),
                )
            }
            fn is_class(&self, node: P<Node>) -> bool {
                self.0.is_class(node)
            }
            fn has_base_class(&self, c: &ClassDeclaration) -> bool {
                self.0.has_base_class(c)
            }
            fn get_base_class_expression(&self, c: &ClassDeclaration) -> Option<P<Node>> {
                self.0.get_base_class_expression(c)
            }
            fn get_generic_arity_of_class(&self, c: &ClassDeclaration) -> Option<usize> {
                self.0.get_generic_arity_of_class(c)
            }
            fn get_variable_value(&self, d: P<Node>) -> Option<P<Node>> {
                self.0.get_variable_value(d)
            }
            fn is_statically_exported(&self, d: P<Node>) -> bool {
                self.0.is_statically_exported(d)
            }
            fn get_adjacent_name_of_class(&self, c: &ClassDeclaration) -> P<Node> {
                self.0.get_adjacent_name_of_class(c)
            }
        }

        run_in_each_file_system(|_os| {
            let (program, host) = make_fs_program(&[
                (
                    "/app/index.ts",
                    "declare class Foo {}\nexport { Foo as A };\nexport { Foo };\nexport { Foo as B };",
                ),
                ("/app/widget.tsx", "export class TsxWidget {}"),
                ("/app/context.ts", "export class Context {}"),
                ("/outside.ts", "export declare class OutsideTs {}"),
                ("/outside_dts.d.ts", "export declare class OutsideDts {}"),
            ]);

            let context = program
                .get_source_file(absolute_from("/app/context.ts").as_str())
                .unwrap();
            let foo_decl = find_decl(
                program,
                absolute_from("/app/index.ts").as_str(),
                "Foo",
                is_class_declaration,
            );
            let tsx_decl = find_decl(
                program,
                absolute_from("/app/widget.tsx").as_str(),
                "TsxWidget",
                is_class_declaration,
            );
            let outside_ts_decl = find_decl(
                program,
                absolute_from("/outside.ts").as_str(),
                "OutsideTs",
                is_class_declaration,
            );
            let outside_dts_decl = find_decl(
                program,
                absolute_from("/outside_dts.d.ts").as_str(),
                "OutsideDts",
                is_class_declaration,
            );

            // Custom ReflectionHost prefix test (matching `emitter_spec.ts` `TestHost`)
            let lfs = LogicalFileSystem::new(vec![absolute_from("/app")], &host);
            let prefixed_strategy = LogicalProjectStrategy::new(
                PrefixedHost(TypeScriptReflectionHost::from_program(program)),
                &lfs,
            );
            let prefixed_emit = prefixed_strategy
                .emit(&Reference::new(tsx_decl), context, ImportFlags::None)
                .unwrap();
            match prefixed_emit {
                ReferenceEmitResult::Emitted(EmittedReference {
                    expression: Expression::External(ext),
                    ..
                }) => {
                    assert_eq!(ext.value.name.as_deref(), Some("testTsxWidget"));
                    assert_eq!(ext.value.module_name.as_deref(), Some("./widget"));
                }
                other => panic!("unexpected: {other:?}"),
            }

            // Real TypeScriptReflectionHost LogicalProjectStrategy
            let reflector = TypeScriptReflectionHost::from_program(program);
            let logical_strategy = LogicalProjectStrategy::new(&reflector, &lfs);

            // Non-aliased export preferred
            let foo_emit = logical_strategy
                .emit(&Reference::new(foo_decl), context, ImportFlags::None)
                .unwrap();
            match foo_emit {
                ReferenceEmitResult::Emitted(EmittedReference {
                    expression: Expression::External(ext),
                    ..
                }) => {
                    assert_eq!(ext.value.name.as_deref(), Some("Foo"));
                    assert_eq!(ext.value.module_name.as_deref(), Some("./index"));
                }
                other => panic!("unexpected: {other:?}"),
            }

            // `.ts` outside rootDir always fails even with AllowRelativeDtsImports
            let out_ts_res = logical_strategy
                .emit(
                    &Reference::new(outside_ts_decl),
                    context,
                    ImportFlags::AllowRelativeDtsImports,
                )
                .unwrap();
            assert!(out_ts_res.is_failed());
            assert!(
                out_ts_res
                    .as_failed()
                    .unwrap()
                    .reason
                    .contains("outside of the configured 'rootDir'")
            );

            // `.d.ts` outside rootDir fails without AllowRelativeDtsImports, succeeds with it
            assert!(
                logical_strategy
                    .emit(
                        &Reference::new(outside_dts_decl),
                        context,
                        ImportFlags::None
                    )
                    .unwrap()
                    .is_failed()
            );
            let out_dts_ok = logical_strategy
                .emit(
                    &Reference::new(outside_dts_decl),
                    context,
                    ImportFlags::AllowRelativeDtsImports,
                )
                .unwrap();
            match out_dts_ok {
                ReferenceEmitResult::Emitted(EmittedReference {
                    expression: Expression::External(ext),
                    ..
                }) => {
                    assert_eq!(ext.value.name.as_deref(), Some("OutsideDts"));
                    assert_eq!(ext.value.module_name.as_deref(), Some("../outside_dts"));
                }
                other => panic!("unexpected: {other:?}"),
            }

            // RelativePathStrategy strips `.tsx`
            let rel_strategy = RelativePathStrategy::new(&reflector);
            let tsx_emit = rel_strategy
                .emit_relative(&Reference::new(tsx_decl), context)
                .unwrap();
            match tsx_emit {
                ReferenceEmitResult::Emitted(EmittedReference {
                    expression: Expression::External(ext),
                    ..
                }) => {
                    assert_eq!(ext.value.name.as_deref(), Some("TsxWidget"));
                    assert_eq!(ext.value.module_name.as_deref(), Some("./widget"));
                }
                other => panic!("unexpected: {other:?}"),
            }

            // UnifiedModulesStrategy
            let unified_strategy = UnifiedModulesStrategy::new(
                &reflector,
                FnUnifiedModulesHost(|imported_file: &str, _containing: &str| {
                    basename(imported_file, Some(".ts")).into_string()
                }),
            );
            let unified_emit = unified_strategy
                .emit(&Reference::new(foo_decl), context, ImportFlags::None)
                .unwrap();
            match unified_emit {
                ReferenceEmitResult::Emitted(EmittedReference {
                    expression: Expression::External(ext),
                    ..
                }) => {
                    assert_eq!(ext.value.name.as_deref(), Some("Foo"));
                    assert_eq!(ext.value.module_name.as_deref(), Some("index"));
                }
                other => panic!("unexpected: {other:?}"),
            }
        });
    }

    #[test]
    fn local_identifier_and_alias_strategies_and_aliasing_hosts() {
        let program = make_program(&[
            ("/dir.ts", "export class MyDir {}"),
            ("/mod.ts", "export class MyModule {}"),
        ]);
        let reflector = TypeScriptReflectionHost::from_program(program);
        let dir_sf = program.get_source_file("/dir.ts").unwrap();
        let mod_sf = program.get_source_file("/mod.ts").unwrap();
        let dir_node = find_decl(program, "/dir.ts", "MyDir", is_class_declaration);
        let dir_cls = ClassDeclaration::try_from_node(dir_node).unwrap();

        // UnifiedModulesAliasingHost
        let unified_aliasing = UnifiedModulesAliasingHost::new(FnUnifiedModulesHost(
            |imported: &str, _ctx: &str| format!("pkg@1.0{}", imported.trim_end_matches(".ts")),
        ));
        assert!(!unified_aliasing.alias_exports_in_dts());
        let cls_ref = Reference::new(dir_cls.clone());
        assert_eq!(
            unified_aliasing.maybe_alias_symbol_as(&cls_ref, mod_sf, "MyModule", false),
            None
        );
        assert_eq!(
            unified_aliasing.maybe_alias_symbol_as(&cls_ref, mod_sf, "MyModule", true),
            Some("ɵng$pkg_1_0$dir$$MyDir".to_owned())
        );
        let alias_expr = unified_aliasing
            .get_alias_in(&dir_cls, mod_sf, true)
            .expect("alias expr");
        match &alias_expr {
            Expression::External(ext) => {
                assert_eq!(ext.value.module_name.as_deref(), Some("pkg@1.0/mod"));
                assert_eq!(ext.value.name.as_deref(), Some("ɵng$pkg_1_0$dir$$MyDir"));
            }
            other => panic!("unexpected: {other:?}"),
        }

        // PrivateExportAliasingHost
        let priv_aliasing = PrivateExportAliasingHost::new(&reflector);
        assert!(priv_aliasing.alias_exports_in_dts());
        // Not exported in `/mod.ts` -> generates private export name
        assert_eq!(
            priv_aliasing.maybe_alias_symbol_as(&cls_ref, mod_sf, "MyModule", false),
            Some("ɵngExportɵMyModuleɵMyDir".to_owned())
        );
        // Already exported in `/dir.ts` -> returns None
        assert_eq!(
            priv_aliasing.maybe_alias_symbol_as(&cls_ref, dir_sf, "MyModule", false),
            None
        );

        // ReferenceEmitter combining LocalIdentifierStrategy + AliasStrategy
        let emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy::new()),
            Box::new(AliasStrategy::new()),
        ]);
        let erased_with_alias = Reference::new(dir_node).clone_with_alias(alias_expr.clone());

        // In `/dir.ts` -> LocalIdentifierStrategy wins!
        let in_dir = emitter.emit(&erased_with_alias, dir_sf, ImportFlags::None);
        assert!(matches!(
            in_dir,
            ReferenceEmitResult::Emitted(EmittedReference {
                expression: Expression::WrappedNode(_),
                imported_file: ImportedFile::None,
            })
        ));

        // In `/mod.ts` -> AliasStrategy wins unless `NoAliasing` is set!
        let in_mod = emitter.emit(&erased_with_alias, mod_sf, ImportFlags::None);
        assert_eq!(
            in_mod,
            ReferenceEmitResult::Emitted(EmittedReference::new(alias_expr, ImportedFile::Unknown))
        );
        assert!(
            emitter
                .emit(&erased_with_alias, mod_sf, ImportFlags::NoAliasing)
                .is_failed()
        );
    }

    #[test]
    fn r3_symbols_rewriter_and_core_symbol_table() {
        let rewriter = R3SymbolsImportRewriter::new("/pkg/core/src/r3_symbols.ts");
        assert_eq!(
            rewriter.rewrite_symbol("ɵsetClassMetadata", "@angular/core"),
            "setClassMetadata"
        );
        assert_eq!(
            rewriter.rewrite_symbol("ɵɵinject", "@angular/core"),
            "ɵɵinject"
        );
        assert_eq!(
            rewriter.rewrite_symbol("CustomSym", "@angular/common"),
            "CustomSym"
        );
        assert_eq!(
            rewriter.rewrite_specifier("@angular/core", "/pkg/core/src/di/injector.ts"),
            "../r3_symbols"
        );
        assert_eq!(
            rewriter.rewrite_specifier("@angular/common", "/pkg/core/src/di/injector.ts"),
            "@angular/common"
        );
        assert!(try_validate_and_rewrite_core_symbol("NotACoreSymbol").is_err());
    }

    #[test]
    fn default_import_tracker_imported_symbols_deferred_and_local_extra_trackers() {
        let program = make_program(&[
            (
                "/dep.ts",
                "export default class DefaultDep {}\nexport class DeferredCmp {}\nexport class EagerHelper {}\nexport class BaseCls {}",
            ),
            (
                "/app.ts",
                r"
                import DefaultDep from './dep';
                import { DeferredCmp } from './dep';
                import { DeferredCmp as MixedDeferred, EagerHelper } from './dep';
                import { BaseCls } from './dep';
                import * as depNs from './dep';

                const usedHelper = EagerHelper;
                const deferredRef = DeferredCmp;
                const mixedRef = MixedDeferred;

                export class Child extends BaseCls {}
                export class AppComponent {}
                ",
            ),
        ]);

        let app_sf = program.get_source_file("/app.ts").unwrap();
        let stmts = app_sf.statements().nodes();
        let default_import_decl = stmts[0];
        let pure_deferred_import_decl = stmts[1];
        let mixed_import_decl = stmts[2];
        let extends_import_decl = stmts[3];

        // 1. DefaultImportTracker + attach/get_default_import_declaration
        let default_ident = default_import_decl
            .as_import_declaration()
            .import_clause()
            .unwrap()
            .as_import_clause()
            .name()
            .unwrap();
        let wrapped = WrappedNodeExpr::new(default_ident);
        assert_eq!(get_default_import_declaration(&wrapped), None);
        attach_default_import_declaration(&wrapped, default_import_decl);
        assert_eq!(
            get_default_import_declaration(&wrapped),
            Some(default_import_decl)
        );
        assert_eq!(
            get_default_import_declaration(&wrapped.clone()),
            Some(default_import_decl)
        );

        let mut def_tracker = DefaultImportTracker::new();
        def_tracker.record_used_import(default_import_decl);
        let mut ref_aliases = ReferencedAliasDeclarations::new();
        def_tracker.apply_to_source_file(app_sf, &mut ref_aliases);
        assert!(
            ref_aliases.is_referenced(
                default_import_decl
                    .as_import_declaration()
                    .import_clause()
                    .unwrap()
            )
        );

        // 2. ImportedSymbolsTracker
        let sym_tracker = ImportedSymbolsTracker::new();
        assert!(sym_tracker.has_named_import(app_sf, "DeferredCmp", "./dep"));
        assert!(sym_tracker.has_named_import(app_sf, "EagerHelper", "./dep"));
        assert!(sym_tracker.has_namespace_import(app_sf, "./dep"));
        assert!(!sym_tracker.has_named_import(app_sf, "Missing", "./dep"));

        let deferred_init_ident = stmts[6]
            .as_variable_statement()
            .declaration_list()
            .as_variable_declaration_list()
            .declarations()
            .nodes()[0]
            .initializer()
            .unwrap();
        let mixed_init_ident = stmts[7]
            .as_variable_statement()
            .declaration_list()
            .as_variable_declaration_list()
            .declarations()
            .nodes()[0]
            .initializer()
            .unwrap();
        assert!(sym_tracker.is_potential_reference_to_named_import(
            deferred_init_ident,
            "DeferredCmp",
            "./dep"
        ));
        assert!(sym_tracker.is_potential_reference_to_named_import(
            mixed_init_ident,
            "DeferredCmp",
            "./dep"
        ));

        // 3. DeferredSymbolTracker
        let app_cls = ClassDeclaration::try_from_node(stmts[9]).unwrap();
        let mut defer_tracker = DeferredSymbolTracker::from_program(program, false);
        defer_tracker.mark_as_deferrable_candidate(
            deferred_init_ident,
            pure_deferred_import_decl,
            &app_cls,
            true,
        );
        defer_tracker.mark_as_deferrable_candidate(
            mixed_init_ident,
            mixed_import_decl,
            &app_cls,
            true,
        );

        // `pure_deferred_import_decl` had its sole reference (`deferred_init_ident`) marked deferrable!
        assert!(defer_tracker.can_defer(pure_deferred_import_decl));
        // `mixed_import_decl` still has `EagerHelper` un-deferred (`AssumeEager`) -> NOT deferrable!
        assert!(!defer_tracker.can_defer(mixed_import_decl));
        assert_eq!(
            defer_tracker
                .get_deferrable_import_decls()
                .into_iter()
                .collect::<Vec<_>>(),
            vec![pure_deferred_import_decl]
        );
        assert_eq!(
            defer_tracker.get_non_removable_deferred_imports(app_sf, &app_cls),
            vec![mixed_import_decl]
        );

        // `class Child extends BaseCls` counts as a runtime value reference so `extends_import_decl` cannot be deferred if another usage existed
        let base_ident_in_import = extends_import_decl
            .as_import_declaration()
            .import_clause()
            .unwrap()
            .as_import_clause()
            .named_bindings()
            .unwrap()
            .as_named_imports()
            .elements()
            .nodes()[0]
            .as_import_specifier()
            .name();
        defer_tracker.mark_as_deferrable_candidate(
            base_ident_in_import,
            extends_import_decl,
            &app_cls,
            false,
        );
        assert!(
            !defer_tracker.can_defer(extends_import_decl),
            "`extends BaseCls` must be retained as an eager value reference"
        );

        // 4. LocalCompilationExtraImportsTracker
        let mut extra_tracker = LocalCompilationExtraImportsTracker::from_program(program);
        assert!(extra_tracker.get_imports_for_file(app_sf).is_empty());
        extra_tracker.mark_file_for_extra_import_generation(app_sf);
        extra_tracker.add_global_import_from_identifier(deferred_init_ident);
        extra_tracker.add_import_for_file(app_sf, "./extra-side-effect");
        assert_eq!(
            extra_tracker.get_imports_for_file(app_sf),
            vec!["./dep".to_owned(), "./extra-side-effect".to_owned()]
        );
    }

    #[test]
    fn import_manager_handles_named_namespace_side_effect_collision_removal_and_type_only_imports()
    {
        let sf = parse_ts(
            "/app/cmp.ts",
            r"import { Existing, ToRemove } from './shared';
import * as existingNs from './ns_mod';
import type { TypeOnlyExisting } from './type_mod';

const CollidingName = 123;
export class MyCmp {}
",
        );

        let mut manager = ImportManager::new(ImportManagerConfig::default().with_single_quotes(true));

        // 1. Reuses existing named import `Existing` from `./shared`
        let r_existing = manager.add_named_import(sf, "./shared", "Existing");
        assert_eq!(print_expr_or_type(r_existing), "Existing");

        // 2. Appends `AppendedSym` to existing `./shared` import, and aliases `CollidingName` -> `CollidingName_1`!
        let r_appended = manager.add_named_import(sf, "./shared", "AppendedSym");
        assert_eq!(print_expr_or_type(r_appended), "AppendedSym");
        let r_colliding = manager.add_named_import(sf, "./other", "CollidingName");
        assert_eq!(print_expr_or_type(r_colliding), "CollidingName_1");

        // 3. Reuses existing namespace import `existingNs` from `./ns_mod` (value -> PropertyAccess, type -> QualifiedName)
        let r_ns_val = manager.add_named_import(sf, "./ns_mod", "Widget");
        assert!(is_property_access_expression(r_ns_val));
        assert_eq!(print_expr_or_type(r_ns_val), "existingNs.Widget");

        let r_ns_type = manager.add_import(
            ImportRequest::named(sf, "./ns_mod", "WidgetType").as_type_reference(true),
        );
        assert!(is_qualified_name(r_ns_type));
        assert_eq!(print_expr_or_type(r_ns_type), "existingNs.WidgetType");

        // 4. Generates `i0` namespace import for `@angular/core` and deduplicates subsequent requests!
        let r_core_ns = manager.add_namespace_import(sf, "@angular/core");
        assert_eq!(print_expr_or_type(r_core_ns), "i0");
        let r_core_fn = manager.add_named_import(sf, "@angular/core", "ɵɵdefineComponent");
        assert_eq!(print_expr_or_type(r_core_fn), "i0.ɵɵdefineComponent");

        // 5. Side-effect import
        manager.add_side_effect_import(sf, "./zone-patch");

        // 6. Type-only import vs promoted value import
        let r_pure_type = manager.add_type_only_import(sf, "./pure-types", "PureShape");
        assert_eq!(print_expr_or_type(r_pure_type), "PureShape");

        let _ = manager.add_type_only_import(sf, "./promoted-mod", "PromotedSym");
        let _ = manager.add_named_import(sf, "./promoted-mod", "PromotedSym");

        // 7. Remove `ToRemove` from `./shared`
        manager.remove_import(sf, "ToRemove", "./shared");

        let transformed = manager.transform_ts_file(sf, &[]);
        let printed = print_sf(transformed);

        assert!(
            printed.contains("import { Existing, AppendedSym } from './shared';")
                || printed.contains("import { Existing, AppendedSym } from \"./shared\";"),
            "expected updated ./shared import without ToRemove:\n{printed}"
        );
        assert!(
            !printed.contains("ToRemove"),
            "ToRemove should have been deleted:\n{printed}"
        );
        assert!(
            printed.contains("import \"./zone-patch\";"),
            "expected side-effect import:\n{printed}"
        );
        assert!(
            printed.contains("import * as i0 from '@angular/core';"),
            "expected namespace import i0:\n{printed}"
        );
        assert!(
            printed.contains("import { CollidingName as CollidingName_1 } from './other';"),
            "expected collision-aliased named import:\n{printed}"
        );
        assert!(
            printed.contains("import type { PureShape } from './pure-types';"),
            "expected type-only import for PureShape:\n{printed}"
        );
        assert!(
            printed.contains("import { PromotedSym } from './promoted-mod';"),
            "expected PromotedSym to be promoted to a value import:\n{printed}"
        );

        // Also verify `force_namespace_imports` preset generates `i0`, `i1`, ...
        let mut ns_manager = ImportManager::new(ImportManagerConfig::force_namespace_imports());
        let a_expr = ns_manager.add_named_import(sf, "@angular/core", "Component");
        let b_expr = ns_manager.add_import(
            ImportRequest::named(sf, "@angular/common", "NgIf").as_type_reference(true),
        );
        assert_eq!(print_expr_or_type(a_expr), "i0.Component");
        assert_eq!(print_expr_or_type(b_expr), "i1.NgIf");
        let ns_transformed = ns_manager.transform_ts_file(sf, &[]);
        let last_imports: Vec<_> = ns_transformed
            .statements()
            .nodes()
            .iter()
            .copied()
            .filter(|&n| is_import_declaration(n))
            .collect();
        assert_eq!(last_imports.len(), 5);
    }

    #[test]
    fn import_manager_ignores_non_binding_property_names_and_avoids_colliding_aliases() {
        let parse_and_add_input = |src: &str| {
            let sf = parse_ts("/test.ts", src);
            let mut manager = ImportManager::new(ImportManagerConfig::default());
            let expr = manager.add_named_import(sf, "@angular/core", "input");
            let transformed = manager.transform_ts_file(sf, &[]);
            let printed = print_sf(transformed);
            (expr, printed)
        };

        // Non-binding positions must NOT force `input as input_1`
        for src in [
            "const x = { input: 1 }; x.input;",
            "const { input: a } = x;",
            "enum E { input = 1 }",
            "import { input as a } from './x';",
            "export { a as input };",
            "export { input } from './x';",
            "type T = [input: string];",
            "input: for (;;) { break input; }",
        ] {
            let (expr, printed) = parse_and_add_input(src);
            assert_eq!(print_expr_or_type(expr), "input", "src={src}");
            assert!(
                printed.contains("import { input } from '@angular/core';")
                    || printed.contains("import { input } from \"@angular/core\";"),
                "src={src}\nprinted:\n{printed}"
            );
        }

        // Binding positions MUST force `input as input_1`
        for src in [
            "const x = { input };",
            "const x = { [input]: 1 };",
            "input.foo;",
            "const { input } = x;",
            "export { input };",
        ] {
            let (expr, printed) = parse_and_add_input(src);
            assert_eq!(print_expr_or_type(expr), "input_1", "src={src}");
            assert!(
                printed.contains("import { input as input_1 } from '@angular/core';")
                    || printed.contains("import { input as input_1 } from \"@angular/core\";"),
                "src={src}\nprinted:\n{printed}"
            );
        }

        // Alias generation must still skip names already used as property names (`input_1` -> `input_2`)
        let (expr, printed) = parse_and_add_input("const input = 1; const x = { input_1: 2 };");
        assert_eq!(print_expr_or_type(expr), "input_2");
        assert!(
            printed.contains("import { input as input_2 } from '@angular/core';")
                || printed.contains("import { input as input_2 } from \"@angular/core\";"),
            "printed:\n{printed}"
        );
    }
}
