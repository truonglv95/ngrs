//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/test/file_linker/emit_scopes/local_emit_scope_spec.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use ngrs_compiler::ConstantPool;
use ngrs_compiler::output::output_ast as o;
use ngrs_ngtsc::linker::{LinkedDefinition, LocalEmitScope, Translator};
use ngrs_ngtsc::translator::{AstFactory, TypeScriptAstFactory};
use pretty_assertions::assert_eq;
use tsrs_core::P;
use tsrs_printer::{EmitContext, new_emit_context};

use crate::helpers::generate_with_context;

fn create_local_emit_scope() -> (LocalEmitScope, P<EmitContext>) {
    let ec = new_emit_context();
    let factory = Rc::new(RefCell::new(TypeScriptAstFactory::with_emit_context(
        false, ec,
    )));
    let translator = Translator::new(Rc::clone(&factory));
    let ng_import = factory.borrow_mut().create_identifier("core");
    (LocalEmitScope::new(ng_import, translator, factory), ec)
}

fn add_shared_statement(constant_pool: &mut ConstantPool) {
    let const_array = o::literal_arr(vec![o::literal("CONST")]);
    // Add twice so ConstantPool creates a shared statement
    constant_pool.get_const_literal(const_array.clone(), false);
    constant_pool.get_const_literal(const_array, false);
}

#[test]
fn translate_definition_should_translate_the_given_output_ast_into_a_texpression_wrapped_in_an_iife()
 {
    let (mut emit_scope, ec) = create_local_emit_scope();
    add_shared_statement(emit_scope.constant_pool_mut());

    let def = emit_scope
        .translate_definition(&LinkedDefinition {
            expression: o::fn_expr_full(Vec::new(), Vec::new(), None, None, Some("foo".to_owned())),
            statements: Vec::new(),
        })
        .unwrap();
    assert_eq!(
        generate_with_context(def, None, Some(ec)),
        "function () { const _c0 = [\"CONST\"]; return function foo() { }; }()"
    );
}

#[test]
fn translate_definition_should_use_the_ng_import_identifier_for_imports_when_translating() {
    let (mut emit_scope, ec) = create_local_emit_scope();
    add_shared_statement(emit_scope.constant_pool_mut());

    let core_import_ref = o::ExternalReference::new(Some("@angular/core"), Some("foo"));
    let def = emit_scope
        .translate_definition(&LinkedDefinition {
            expression: o::import_expr(core_import_ref).prop("bar").call_fn(Vec::new()),
            statements: Vec::new(),
        })
        .unwrap();
    assert_eq!(
        generate_with_context(def, None, Some(ec)),
        "function () { const _c0 = [\"CONST\"]; return core.foo.bar(); }()"
    );
}

#[test]
fn translate_definition_should_not_emit_an_iife_if_there_are_no_shared_constants() {
    let (emit_scope, ec) = create_local_emit_scope();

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
fn get_constant_statements_should_throw_an_error() {
    let (emit_scope, _ec) = create_local_emit_scope();
    assert!(emit_scope.get_constant_statements().is_err());
}
