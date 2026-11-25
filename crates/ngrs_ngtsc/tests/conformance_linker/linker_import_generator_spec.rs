//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/test/linker_import_generator_spec.ts`.

use ngrs_ngtsc::linker::LinkerImportGenerator;
use ngrs_ngtsc::translator::{AstFactory, ImportRequest, TypeScriptAstFactory};
use pretty_assertions::assert_eq;
use tsrs_ast::is_property_access_expression;

use crate::helpers::parse_ts;

#[test]
fn generate_namespace_import_should_error_if_the_import_is_not_angular_core() {
    let sf = parse_ts("test.ts", "");
    let mut factory = TypeScriptAstFactory::new(false);
    let ng_import = factory.create_identifier("ngImport");
    let generator = LinkerImportGenerator::new(factory.node_factory().clone(), ng_import);

    let err = generator
        .try_add_import_request(&ImportRequest::namespace(sf, "other/import"))
        .unwrap_err();
    assert_eq!(
        err.message,
        "Unable to import from anything other than '@angular/core'"
    );
}

#[test]
fn generate_namespace_import_should_return_the_ng_import_expression_for_angular_core() {
    let sf = parse_ts("test.ts", "");
    let mut factory = TypeScriptAstFactory::new(false);
    let ng_import = factory.create_identifier("ngImport");
    let generator = LinkerImportGenerator::new(factory.node_factory().clone(), ng_import);

    let result = generator
        .try_add_import_request(&ImportRequest::namespace(sf, "@angular/core"))
        .unwrap();
    assert_eq!(result, ng_import);
}

#[test]
fn generate_named_import_should_error_if_the_import_is_not_angular_core() {
    let sf = parse_ts("test.ts", "");
    let mut factory = TypeScriptAstFactory::new(false);
    let ng_import = factory.create_identifier("ngImport");
    let generator = LinkerImportGenerator::new(factory.node_factory().clone(), ng_import);

    let err = generator
        .try_add_import_request(&ImportRequest::named(sf, "other/import", "someSymbol"))
        .unwrap_err();
    assert_eq!(
        err.message,
        "Unable to import from anything other than '@angular/core'"
    );
}

#[test]
fn generate_named_import_should_return_a_property_access_containing_the_ng_import_expression() {
    let sf = parse_ts("test.ts", "");
    let mut factory = TypeScriptAstFactory::new(false);
    let ng_import = factory.create_identifier("ngImport");
    let generator = LinkerImportGenerator::new(factory.node_factory().clone(), ng_import);

    let result = generator
        .try_add_import_request(&ImportRequest::named(sf, "@angular/core", "someSymbol"))
        .unwrap();
    assert!(is_property_access_expression(result));
    let pa = result.as_property_access_expression();
    assert_eq!(pa.name().text(), "someSymbol");
    assert_eq!(pa.expression(), ng_import);
}
