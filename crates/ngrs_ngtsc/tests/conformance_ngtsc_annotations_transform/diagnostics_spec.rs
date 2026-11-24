//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/common/test/diagnostics_spec.ts`.

use ngrs_ngtsc::annotations::common::create_value_has_wrong_type_error;
use ngrs_ngtsc::diagnostics::{
    FatalDiagnosticError, NgDiagnosticMessageChain, NgDiagnosticMessageText, NgRelatedInformation,
};
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::partial_evaluator::PartialEvaluator;
use ngrs_ngtsc::reflection::TypeScriptReflectionHost;
use pretty_assertions::assert_eq;
use tsrs_compiler::Program;

use crate::test_helpers_2::{get_variable_declaration, make_program};

fn get_source_code(diag: &NgRelatedInformation) -> &str {
    let sf = diag.file.expect("expected relatedInformation file");
    let start = diag.start as usize;
    let length = diag.length as usize;
    &sf.text()[start..start + length]
}

fn create_error(
    code: &str,
    expr: &str,
    message_text: &str,
    supporting_files: &[(&str, &str)],
) -> (FatalDiagnosticError, &'static Program) {
    let entry_contents = format!("{code}; const target$ = {expr}");
    let mut files = vec![("/entry.ts", entry_contents.as_str())];
    files.extend_from_slice(supporting_files);

    let out = make_program(&files, None, false);
    let decl = get_variable_declaration(out.program, "/entry.ts", "target$");
    let value_expr = decl
        .as_variable_declaration()
        .initializer()
        .expect("expected target$ initializer");

    let reflection_host = TypeScriptReflectionHost::from_program(out.program);
    let evaluator = PartialEvaluator::new(&reflection_host, None);
    let value = evaluator.evaluate(value_expr);
    let error = create_value_has_wrong_type_error(value_expr, &value, message_text);
    (error, out.program)
}

fn unwrap_chain(err: &FatalDiagnosticError) -> &NgDiagnosticMessageChain {
    match &err.diagnostic_message {
        NgDiagnosticMessageText::Chain(chain) => chain,
        NgDiagnosticMessageText::Flat(t) => {
            panic!("Created error must have a message chain, got string: {t}")
        }
    }
}

#[test]
fn create_value_error_should_include_a_trace_for_dynamic_values() {
    let (error, program) = create_error("", "nonexistent", "Error message", &[]);
    let entry_sf = program
        .get_source_file(absolute_from("/entry.ts").as_str())
        .unwrap();

    let chain = unwrap_chain(&error);
    assert_eq!(chain.message_text, "Error message");
    assert_eq!(chain.next.len(), 1);
    assert_eq!(
        chain.next[0].message_text,
        "Value could not be determined statically."
    );

    assert_eq!(error.related_information.len(), 1);
    assert_eq!(
        error.related_information[0].message_text,
        "Unknown reference."
    );
    assert_eq!(
        error.related_information[0].file.unwrap().file_name(),
        entry_sf.file_name()
    );
    assert_eq!(get_source_code(&error.related_information[0]), "nonexistent");
}

#[test]
fn create_value_error_should_include_a_pointer_for_a_reference_to_a_named_declaration() {
    let (error, program) = create_error(
        "import {Foo} from './foo';",
        "Foo",
        "Error message",
        &[("/foo.ts", "export class Foo {}")],
    );
    let foo_sf = program
        .get_source_file(absolute_from("/foo.ts").as_str())
        .unwrap();

    let chain = unwrap_chain(&error);
    assert_eq!(chain.message_text, "Error message");
    assert_eq!(chain.next.len(), 1);
    assert_eq!(chain.next[0].message_text, "Value is a reference to 'Foo'.");

    assert_eq!(error.related_information.len(), 1);
    assert_eq!(
        error.related_information[0].message_text,
        "Reference is declared here."
    );
    assert_eq!(
        error.related_information[0].file.unwrap().file_name(),
        foo_sf.file_name()
    );
    assert_eq!(get_source_code(&error.related_information[0]), "Foo");
}

#[test]
fn create_value_error_should_include_a_pointer_for_a_reference_to_an_anonymous_declaration() {
    let (error, program) = create_error(
        "import Foo from './foo';",
        "Foo",
        "Error message",
        &[("/foo.ts", "export default class {}")],
    );
    let foo_sf = program
        .get_source_file(absolute_from("/foo.ts").as_str())
        .unwrap();

    let chain = unwrap_chain(&error);
    assert_eq!(chain.message_text, "Error message");
    assert_eq!(chain.next.len(), 1);
    assert_eq!(
        chain.next[0].message_text,
        "Value is a reference to an anonymous declaration."
    );

    assert_eq!(error.related_information.len(), 1);
    assert_eq!(
        error.related_information[0].message_text,
        "Reference is declared here."
    );
    assert_eq!(
        error.related_information[0].file.unwrap().file_name(),
        foo_sf.file_name()
    );
    assert_eq!(
        get_source_code(&error.related_information[0]),
        "export default class {}"
    );
}

#[test]
fn create_value_error_should_include_a_representation_of_the_values_type() {
    let (error, _) = create_error("", "{a: 2}", "Error message", &[]);

    let chain = unwrap_chain(&error);
    assert_eq!(chain.message_text, "Error message");
    assert_eq!(chain.next.len(), 1);
    assert_eq!(
        chain.next[0].message_text,
        "Value is of type '{ a: number }'."
    );

    assert!(error.related_information.is_empty());
}
