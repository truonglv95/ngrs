//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/diagnostics/test/format_compiler_error_spec.ts`.

use ngrs_ngtsc::diagnostics::{
    ERROR_DETAILS_PAGE_BASE_URL, ErrorCode, add_diagnostic_details, format_compiler_error_code,
    ng_error_code,
};
use pretty_assertions::assert_eq;

#[test]
fn formats_compiler_error_codes_using_the_absolute_enum_value() {
    assert_eq!(ErrorCode::DecoratorArgNotLiteral.raw_value(), -1001);
    assert_eq!(ErrorCode::DecoratorArityWrong.raw_value(), 1002);
    assert_eq!(
        format_compiler_error_code(ErrorCode::DecoratorArgNotLiteral),
        "NG1001"
    );
    assert_eq!(
        format_compiler_error_code(ErrorCode::DecoratorArityWrong),
        "NG1002"
    );
}

#[test]
fn keeps_diagnostic_codes_stable_for_error_codes_with_guide_markers() {
    assert_eq!(ng_error_code(ErrorCode::DecoratorArgNotLiteral), -991_001);
    assert_eq!(ng_error_code(ErrorCode::DecoratorArityWrong), -991_002);
}

#[test]
fn adds_error_guide_details_to_diagnostic_message_text() {
    assert_eq!(
        add_diagnostic_details(ErrorCode::DecoratorArgNotLiteral, "message"),
        format!("message. Find more at {ERROR_DETAILS_PAGE_BASE_URL}/NG1001")
    );
}
