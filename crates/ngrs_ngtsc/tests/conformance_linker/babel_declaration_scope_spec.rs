//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/babel/test/babel_declaration_scope_spec.ts`
//! tested directly against [`TsrsDeclarationScope`].

use ngrs_ngtsc::linker::{
    ConstantScopePath, DeclarationScope, SourceType, TsrsDeclarationScope,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{
    Node, SourceFile, is_function_declaration, is_function_expression, is_identifier,
    is_variable_statement,
};
use tsrs_core::P;

use crate::helpers::parse_js;

fn find_var_init(sf: P<SourceFile>, var_name: &str) -> P<Node> {
    fn walk(node: P<Node>, var_name: &str, found: &mut Option<P<Node>>) {
        if found.is_some() {
            return;
        }
        if is_variable_statement(node) {
            for &decl in node
                .as_variable_statement()
                .declaration_list()
                .as_variable_declaration_list()
                .declarations()
                .nodes()
            {
                let vd = decl.as_variable_declaration();
                if is_identifier(vd.name())
                    && vd.name().text() == var_name
                    && let Some(init) = vd.initializer()
                {
                    *found = Some(init);
                    return;
                }
            }
        }
        node.for_each_child(&mut |child| {
            walk(child, var_name, found);
            found.is_some()
        });
    }

    let mut found = None;
    walk(sf.as_node(), var_name, &mut found);
    found.unwrap_or_else(|| panic!("TEST BUG: expected to find variable declaration for {var_name}."))
}

fn find_first_function(sf: P<SourceFile>) -> P<Node> {
    fn walk(node: P<Node>, found: &mut Option<P<Node>>) {
        if found.is_some() {
            return;
        }
        if is_function_declaration(node) || is_function_expression(node) {
            *found = Some(node);
            return;
        }
        node.for_each_child(&mut |child| {
            walk(child, found);
            found.is_some()
        });
    }

    let mut found = None;
    walk(sf.as_node(), &mut found);
    found.expect("TEST BUG: expected to find a function.")
}

#[test]
fn should_return_a_path_to_the_es_module_where_the_expression_was_imported() {
    let ast = parse_js(
        "test.js",
        &[
            "import * as core from '@angular/core';",
            "function foo() {",
            "  var TEST = core;",
            "}",
        ]
        .join("\n"),
    );
    let init_node = find_var_init(ast, "TEST");
    let scope = TsrsDeclarationScope::from_node(init_node, SourceType::Module);
    let constant_scope = scope.get_constant_scope_ref(init_node);
    assert_eq!(constant_scope, Some(ConstantScopePath::Program(ast.as_node())));
}

#[test]
fn should_return_a_path_to_the_es_module_where_the_expression_is_declared() {
    let ast = parse_js(
        "test.js",
        &[
            "var core;",
            "export function foo() {",
            "  var TEST = core;",
            "}",
        ]
        .join("\n"),
    );
    let init_node = find_var_init(ast, "TEST");
    let scope = TsrsDeclarationScope::from_node(init_node, SourceType::Module);
    let constant_scope = scope.get_constant_scope_ref(init_node);
    assert_eq!(constant_scope, Some(ConstantScopePath::Program(ast.as_node())));
}

#[test]
fn should_return_null_if_the_file_is_not_an_es_module() {
    let ast = parse_js(
        "test.js",
        &["var core;", "function foo() {", "  var TEST = core;", "}"].join("\n"),
    );
    let init_node = find_var_init(ast, "TEST");
    let scope = TsrsDeclarationScope::from_node(init_node, SourceType::Script);
    let constant_scope = scope.get_constant_scope_ref(init_node);
    assert_eq!(constant_scope, None);
}

#[test]
fn should_return_the_iife_factory_function_where_the_expression_is_a_parameter() {
    let ast = parse_js(
        "test.js",
        &[
            "var core;",
            "(function(core) {",
            "  var BLOCK = 'block';",
            "  function foo() {",
            "    var TEST = core;",
            "  }",
            "})(core);",
        ]
        .join("\n"),
    );
    let init_node = find_var_init(ast, "TEST");
    let fn_node = find_first_function(ast);
    let scope = TsrsDeclarationScope::from_node(init_node, SourceType::Script);
    let constant_scope = scope.get_constant_scope_ref(init_node).unwrap();
    assert!(constant_scope.is_function());
    assert_eq!(constant_scope.node(), fn_node);
}
