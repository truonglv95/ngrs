//! 1:1 Conformance tests for `@angular/compiler-cli/test/typescript_support_spec.ts`.

use ngrs_ngtsc::core::check_version;
use pretty_assertions::assert_eq;

const MIN_TS_VERSION: &str = "2.7.2";
const MAX_TS_VERSION: &str = "2.8.0";

fn version_error(version: &str) -> String {
    format!(
        "The Angular Compiler requires TypeScript >={MIN_TS_VERSION} and <{MAX_TS_VERSION} but {version} was found instead."
    )
}

#[test]
fn check_version_should_not_throw_when_a_supported_typescript_version_is_used() {
    assert!(check_version("2.7.2", MIN_TS_VERSION, MAX_TS_VERSION).is_ok());
    assert!(check_version("2.7.9", MIN_TS_VERSION, MAX_TS_VERSION).is_ok());
}

#[test]
fn check_version_should_handle_a_typescript_version_less_than_the_minimum_supported_one() {
    assert_eq!(
        check_version("2.4.1", MIN_TS_VERSION, MAX_TS_VERSION).unwrap_err(),
        version_error("2.4.1")
    );
    assert_eq!(
        check_version("2.7.1", MIN_TS_VERSION, MAX_TS_VERSION).unwrap_err(),
        version_error("2.7.1")
    );
}

#[test]
fn check_version_should_handle_a_typescript_version_greater_than_the_maximum_supported_one() {
    assert_eq!(
        check_version("2.9.0", MIN_TS_VERSION, MAX_TS_VERSION).unwrap_err(),
        version_error("2.9.0")
    );
    assert_eq!(
        check_version("2.8.0", MIN_TS_VERSION, MAX_TS_VERSION).unwrap_err(),
        version_error("2.8.0")
    );
}

#[test]
fn check_version_should_throw_when_an_out_of_bounds_pre_release_version_is_used() {
    assert_eq!(
        check_version("2.7.0-beta", MIN_TS_VERSION, MAX_TS_VERSION).unwrap_err(),
        version_error("2.7.0-beta")
    );
    assert_eq!(
        check_version("2.8.5-rc.3", MIN_TS_VERSION, MAX_TS_VERSION).unwrap_err(),
        version_error("2.8.5-rc.3")
    );
}

#[test]
fn check_version_should_not_throw_when_a_valid_pre_release_version_is_used() {
    assert!(check_version("2.7.2-beta", MIN_TS_VERSION, MAX_TS_VERSION).is_ok());
    assert!(check_version("2.7.9-rc.8", MIN_TS_VERSION, MAX_TS_VERSION).is_ok());
}
