//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/util/test/visitor_spec.ts`.

use ngrs_ngtsc::file_system::testing::{TestFile, run_in_each_file_system};
use ngrs_ngtsc::file_system::{
    NgtscCompilerHost, absolute_from, get_source_file_or_error, strip_extension,
};
use ngrs_ngtsc::transform::emit_ivy_js;
use ngrs_ngtsc::translator::default_translator_emit_context;
use ngrs_ngtsc::util::{
    VisitListEntryResult, Visitor, identifier_of_node, visit_with_emit_context,
};
use tsrs_ast::{
    Node, NodeFactory, NodeFlags, SourceFile, has_static_modifier, is_property_declaration,
};
use tsrs_core::{CompilerOptions, P};

use crate::test_utils::make_program;

struct TestAstVisitor;

impl Visitor for TestAstVisitor {
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        factory: &NodeFactory,
    ) -> VisitListEntryResult {
        let name = identifier_of_node(node)
            .expect("class name identifier")
            .text();
        let id_static = node.members().iter().copied().find(|&el| {
            is_property_declaration(el)
                && has_static_modifier(el)
                && identifier_of_node(el).is_some_and(|ident| ident.text() == "id")
        });

        if let Some(id_static) = id_static {
            let var_ident = factory.new_identifier(factory.alloc_text(&format!("{name}_id")));
            let var_decl =
                factory.new_variable_declaration(var_ident, None, None, id_static.initializer());
            let decl_list = factory.new_variable_declaration_list(
                factory.new_node_list(vec![var_decl]),
                NodeFlags::None,
            );
            let var_stmt = factory.new_variable_statement(None, decl_list);
            return VisitListEntryResult::with_before(node, vec![var_stmt]);
        }

        VisitListEntryResult::unchanged(node)
    }
}

fn emit_with_test_transformer(
    sf: P<SourceFile>,
    host: &NgtscCompilerHost,
    options: &CompilerOptions,
) {
    let emit_ctx = default_translator_emit_context();
    let transformed = visit_with_emit_context(sf.as_node(), &mut TestAstVisitor, emit_ctx)
        .as_source_file_p();
    let js = emit_ivy_js(transformed, Some(P::new(options.clone())), Some(emit_ctx));
    let out_js = format!("{}.js", strip_extension(sf.file_name()));
    host.write_file(&out_js, &js).expect("write emitted JS");
}

fn contains_collapsed_ws(haystack: &str, expected_tokens: &[&str]) -> bool {
    let mut rest = haystack;
    for (idx, token) in expected_tokens.iter().enumerate() {
        if idx == 0 {
            let Some(pos) = rest.find(token) else {
                return false;
            };
            rest = &rest[pos + token.len()..];
        } else {
            let trimmed = rest.trim_start();
            if trimmed.len() == rest.len() || !trimmed.starts_with(token) {
                return false;
            }
            rest = &trimmed[token.len()..];
        }
    }
    true
}

#[test]
fn should_add_a_statement_before_class_in_plain_file() {
    run_in_each_file_system(|_os| {
        let (program, host, options) = make_program(&[TestFile::new(
            absolute_from("/main.ts"),
            "class A { static id = 3; }",
        )]);
        let sf = get_source_file_or_error(program, &absolute_from("/main.ts")).unwrap();
        emit_with_test_transformer(sf, &host, &options);
        let main = host.read_file("/main.js").expect("/main.js emitted");
        assert!(
            main.contains("var A_id = 3;"),
            "expected `var A_id = 3;` in:\n{main}"
        );
    });
}

#[test]
fn should_add_a_statement_before_class_inside_function_definition() {
    run_in_each_file_system(|_os| {
        let (program, host, options) = make_program(&[TestFile::new(
            absolute_from("/main.ts"),
            r"
      export function foo() {
        var x = 3;
        class A { static id = 2; }
        return A;
      }
    ",
        )]);
        let sf = get_source_file_or_error(program, &absolute_from("/main.ts")).unwrap();
        emit_with_test_transformer(sf, &host, &options);
        let main = host
            .read_file(&absolute_from("/main.js"))
            .expect("/main.js emitted");
        assert!(
            contains_collapsed_ws(&main, &["var x = 3;", "var A_id = 2;", "class A {"]),
            "expected `/var x = 3;\\s+var A_id = 2;\\s+class A {{/` in:\n{main}"
        );
    });
}

#[test]
fn handles_nested_statements() {
    run_in_each_file_system(|_os| {
        let (program, host, options) = make_program(&[TestFile::new(
            absolute_from("/main.ts"),
            r"
      export class A {
        static id = 3;

        foo() {
          class B {
            static id = 4;
          }
          return B;
        }
    }",
        )]);
        let sf = get_source_file_or_error(program, &absolute_from("/main.ts")).unwrap();
        emit_with_test_transformer(sf, &host, &options);
        let main = host
            .read_file(&absolute_from("/main.js"))
            .expect("/main.js emitted");
        assert!(
            contains_collapsed_ws(&main, &["var A_id = 3;", "export class A {"]),
            "expected `/var A_id = 3;\\s+export class A {{/` in:\n{main}"
        );
        assert!(
            contains_collapsed_ws(&main, &["var B_id = 4;", "class B {"]),
            "expected `/var B_id = 4;\\s+class B {{/` in:\n{main}"
        );
    });
}
