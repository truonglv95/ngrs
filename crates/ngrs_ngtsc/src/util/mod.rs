//! Port of `@angular/compiler-cli/src/ngtsc/util/`
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/util/`

pub mod path;
pub mod typescript;
pub mod visitor;

pub use path::{
    get_project_relative_path, normalize_separators, relative_path_between, strip_extension,
    to_relative_import,
};
pub use typescript::{
    RootDirsHost, get_root_dirs, get_source_file, get_token_at_position, has_export_modifier,
    identifier_of_node, is_assignment, is_declaration, is_dts_path, is_exported, is_from_dts_file,
    is_named_class_declaration, is_named_declaration, is_non_declaration_ts_path,
    is_symbol_with_value_declaration, is_type_declaration, is_value_declaration,
    line_and_character_of_position, node_debug_info, node_name_for_error, node_start,
    node_start_and_width, skip_trivia,
};
pub use visitor::{
    AstReadVisitor, VisitListEntryResult, Visitor, visit, visit_source_file,
    visit_with_emit_context, walk_ast,
};

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use tsrs_ast::{
        Node, NodeFactory, NodeFlags, SourceFileParseOptions, has_static_modifier, is_identifier,
        is_property_declaration,
    };
    use tsrs_core::tspath::Path;
    use tsrs_core::{CompilerOptions, P, ScriptKind};
    use tsrs_parser::parse_source_file;
    use tsrs_printer::{PrintHandlers, PrinterOptions, new_printer};

    use super::*;

    fn parse_ts(file_name: &str, code: &str) -> P<tsrs_ast::SourceFile> {
        let opts = SourceFileParseOptions {
            file_name: file_name.to_owned(),
            path: Path::new(file_name),
            ..Default::default()
        };
        let sf = parse_source_file(opts, code, ScriptKind::TS);
        if is_dts_path(file_name) {
            sf.is_declaration_file.set(true);
        }
        sf
    }

    fn print_sf(sf: P<tsrs_ast::SourceFile>) -> String {
        let mut printer = new_printer(PrinterOptions::default(), PrintHandlers::default(), None);
        printer.emit_source_file(sf)
    }

    #[test]
    fn path_helpers_work_across_extensions_and_separators() {
        assert_eq!(normalize_separators(r"a\b\c.ts"), "a/b/c.ts");
        assert_eq!(strip_extension("/app/foo.d.ts"), "/app/foo");
        assert_eq!(strip_extension("/app/foo.ts"), "/app/foo");
        assert_eq!(strip_extension("/app/foo.tsx"), "/app/foo");
        assert_eq!(strip_extension("/app/foo.js"), "/app/foo");
        assert_eq!(strip_extension("/app/foo.html"), "/app/foo.html");

        assert_eq!(
            relative_path_between("/app/src/a.ts", "/app/src/b.ts"),
            Some("./b".to_owned())
        );
        assert_eq!(
            relative_path_between("/app/src/sub/a.ts", "/app/shared/b.d.ts"),
            Some("../../shared/b".to_owned())
        );
        assert_eq!(relative_path_between("/app/src/a.ts", "/app/src"), None);

        assert_eq!(
            get_project_relative_path(
                "/workspace/src/app/cmp.ts",
                &["/workspace/other", "/workspace/src"],
                str::to_lowercase,
            ),
            Some("app/cmp.ts".to_owned())
        );
    }

    #[test]
    fn typescript_helpers_inspect_tsrs_ast_nodes() {
        assert!(is_dts_path("/foo/bar.d.ts"));
        assert!(is_dts_path("/foo/BAR.D.TS"));
        assert!(!is_dts_path("/foo/bar.ts"));
        assert!(is_non_declaration_ts_path("/foo/bar.ts"));
        assert!(is_non_declaration_ts_path("/foo/bar.tsx"));
        assert!(!is_non_declaration_ts_path("/foo/bar.d.ts"));
        assert!(!is_non_declaration_ts_path("/foo/bar.js"));

        let sf = parse_ts(
            "/app/main.ts",
            "export class ExportedCmp {}\nclass LocalCmp {}\nexport const x = 1, y = 2;\nlet a = 0;\na = 42;\nexport default class {}\n",
        );
        let stmts = sf.statements().nodes();

        let exported_cmp = stmts[0];
        assert!(is_named_class_declaration(exported_cmp));
        assert!(is_declaration(exported_cmp));
        assert!(is_value_declaration(exported_cmp));
        assert!(has_export_modifier(exported_cmp));
        assert!(!is_from_dts_file(exported_cmp));
        assert_eq!(node_name_for_error(exported_cmp), "ExportedCmp");

        let local_cmp = stmts[1];
        assert!(is_named_class_declaration(local_cmp));
        assert!(!has_export_modifier(local_cmp));
        assert_eq!(node_name_for_error(local_cmp), "LocalCmp");

        let var_stmt = stmts[2];
        let var_decl = var_stmt
            .as_variable_statement()
            .declaration_list
            .as_variable_declaration_list()
            .declarations()
            .nodes()[0];
        assert!(is_value_declaration(var_decl));
        assert!(has_export_modifier(var_decl));
        assert!(is_exported(var_decl));
        assert_eq!(node_name_for_error(var_decl), "x");

        let assign_expr = stmts[4].expression().expect("expression statement");
        assert!(is_assignment(assign_expr));

        let anon_class = stmts[5];
        assert!(!is_named_class_declaration(anon_class));
        assert_eq!(node_name_for_error(anon_class), "ClassDeclaration@5:0");

        let dts_sf = parse_ts("/app/types.d.ts", "export interface MyType {}");
        let iface = dts_sf.statements().nodes()[0];
        assert!(is_from_dts_file(iface));
        assert!(is_type_declaration(iface));
        assert!(is_declaration(iface));

        {
            struct MockHost;
            impl RootDirsHost for MockHost {
                fn get_current_directory(&self) -> String {
                    "/fs-root/projects".to_owned()
                }
                fn get_canonical_file_name(&self, file_name: &str) -> String {
                    file_name.to_owned()
                }
            }
            let opts = CompilerOptions {
                root_dir: "./test-project-root".to_owned(),
                ..Default::default()
            };
            crate::file_system::reset_file_system();
            assert_eq!(
                get_root_dirs(&MockHost, &opts),
                vec![crate::file_system::AbsoluteFsPath::new_unchecked(
                    "/fs-root/projects/test-project-root"
                )]
            );
        }

        let tok = get_token_at_position(sf, 14);
        assert!(is_identifier(tok));
        assert_eq!(tok.text(), "ExportedCmp");
    }

    struct StaticIdHoistVisitor;

    impl Visitor for StaticIdHoistVisitor {
        fn visit_class_declaration(
            &mut self,
            node: P<Node>,
            factory: &NodeFactory,
        ) -> VisitListEntryResult {
            let Some(name_ident) = identifier_of_node(node) else {
                return VisitListEntryResult::unchanged(node);
            };
            let class_name = name_ident.text();
            let id_prop = node.members().iter().copied().find(|&member| {
                is_property_declaration(member)
                    && has_static_modifier(member)
                    && identifier_of_node(member).is_some_and(|id| id.text() == "id")
            });

            let Some(id_prop) = id_prop else {
                return VisitListEntryResult::unchanged(node);
            };

            let var_ident = factory.new_identifier(factory.alloc_text(&format!("{class_name}_id")));
            let var_decl = factory.new_variable_declaration(
                var_ident,
                None,
                None,
                id_prop.initializer(),
            );
            let decl_list = factory.new_variable_declaration_list(
                factory.new_node_list(vec![var_decl]),
                NodeFlags::None,
            );
            let var_stmt = factory.new_variable_statement(None, decl_list);

            VisitListEntryResult::with_before(node, vec![var_stmt])
        }
    }

    #[test]
    fn ast_visitor_inserts_statements_in_top_level_and_nested_blocks() {
        let sf = parse_ts(
            "/main.ts",
            "export class A {\n  static id = 3;\n  foo() {\n    class B {\n      static id = 4;\n    }\n    return B;\n  }\n}\n",
        );
        let factory = NodeFactory::default();
        let transformed = visit_source_file(sf, &mut StaticIdHoistVisitor, &factory);
        let emitted = print_sf(transformed);

        assert!(
            emitted.contains("var A_id = 3;\nexport class A"),
            "unexpected emit:\n{emitted}"
        );
        assert!(
            emitted.contains("var B_id = 4;\n        class B"),
            "unexpected emit:\n{emitted}"
        );
    }
}
