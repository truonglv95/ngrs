//! 1:1 port of `_submodules/angular/packages/compiler-cli/linker/test/fatal_linker_error_spec.ts`.

use ngrs_ngtsc::linker::{FatalLinkerError, LinkerError, is_fatal_linker_error};
use pretty_assertions::assert_eq;

use crate::helpers::ts_expr;

#[test]
fn fatal_linker_error_should_expose_the_node_and_message() {
    let node = ts_expr("({})");
    let err = FatalLinkerError::with_node(node, "Some message");
    assert_eq!(err.node, Some(node));
    assert_eq!(err.message, "Some message");
    assert_eq!(err.error_type(), "FatalLinkerError");
}

#[test]
fn is_fatal_linker_error_should_return_true_if_the_error_is_of_type_fatal_linker_error() {
    let node = ts_expr("({})");
    let error = FatalLinkerError::with_node(node, "Some message");
    assert!(is_fatal_linker_error(&error));

    let linker_error = LinkerError::from(error);
    assert!(is_fatal_linker_error(&linker_error));
}

#[test]
fn is_fatal_linker_error_should_return_false_if_the_error_is_not_of_type_fatal_linker_error() {
    let error = LinkerError::message("Some message");
    assert!(!is_fatal_linker_error(&error));

    let std_error = std::io::Error::other("Some message");
    assert!(!is_fatal_linker_error(&std_error));
}
