//! Port of `@angular/compiler-cli/src/ngtsc/hmr/`
//!
//! Extracts local and external HMR dependencies (including TypeScript `WrappedNodeExpr` AST
//! inspection and `const enum` object-literal synthesis), builds [`R3HmrMetadata`] integrated with
//! [`ngrs_compiler::render3::r3_hmr_compiler::compile_hmr_initializer`], and emits
//! `export default function <Cmp>_UpdateMetadata(...)` declarations.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/hmr/`

pub mod extract_dependencies;
pub mod metadata;
pub mod update_declaration;

pub use extract_dependencies::{
    TypeScriptWrappedNodeReadsExtractor, extract_hmr_dependencies, get_top_level_declaration_names,
    is_top_level_identifier_reference,
};
pub use metadata::{HmrMetadataInput, extract_hmr_metadata, extract_hmr_metadatas};
pub use ngrs_compiler::render3::r3_hmr_compiler::{
    R3HmrDefinition, R3HmrLocalDependency, R3HmrMetadata, R3HmrNamespaceDependency,
    compile_hmr_initializer, compile_hmr_update_callback,
};
pub use ngrs_compiler::render3::r3_hmr_dependencies::{
    HmrCompiledOutput, HmrDependencies, HmrFactoryOutput, HmrReadItem, HmrReadResolver,
    PotentialTopLevelReadsVisitor, TopLevelSymbolSet, WrappedNodeReadsExtractor,
    extract_hmr_dependencies_from_output,
};
pub use update_declaration::{
    HmrModuleImportRewriter, HmrUpdateDeclaration, get_hmr_update_declaration,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ngrs_compiler::output::JsEmitter;
    use ngrs_compiler::output::output_ast::{
        DYNAMIC_TYPE, DeclareVarStmt, Expression, ExternalReference, StmtModifier,
        WrappedNodeExpr, import_expr, literal, literal_arr, variable,
    };
    use ngrs_compiler::render3::util::R3CompiledExpression;
    use ngrs_compiler::render3::view::api::R3ComponentDeferMetadata;
    use pretty_assertions::assert_eq;
    use tsrs_ast::{ModifierFlags, Node, has_syntactic_modifier};
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::partial_evaluator::PartialEvaluator;
    use crate::reflection::{ClassDeclaration, TypeScriptReflectionHost};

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

    fn get_var_initializer(program: &'static Program, file_name: &str, var_name: &str) -> P<Node> {
        let sf = program.get_source_file(file_name).unwrap();
        for &stmt in sf.statements().nodes() {
            if tsrs_ast::is_variable_statement(stmt) {
                let list = stmt.as_variable_statement().declaration_list();
                for &decl in list.as_variable_declaration_list().declarations().nodes() {
                    if decl.name().is_some_and(|n| n.text() == var_name) {
                        return decl.initializer().unwrap();
                    }
                }
            }
        }
        panic!("var {var_name} not found in {file_name}");
    }

    #[test]
    fn collects_top_level_runtime_declarations_excluding_types_and_interfaces() {
        let prog = make_program(&[
            (
                "/deps.ts",
                r"
                export class ImportedSvc {}
                export type OnlyType = string;
                export default function defaultHelper() {}
                ",
            ),
            (
                "/app.ts",
                r"
                import defaultHelper, { ImportedSvc, type OnlyType } from './deps';
                import type { ImportedSvc as TypeOnlyClass } from './deps';
                import * as ns from './deps';

                export interface LocalInterface { x: number; }
                export type LocalAlias = number;

                const { a: [destructuredA, , destructuredB], plainVar } = {} as any;
                function localFn() {}
                const enum LocalConstEnum { One = 1, Two = 'two' }
                export class AppCmp {}
                ",
            ),
        ]);

        let sf = prog.get_source_file("/app.ts").unwrap();
        let names = get_top_level_declaration_names(sf);

        let expected = [
            "defaultHelper",
            "ImportedSvc",
            "ns",
            "destructuredA",
            "destructuredB",
            "plainVar",
            "localFn",
            "LocalConstEnum",
            "AppCmp",
        ];
        for name in expected {
            assert!(names.contains(name), "expected top-level `{name}` in {names:?}");
        }
        for excluded in ["OnlyType", "TypeOnlyClass", "LocalInterface", "LocalAlias", "a"] {
            assert!(
                !names.contains(excluded),
                "expected `{excluded}` to be excluded from {names:?}"
            );
        }
    }

    #[test]
    fn extracts_wrapped_ts_reads_inlines_const_enums_and_compiles_hmr_initializer_and_update_decl()
    {
        let prog = make_program(&[
            (
                "/deps.ts",
                r"
                export class ChildCmp {}
                export class DataSvc {}
                export const enum ThemeMode {
                    Light = 'light',
                    Dark = 'dark',
                    Auto = 2,
                }
                ",
            ),
            (
                "/workspace/src/app/app.component.ts",
                r"
                import { ChildCmp, DataSvc, ThemeMode } from '/deps';

                const LOCAL_TOKEN = { nestedKey: ((ChildCmp)), mode: ThemeMode.Dark };

                export class AppCmp {}
                ",
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(prog);
        let evaluator = PartialEvaluator::new(&host, None);
        let app_cls = get_class(prog, "/workspace/src/app/app.component.ts", "AppCmp");
        let wrapped_obj_expr = get_var_initializer(
            prog,
            "/workspace/src/app/app.component.ts",
            "LOCAL_TOKEN",
        );

        let def_call = import_expr(ExternalReference::new(
            Some("@angular/core"),
            Some("ɵɵdefineComponent"),
        ))
        .call_fn(vec![
            variable("AppCmp"),
            Expression::WrappedNode(WrappedNodeExpr::new(wrapped_obj_expr)),
            // Non-top-level local inside compiled template should NOT be captured!
            variable("ctx"),
        ]);

        let definition = R3CompiledExpression {
            expression: def_call.clone(),
            r#type: DYNAMIC_TYPE,
            statements: Vec::new(),
        };
        let factory = HmrFactoryOutput {
            initializer: Some(
                import_expr(ExternalReference::new(
                    Some("@angular/core"),
                    Some("ɵɵdirectiveInject"),
                ))
                .call_fn(vec![variable("DataSvc")]),
            ),
            statements: Vec::new(),
        };
        let defer_meta = R3ComponentDeferMetadata::PerComponent {
            dependencies_fn: None,
        };

        let hmr_meta = extract_hmr_metadata(
            app_cls.node,
            &host,
            &evaluator,
            str::to_owned,
            &["/workspace".to_owned()],
            &definition,
            &factory,
            &defer_meta,
            None,
            None,
            false,
        )
        .expect("HMR metadata should be extracted");

        // Batch `extract_hmr_metadatas` produces the exact same result:
        let batch = extract_hmr_metadatas(
            &[HmrMetadataInput {
                clazz: app_cls.node,
                definition: &definition,
                factory: &factory,
                defer_block_metadata: &defer_meta,
                class_metadata: None,
                debug_info: None,
            }],
            &host,
            &evaluator,
            str::to_owned,
            &["/workspace".to_owned()],
            false,
        );
        assert_eq!(batch, vec![Some(hmr_meta.clone())]);

        assert_eq!(hmr_meta.class_name, "AppCmp");
        assert_eq!(hmr_meta.file_path, "src/app/app.component.ts");
        assert_eq!(
            hmr_meta.namespace_dependencies,
            vec![R3HmrNamespaceDependency {
                module_name: "@angular/core".to_owned(),
                assigned_name: "ɵhmr0".to_owned(),
            }]
        );

        // Verify local dependencies:
        // 1. `ChildCmp` (unwrapped from `{ nestedKey: ((ChildCmp)) }`, NOT `nestedKey` or `mode`!)
        // 2. `ThemeMode` (`const enum` synthesized as `{Light: 'light', Dark: 'dark', Auto: 2}`!)
        // 3. `DataSvc` (from factory)
        // Note: `AppCmp` (self) and `ctx` (not top-level) are excluded!
        let local_names: Vec<&str> = hmr_meta
            .local_dependencies
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(local_names, vec!["ChildCmp", "ThemeMode", "DataSvc"]);

        // Verify integration with `compile_hmr_initializer`:
        let init_expr = compile_hmr_initializer(&hmr_meta);
        let init_js = JsEmitter::new().emit_statements(&[init_expr.to_stmt()]);
        assert!(init_js.contains("src%2Fapp%2Fapp.component.ts%40AppCmp"));
        assert!(init_js.contains(
            "[ChildCmp, {Light: 'light', Dark: 'dark', Auto: 2}, DataSvc]"
        ));

        // Verify `get_hmr_update_declaration`:
        let const_pool = vec![ngrs_compiler::output::output_ast::Statement::DeclareVar(
            DeclareVarStmt::new(
                "_c0",
                Some(literal_arr(vec![literal("card")])),
                None,
                StmtModifier::Final,
                None,
                Vec::new(),
            ),
        )];
        let compilation_results = vec![R3HmrDefinition {
            name: "ɵcmp".to_owned(),
            initializer: Some(
                import_expr(ExternalReference::new(
                    Some("@angular/core"),
                    Some("ɵɵdefineComponent"),
                ))
                .call_fn(vec![variable("ChildCmp")]),
            ),
            statements: Vec::new(),
        }];

        let update_decl =
            get_hmr_update_declaration(&compilation_results, &const_pool, &hmr_meta, &app_cls);
        assert_eq!(update_decl.function_name, "AppCmp_UpdateMetadata");
        assert!(has_syntactic_modifier(
            update_decl.ts_node,
            ModifierFlags::Export
        ));
        assert!(has_syntactic_modifier(
            update_decl.ts_node,
            ModifierFlags::Default
        ));
        assert!(
            update_decl.source_text.starts_with(
                "export default function AppCmp_UpdateMetadata(AppCmp, ɵɵnamespaces, ChildCmp, ThemeMode, DataSvc)"
            ),
            "unexpected update declaration:\n{}",
            update_decl.source_text
        );
        assert!(update_decl.source_text.contains("const ɵhmr0 = ɵɵnamespaces[0];"));
        assert!(update_decl.source_text.contains("ɵhmr0.ɵɵdefineComponent(ChildCmp)"));
        assert!(!update_decl.source_text.contains("import *"));
    }
}
