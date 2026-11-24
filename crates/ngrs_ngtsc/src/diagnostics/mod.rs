//! Port of `@angular/compiler-cli/src/ngtsc/diagnostics/`
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/diagnostics/`

pub mod error;
pub mod error_code;
pub mod extended_template_diagnostic_name;

pub use error::{
    FatalDiagnosticError, NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageChain,
    NgDiagnosticMessageText, NgRelatedInformation, add_diagnostic_chain,
    is_local_compilation_diagnostic, is_local_compilation_ts_diagnostic, make_diagnostic,
    make_diagnostic_chain, make_diagnostic_with_category, make_related_information,
};
pub use error_code::{
    COMPILER_VERSION_PLACEHOLDER, DOC_PAGE_BASE_URL, ERROR_DETAILS_PAGE_BASE_URL, ErrorCode,
    absolute_error_code_from_diagnostic_code, add_diagnostic_details,
    doc_page_base_url_for_version, error_code_from_diagnostic_code,
    error_code_with_guide_from_diagnostic_code, error_details_page_base_url_for_version,
    format_compiler_error_code, ng_error_code, replace_ts_with_ng_in_errors,
};
pub use extended_template_diagnostic_name::{
    ExtendedTemplateDiagnosticName, UnknownExtendedTemplateDiagnosticError,
};

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::str::FromStr;
    use std::sync::Arc;

    use ngrs_compiler::util::{
        ParseError, ParseErrorLevel, ParseLocation, ParseSourceFile, ParseSourceSpan, Version,
    };
    use pretty_assertions::assert_eq;
    use tsrs_ast::{SourceFileParseOptions, is_class_declaration};
    use tsrs_core::tspath::Path;
    use tsrs_core::{P, ScriptKind};
    use tsrs_parser::parse_source_file;

    use super::*;

    fn parse_ts(file_name: &str, code: &str) -> P<tsrs_ast::SourceFile> {
        let opts = SourceFileParseOptions {
            file_name: file_name.to_owned(),
            path: Path::new(file_name),
            ..Default::default()
        };
        parse_source_file(opts, code, ScriptKind::TS)
    }

    #[test]
    fn error_codes_are_unique_and_match_angular_encoding() {
        let mut seen = HashSet::new();
        for &code in ErrorCode::ALL {
            assert!(seen.insert(code.code()), "duplicate code: {code:?}");
        }

        assert_eq!(ErrorCode::DecoratorArgNotLiteral.code(), 1001);
        assert_eq!(ErrorCode::DecoratorArgNotLiteral.raw_value(), -1001);
        assert!(ErrorCode::DecoratorArgNotLiteral.has_guide());
        assert_eq!(ng_error_code(ErrorCode::DecoratorArgNotLiteral), -991_001);

        assert_eq!(ErrorCode::DecoratorArityWrong.code(), 1002);
        assert_eq!(ErrorCode::DecoratorArityWrong.raw_value(), 1002);
        assert!(!ErrorCode::DecoratorArityWrong.has_guide());
        assert_eq!(ng_error_code(ErrorCode::DecoratorArityWrong), -991_002);

        assert_eq!(ng_error_code(ErrorCode::ComponentNotStandalone), -992_010);
        assert_eq!(ng_error_code(ErrorCode::DirectiveNotStandalone), -992_011);
        assert_eq!(ng_error_code(ErrorCode::TemplateParseError), -995_002);
        assert_eq!(ng_error_code(ErrorCode::SchemaInvalidElement), -998_001);
        assert_eq!(ng_error_code(ErrorCode::SplitTwoWayBinding), -998_007);
        assert_eq!(ng_error_code(ErrorCode::MissingRequiredInputs), -998_008);
        assert_eq!(ng_error_code(ErrorCode::MissingRequiredInput), -998_008);
        assert_eq!(ng_error_code(ErrorCode::SuggestStrictTemplates), -9_910_001);
        assert_eq!(
            ng_error_code(ErrorCode::DeferBlockInvalidNameParameter),
            -9_911_102
        );
    }

    #[test]
    fn format_error_codes_and_guide_lookup() {
        assert_eq!(
            format_compiler_error_code(ErrorCode::DecoratorArgNotLiteral),
            "NG1001"
        );
        assert_eq!(
            format_compiler_error_code(ErrorCode::DecoratorArityWrong),
            "NG1002"
        );

        assert_eq!(
            error_code_with_guide_from_diagnostic_code(-991_001),
            Some(ErrorCode::DecoratorArgNotLiteral)
        );
        assert_eq!(error_code_with_guide_from_diagnostic_code(-991_002), None);
        assert_eq!(
            error_code_from_diagnostic_code(-991_002),
            Some(ErrorCode::DecoratorArityWrong)
        );
        assert_eq!(error_code_from_diagnostic_code(2322), None);

        assert_eq!(
            add_diagnostic_details(ErrorCode::DecoratorArgNotLiteral, "message"),
            format!("message. Find more at {ERROR_DETAILS_PAGE_BASE_URL}/NG1001")
        );
        assert_eq!(
            add_diagnostic_details(ErrorCode::SchemaInvalidElement, "Invalid element."),
            format!("Invalid element. Find more at {ERROR_DETAILS_PAGE_BASE_URL}/NG8001")
        );

        let stable = Version::new("20.1.0");
        assert_eq!(
            error_details_page_base_url_for_version(&stable),
            "https://v20.angular.dev/errors"
        );
        let rc = Version::new("20.0.0-rc.1");
        assert_eq!(
            error_details_page_base_url_for_version(&rc),
            "https://next.angular.dev/errors"
        );
    }

    #[test]
    fn replace_ts_with_ng_in_ansi_formatted_errors() {
        let formatted = "\u{001b}[91merror\u{001b}[0m\u{001b}[90m TS-992010: \u{001b}[0mComponent is not standalone.";
        let replaced = replace_ts_with_ng_in_errors(formatted);
        assert_eq!(
            replaced,
            "\u{001b}[91merror\u{001b}[0m\u{001b}[90m NG2010: \u{001b}[0mComponent is not standalone."
        );
    }

    #[test]
    fn extended_template_diagnostic_name_round_trips() {
        for &diag_name in ExtendedTemplateDiagnosticName::ALL {
            let s = diag_name.as_str();
            assert_eq!(ExtendedTemplateDiagnosticName::from_str(s), Ok(diag_name));
            assert_eq!(diag_name.to_string(), s);
            let code = diag_name.error_code();
            assert_eq!(
                ExtendedTemplateDiagnosticName::from_error_code(code),
                Some(diag_name)
            );
        }
        assert!(ExtendedTemplateDiagnosticName::from_str("nonExistentCheck").is_err());
    }

    #[test]
    fn make_diagnostic_and_tsrs_diagnostic_round_trip() {
        let sf = parse_ts("/app/my.component.ts", "  /* comment */ export class MyCmp {}");
        let class_node = sf
            .statements()
            .nodes()
            .iter()
            .copied()
            .find(|&n| is_class_declaration(n))
            .expect("expected class declaration");
        let class_ident = class_node.name().expect("expected class identifier");

        let chain = add_diagnostic_chain(
            "Decorator argument has wrong type",
            vec![make_diagnostic_chain(
                "Value could not be determined statically.",
                None,
            )],
        );
        let related = make_related_information(class_ident, "Class is declared here.");
        let ng_diag = make_diagnostic(
            ErrorCode::ValueHasWrongType,
            class_node,
            chain,
            Some(vec![related]),
        );

        assert_eq!(ng_diag.code, -991_010);
        assert_eq!(ng_diag.category, NgDiagnosticCategory::Error);
        assert_eq!(ng_diag.start, Some(16)); // skips leading spaces + block comment
        assert_eq!(ng_diag.length, Some(21)); // `export class MyCmp {}`
        assert_eq!(
            ng_diag.flatten_message(),
            "Decorator argument has wrong type\n  Value could not be determined statically."
        );

        let ts_diag = ng_diag.to_ts_diagnostic();
        assert_eq!(ts_diag.code(), -991_010);
        assert_eq!(ts_diag.pos(), Some(16));
        assert_eq!(ts_diag.len(), Some(21));
        assert_eq!(ts_diag.message_chain().len(), 1);
        assert_eq!(ts_diag.related_information().len(), 1);

        let round_tripped = NgDiagnostic::from_ts_diagnostic(ts_diag);
        assert_eq!(round_tripped.code, ng_diag.code);
        assert_eq!(round_tripped.category, ng_diag.category);
        assert_eq!(round_tripped.start, ng_diag.start);
        assert_eq!(round_tripped.length, ng_diag.length);
        assert_eq!(round_tripped.flatten_message(), ng_diag.flatten_message());
        assert_eq!(round_tripped.related_information.len(), 1);
        assert_eq!(
            round_tripped.related_information[0].message_text,
            "Class is declared here."
        );

        let fatal = FatalDiagnosticError::new(
            ErrorCode::LocalCompilationUnresolvedConst,
            class_ident,
            "Cannot resolve imported constant in local mode",
        );
        let fatal_diag = fatal.to_diagnostic();
        assert!(is_local_compilation_diagnostic(&fatal_diag));
        assert!(is_local_compilation_ts_diagnostic(fatal.to_ts_diagnostic()));
    }

    #[test]
    fn parse_error_conversion_round_trip() {
        let html = Arc::new(ParseSourceFile::new(
            "<div>\n  <span>unclosed\n</div>",
            "/app/my.component.html",
        ));
        let start = ParseLocation::new(Arc::clone(&html), 8, 1, 2);
        let end = ParseLocation::new(html, 14, 1, 8);
        let span = ParseSourceSpan::new(start, end);
        let parse_err = ParseError::with_related_error(
            span,
            "Unexpected closing tag \"div\"",
            ParseErrorLevel::Warning,
            Some("Tag \"span\" was opened here".to_owned()),
        );

        let ng_diag = NgDiagnostic::from_parse_error(&parse_err, ErrorCode::TemplateParseError, None);
        assert_eq!(ng_diag.code, -995_002);
        assert_eq!(ng_diag.category, NgDiagnosticCategory::Warning);
        assert_eq!(ng_diag.start, Some(8));
        assert_eq!(ng_diag.length, Some(6));
        assert_eq!(
            ng_diag.file_name.as_deref(),
            Some("/app/my.component.html")
        );

        let back = ng_diag.to_parse_error();
        assert_eq!(back.msg, "Unexpected closing tag \"div\"");
        assert_eq!(back.level, ParseErrorLevel::Warning);
        assert_eq!(
            back.related_error.as_deref(),
            Some("Tag \"span\" was opened here")
        );
        assert_eq!(back.span.start.offset, 8);
        assert_eq!(back.span.end.offset, 14);
    }
}
