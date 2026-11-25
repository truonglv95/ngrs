//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/test/file_linker/translator_spec.ts`.

use ngrs_compiler::output::output_ast as o;
use ngrs_ngtsc::linker::{LinkerImportGenerator, Translator};
use ngrs_ngtsc::translator::{AstFactory, TranslatorOptions, TypeScriptAstFactory};
use pretty_assertions::assert_eq;
use tsrs_printer::new_emit_context;

use crate::helpers::generate_with_context;

#[test]
fn translate_expression_should_generate_expression_specific_output() {
    let ec = new_emit_context();
    let mut factory = TypeScriptAstFactory::with_emit_context(false, ec);
    let ng_import = factory.create_identifier("ngImport");
    let mut import_generator = LinkerImportGenerator::new(factory.node_factory().clone(), ng_import);
    let translator = Translator::from_factory(factory);

    let output_ast = o::variable("foo").set(o::literal(42));
    let translated = translator
        .translate_expression(&output_ast, &mut import_generator, TranslatorOptions::default())
        .unwrap();
    assert_eq!(generate_with_context(translated, None, Some(ec)), "foo = 42");
}

#[test]
fn translate_statement_should_generate_statement_specific_output() {
    let ec = new_emit_context();
    let mut factory = TypeScriptAstFactory::with_emit_context(false, ec);
    let ng_import = factory.create_identifier("ngImport");
    let mut import_generator = LinkerImportGenerator::new(factory.node_factory().clone(), ng_import);
    let translator = Translator::from_factory(factory);

    let output_ast = o::variable("foo").set(o::literal(42)).to_stmt();
    let translated = translator
        .translate_statement(&output_ast, &mut import_generator, TranslatorOptions::default())
        .unwrap();
    assert_eq!(generate_with_context(translated, None, Some(ec)), "foo = 42;");
}
