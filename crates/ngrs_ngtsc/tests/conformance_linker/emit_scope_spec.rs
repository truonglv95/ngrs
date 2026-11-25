//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/test/file_linker/emit_scopes/emit_scope_spec.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use ngrs_compiler::output::output_ast as o;
use ngrs_ngtsc::linker::{EmitScope, LinkedDefinition, Translator};
use ngrs_ngtsc::translator::{AstFactory, TypeScriptAstFactory};
use pretty_assertions::assert_eq;
use tsrs_printer::{EmitContext, new_emit_context};

use crate::helpers::generate_with_context;

fn create_emit_scope() -> (EmitScope, P<EmitContext>) {
    let ec = new_emit_context();
    let factory = Rc::new(RefCell::new(TypeScriptAstFactory::with_emit_context(
        false, ec,
    )));
    let translator = Translator::new(Rc::clone(&factory));
    let ng_import = factory.borrow_mut().create_identifier("core");
    (EmitScope::new(ng_import, translator, factory), ec)
}

use tsrs_core::P;

#[test]
fn translate_definition_should_translate_the_given_output_ast_into_a_texpression() {
    let (emit_scope, ec) = create_emit_scope();
    let def = emit_scope
        .translate_definition(&LinkedDefinition {
            expression: o::fn_expr_full(Vec::new(), Vec::new(), None, None, Some("foo".to_owned())),
            statements: Vec::new(),
        })
        .unwrap();
    assert_eq!(
        generate_with_context(def, None, Some(ec)),
        "function foo() { }"
    );
}

#[test]
fn translate_definition_should_use_an_iife_if_the_definition_being_emitted_includes_associated_statements()
 {
    let (emit_scope, ec) = create_emit_scope();
    let def = emit_scope
        .translate_definition(&LinkedDefinition {
            expression: o::fn_expr_full(Vec::new(), Vec::new(), None, None, Some("foo".to_owned())),
            statements: vec![o::variable("testFn").call_fn(Vec::new()).to_stmt()],
        })
        .unwrap();
    assert_eq!(
        generate_with_context(def, None, Some(ec)),
        "function () { testFn(); return function foo() { }; }()"
    );
}

#[test]
fn translate_definition_should_use_the_ng_import_identifier_for_imports_when_translating() {
    let (emit_scope, ec) = create_emit_scope();
    let core_import_ref = o::ExternalReference::new(Some("@angular/core"), Some("foo"));
    let def = emit_scope
        .translate_definition(&LinkedDefinition {
            expression: o::import_expr(core_import_ref).prop("bar").call_fn(Vec::new()),
            statements: Vec::new(),
        })
        .unwrap();
    assert_eq!(
        generate_with_context(def, None, Some(ec)),
        "core.foo.bar()"
    );
}

#[test]
fn translate_definition_should_not_emit_any_shared_constants_in_the_replacement_expression() {
    let (mut emit_scope, ec) = create_emit_scope();
    let const_array = o::literal_arr(vec![o::literal("CONST")]);
    emit_scope
        .constant_pool
        .get_const_literal(const_array.clone(), false);
    emit_scope
        .constant_pool
        .get_const_literal(const_array, false);

    let def = emit_scope
        .translate_definition(&LinkedDefinition {
            expression: o::fn_expr_full(Vec::new(), Vec::new(), None, None, Some("foo".to_owned())),
            statements: Vec::new(),
        })
        .unwrap();
    assert_eq!(
        generate_with_context(def, None, Some(ec)),
        "function foo() { }"
    );
}

#[test]
fn get_constant_statements_should_return_any_constant_statements_that_were_added_to_the_constant_pool()
 {
    let (mut emit_scope, ec) = create_emit_scope();
    let const_array = o::literal_arr(vec![o::literal("CONST")]);
    emit_scope
        .constant_pool
        .get_const_literal(const_array.clone(), false);
    emit_scope
        .constant_pool
        .get_const_literal(const_array, false);

    let statements = emit_scope.get_constant_statements().unwrap();
    let rendered: Vec<String> = statements
        .into_iter()
        .map(|s| generate_with_context(s, None, Some(ec)))
        .collect();
    assert_eq!(rendered, vec!["const _c0 = [\"CONST\"];"]);
}
