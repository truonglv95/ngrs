//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/imports/test/default_spec.ts`.

use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{absolute_from, get_file_system};
use ngrs_ngtsc::imports::DefaultImportTracker;
use tsrs_ast::{
    Node, NodeFlags, SourceFile, get_source_file_of_node, is_import_clause, is_import_declaration,
};
use tsrs_core::{ModuleKind, P};
use tsrs_printer::{EmitContext, new_emit_context};

use crate::util::{
    default_compiler_options, emit_program_with_before_transformers, get_declaration,
    make_program_with_options, print_source_file_lf,
};

fn add_reference_transformer(
    id: P<Node>,
    emit_context: P<EmitContext>,
    sf: P<SourceFile>,
) -> P<SourceFile> {
    let id_sf = get_source_file_of_node(id).expect("identifier source file");
    if id_sf.file_name() != sf.file_name() {
        return sf;
    }

    let factory = &emit_context.factory;
    let ast_factory = factory.as_node_factory();
    let var_decl = ast_factory.new_variable_declaration(
        ast_factory.new_identifier("ref"),
        None,
        None,
        Some(id),
    );
    let var_list = ast_factory
        .new_variable_declaration_list(ast_factory.new_node_list(vec![var_decl]), NodeFlags::None);
    let var_stmt = ast_factory.new_variable_statement(None, var_list);

    let mut stmts = sf.statements().nodes().to_vec();
    stmts.push(var_stmt);
    factory
        .update_source_file(
            sf.as_node(),
            ast_factory.new_node_list(stmts),
            sf.end_of_file_token,
        )
        .as_source_file_p()
}

#[test]
fn default_import_tracker_should_prevent_a_default_import_from_being_elided_if_used() {
    run_in_each_file_system(|_os| {
        let mut opts = default_compiler_options();
        opts.module = ModuleKind::ES2015;
        let (program, host) = make_program_with_options(
            &[
                ("/dep.ts", "export default class Foo {}"),
                (
                    "/test.ts",
                    "import Foo from './dep'; export function test(f: Foo) {}",
                ),
                // Control file identical to `/test.ts` without marking its default import as used.
                (
                    "/ctrl.ts",
                    "import Foo from './dep'; export function test(f: Foo) {}",
                ),
            ],
            opts,
        );

        let foo_clause =
            get_declaration(program, &absolute_from("/test.ts"), "Foo", is_import_clause);
        let foo_decl = foo_clause.parent().expect("ImportDeclaration");
        assert!(is_import_declaration(foo_decl));

        let mut tracker = DefaultImportTracker::new();
        tracker.record_used_import(foo_decl);

        emit_program_with_before_transformers(program, &host, |emit_ctx, sf| {
            let preserve = tracker.import_preserving_transformer(emit_ctx);
            preserve(sf)
        });

        let fs = get_file_system();
        let test_contents = fs
            .read_file(&absolute_from("/test.js"))
            .expect("/test.js emitted");
        assert!(
            test_contents.contains("import Foo from './dep';"),
            "Expected /test.js to preserve default import, got:\n{test_contents}"
        );

        let ctrl_contents = fs
            .read_file(&absolute_from("/ctrl.js"))
            .expect("/ctrl.js emitted");
        assert!(
            !ctrl_contents.contains("import Foo from './dep';"),
            "Expected /ctrl.js to elide default import, got:\n{ctrl_contents}"
        );
    });
}

#[test]
fn default_import_tracker_should_transpile_imports_correctly_into_commonjs() {
    run_in_each_file_system(|_os| {
        let mut opts = default_compiler_options();
        opts.module = ModuleKind::COMMON_JS;
        let (program, host) = make_program_with_options(
            &[
                ("/dep.ts", "export default class Foo {}"),
                (
                    "/test.ts",
                    "import Foo from './dep'; export function test(f: Foo) {}",
                ),
            ],
            opts,
        );

        let foo_clause =
            get_declaration(program, &absolute_from("/test.ts"), "Foo", is_import_clause);
        let foo_id = foo_clause.as_import_clause().name().expect("Foo identifier");
        let foo_decl = foo_clause.parent().expect("ImportDeclaration");
        assert!(is_import_declaration(foo_decl));

        let mut tracker = DefaultImportTracker::new();
        tracker.record_used_import(foo_decl);

        emit_program_with_before_transformers(program, &host, |emit_ctx, sf| {
            let sf = add_reference_transformer(foo_id, emit_ctx, sf);
            let preserve = tracker.import_preserving_transformer(emit_ctx);
            preserve(sf)
        });

        let fs = get_file_system();
        let test_contents = fs
            .read_file(&absolute_from("/test.js"))
            .expect("/test.js emitted");
        assert!(
            test_contents.contains(r#"const dep_1 = __importDefault(require("./dep"));"#),
            "Expected CommonJS __importDefault require in /test.js, got:\n{test_contents}"
        );
        assert!(
            test_contents.contains("var ref = dep_1.default;"),
            "Expected `var ref = dep_1.default;` in /test.js, got:\n{test_contents}"
        );
    });
}

#[test]
fn default_import_tracker_should_prevent_a_default_import_from_being_elided_if_used_in_an_isolated_transform()
{
    run_in_each_file_system(|_os| {
        let mut opts = default_compiler_options();
        opts.module = ModuleKind::ES2015;
        let (program, _) = make_program_with_options(
            &[
                ("/dep.ts", "export default class Foo {}"),
                (
                    "/test.ts",
                    "import Foo from './dep'; export function test(f: Foo) {}",
                ),
                (
                    "/ctrl.ts",
                    "import Foo from './dep'; export function test(f: Foo) {}",
                ),
            ],
            opts,
        );

        let foo_clause =
            get_declaration(program, &absolute_from("/test.ts"), "Foo", is_import_clause);
        let foo_decl = foo_clause.parent().expect("ImportDeclaration");

        let mut tracker = DefaultImportTracker::new();
        tracker.record_used_import(foo_decl);

        let emit_ctx = new_emit_context();
        let preserve = tracker.import_preserving_transformer(emit_ctx);
        let test_sf = program
            .get_source_file(absolute_from("/test.ts").as_str())
            .unwrap();
        let ctrl_sf = program
            .get_source_file(absolute_from("/ctrl.ts").as_str())
            .unwrap();

        let transformed = [preserve(test_sf), preserve(ctrl_sf)];
        assert_eq!(transformed.len(), 2);

        let test_output = print_source_file_lf(transformed[0], Some(emit_ctx));
        assert!(test_output.contains("import Foo from './dep';"));

        // In an isolated transform without an EmitResolver, TypeScript also retains the default import.
        let ctrl_output = print_source_file_lf(transformed[1], Some(emit_ctx));
        assert!(ctrl_output.contains("import Foo from './dep';"));
    });
}
