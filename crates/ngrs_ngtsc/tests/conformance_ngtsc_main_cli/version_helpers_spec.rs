//! 1:1 Conformance tests for `@angular/compiler-cli/test/version_helpers_spec.ts`.

use ngrs_ngtsc::core::{compare_numbers, compare_versions, is_version_between, to_numbers};
use pretty_assertions::assert_eq;

#[test]
fn to_numbers_should_handle_strings() {
    assert_eq!(to_numbers("2").unwrap(), vec![2]);
    assert_eq!(to_numbers("2.1").unwrap(), vec![2, 1]);
    assert_eq!(to_numbers("2.0.1").unwrap(), vec![2, 0, 1]);
}

#[test]
fn compare_numbers_should_handle_empty_arrays() {
    assert_eq!(compare_numbers(&[], &[]), 0);
}

#[test]
fn compare_numbers_should_handle_arrays_of_same_length() {
    assert_eq!(compare_numbers(&[1], &[3]), -1);
    assert_eq!(compare_numbers(&[3], &[1]), 1);

    assert_eq!(compare_numbers(&[1, 0], &[1, 0]), 0);

    assert_eq!(compare_numbers(&[1, 1], &[1, 0]), 1);
    assert_eq!(compare_numbers(&[1, 0], &[1, 1]), -1);

    assert_eq!(compare_numbers(&[1, 0, 9], &[1, 1, 0]), -1);
    assert_eq!(compare_numbers(&[1, 1, 0], &[1, 0, 9]), 1);
}

#[test]
fn compare_numbers_should_handle_arrays_of_different_length() {
    assert_eq!(compare_numbers(&[2], &[2, 1]), -1);
    assert_eq!(compare_numbers(&[2, 1], &[2]), 1);

    assert_eq!(compare_numbers(&[0, 9], &[1]), -1);
    assert_eq!(compare_numbers(&[1], &[0, 9]), 1);

    assert_eq!(compare_numbers(&[2], &[]), 1);
    assert_eq!(compare_numbers(&[], &[2]), -1);

    assert_eq!(compare_numbers(&[1, 0], &[1, 0, 0, 0]), 0);
}

#[test]
fn is_version_between_should_correctly_check_if_a_typescript_version_is_within_a_given_range() {
    assert_eq!(is_version_between("2.7.0", "2.40", None).unwrap(), false);
    assert_eq!(is_version_between("2.40", "2.7.0", None).unwrap(), true);

    assert_eq!(
        is_version_between("2.7.2", "2.7.0", Some("2.8.0")).unwrap(),
        true
    );

    assert_eq!(
        is_version_between("2.7.2", "2.7.7", Some("2.8.0")).unwrap(),
        false
    );
}

#[test]
fn compare_versions_should_correctly_compare_versions() {
    assert_eq!(compare_versions("2.7.0", "2.40").unwrap(), -1);
    assert_eq!(compare_versions("2.40", "2.7.0").unwrap(), 1);
    assert_eq!(compare_versions("2.40", "2.40").unwrap(), 0);
    assert_eq!(compare_versions("2.40", "2.41").unwrap(), -1);
    assert_eq!(compare_versions("2", "2.1").unwrap(), -1);
}
