// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/format_extended_error/format_extended_error_spec.ts`.

use ngrs_ngtsc::diagnostics::ErrorCode;
use ngrs_ngtsc::typecheck::format_extended_error;
use pretty_assertions::assert_eq;

#[test]
fn should_format_the_message_without_repeating_the_error_code() {
    assert_eq!(
        format_extended_error(ErrorCode::UninvokedTrackFunction, Some("message")),
        "message. Find more at https://angular.dev/extended-diagnostics/NG8115",
    );

    assert_eq!(
        format_extended_error(ErrorCode::DeferTriggerMisconfiguration, Some("Some text.")),
        "Some text. Find more at https://angular.dev/extended-diagnostics/NG8021",
    );
}

#[test]
fn should_only_return_the_link_when_there_is_no_message() {
    assert_eq!(
        format_extended_error(ErrorCode::UninvokedTrackFunction, None),
        "Find more at https://angular.dev/extended-diagnostics/NG8115",
    );
}
