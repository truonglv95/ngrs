//! Template diagnostic creation, filtering, and `.ngtypecheck.ts` -> template translation.
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/typecheck/diagnostics/src/diagnostic.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/src/diagnostics.ts`

use std::cell::RefCell;

use ngrs_compiler::util::{ParseError, ParseErrorLevel, ParseSourceSpan};
use rustc_hash::FxHashMap;
use tsrs_ast::{Diagnostic, SourceFile, SourceFileParseOptions};
use tsrs_core::{
    P, ScriptKind,
    tspath::{EncodedRootLength, Path, get_encoded_root_length, normalize_path},
};
use tsrs_parser::parse_source_file;

use crate::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageText, NgRelatedInformation,
    add_diagnostic_chain, make_diagnostic_chain, ng_error_code,
};
use crate::util::{get_source_file, node_start_and_width};

use super::api::{
    DeprecatedDiagnosticInfo, TemplateDiagnostic, TemplateId, TemplateRelatedMessage,
    TemplateSourceMapping,
};
use super::source::TypeCheckSourceResolver;
use super::tcb_util::get_source_mapping;

type ParseTemplateAsSourceFileFn = Box<dyn Fn(&str, &str) -> Result<P<SourceFile>, String>>;

thread_local! {
    static PARSED_TEMPLATE_SF_CACHE: RefCell<FxHashMap<(String, String), P<SourceFile>>> =
        RefCell::new(FxHashMap::default());
    static PARSE_TEMPLATE_AS_SOURCE_FILE_FOR_TEST: RefCell<Option<ParseTemplateAsSourceFileFn>> =
        RefCell::new(None);
}

/// Overrides template `SourceFile` parsing during tests (`setParseTemplateAsSourceFileForTest`).
pub fn set_parse_template_as_source_file_for_test(
    f: impl Fn(&str, &str) -> Result<P<SourceFile>, String> + 'static,
) {
    PARSE_TEMPLATE_AS_SOURCE_FILE_FOR_TEST.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(f));
    });
}

/// Resets template `SourceFile` parsing override (`resetParseTemplateAsSourceFileForTest`).
pub fn reset_parse_template_as_source_file_for_test() {
    PARSE_TEMPLATE_AS_SOURCE_FILE_FOR_TEST.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

fn normalize_template_source_file_name(file_name: &str) -> String {
    if get_encoded_root_length(file_name) == EncodedRootLength::Relative {
        normalize_path(&format!("/{file_name}"))
    } else {
        normalize_path(file_name)
    }
}

fn get_or_parse_template_source_file(
    file_name: &str,
    template: &str,
) -> Result<P<SourceFile>, String> {
    if let Some(res) = PARSE_TEMPLATE_AS_SOURCE_FILE_FOR_TEST
        .with(|slot| slot.borrow().as_ref().map(|f| f(file_name, template)))
    {
        return res;
    }

    let key = (file_name.to_owned(), template.to_owned());
    Ok(PARSED_TEMPLATE_SF_CACHE.with(|cache| {
        if let Some(&cached) = cache.borrow().get(&key) {
            return cached;
        }
        let sf_file_name = normalize_template_source_file_name(file_name);
        let parsed = parse_source_file(
            SourceFileParseOptions {
                file_name: sf_file_name.clone(),
                path: Path::new(&sf_file_name),
                ..Default::default()
            },
            template,
            ScriptKind::JSX,
        );
        cache.borrow_mut().insert(key, parsed);
        parsed
    }))
}

/// Constructs a [`TemplateDiagnostic`] for a [`ParseSourceSpan`] within a component template or
/// directive host binding.
///
/// Mirrors `makeTemplateDiagnostic` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/diagnostics/src/diagnostic.ts`.
#[allow(clippy::too_many_arguments)]
pub fn make_template_diagnostic(
    id: impl Into<TemplateId>,
    mapping: &TemplateSourceMapping,
    span: &ParseSourceSpan,
    category: NgDiagnosticCategory,
    code: i32,
    message_text: impl Into<NgDiagnosticMessageText>,
    related_messages: Option<&[TemplateRelatedMessage]>,
    deprecated_info: Option<&DeprecatedDiagnosticInfo>,
) -> TemplateDiagnostic {
    let id = id.into();
    let message_text = message_text.into();
    let reports_deprecated = deprecated_info.is_some_and(|d| d.reports_deprecated);

    match mapping {
        TemplateSourceMapping::Direct { node } => {
            let sf = get_source_file(*node);
            let mut related_information: Vec<NgRelatedInformation> = Vec::new();
            if let Some(rms) = related_messages {
                for rm in rms {
                    let file = rm.source_file.or(sf);
                    related_information.push(NgRelatedInformation {
                        category: NgDiagnosticCategory::Message,
                        code: 0,
                        file,
                        file_name: file.map(|f| f.file_name().to_owned()),
                        start: rm.start,
                        length: rm.end.saturating_sub(rm.start),
                        message_text: rm.text.clone(),
                    });
                }
            }
            if let Some(dep) = deprecated_info {
                related_information.extend(dep.related_messages.iter().cloned());
            }

            let diagnostic = NgDiagnostic {
                category,
                code,
                file: sf,
                file_name: sf
                    .map(|f| f.file_name().to_owned())
                    .or_else(|| Some(span.start.file.url.clone())),
                start: Some(span.start.offset as u32),
                length: Some(span.end.offset.saturating_sub(span.start.offset) as u32),
                message_text,
                related_information,
                source: "ngtsc",
                reports_unnecessary: false,
                reports_deprecated,
            };

            TemplateDiagnostic {
                diagnostic,
                source_file: sf,
                type_check_id: id,
                span: Some(span.clone()),
                error_code: crate::diagnostics::error_code_from_diagnostic_code(code),
            }
        }
        TemplateSourceMapping::Indirect {
            component_class,
            node,
            template,
        } => {
            let comp_sf = get_source_file(component_class.node);
            let comp_file_name = comp_sf.as_ref().map_or("", |f| f.file_name());
            let file_name = format!("{comp_file_name} ({} template)", component_class.name);
            build_non_direct_template_diagnostic(
                id,
                &file_name,
                template,
                comp_sf,
                &component_class.name,
                *node,
                span,
                category,
                code,
                message_text,
                related_messages,
                deprecated_info,
            )
        }
        TemplateSourceMapping::External {
            component_class,
            node,
            template,
            template_url,
        } => {
            let comp_sf = get_source_file(component_class.node);
            build_non_direct_template_diagnostic(
                id,
                template_url,
                template,
                comp_sf,
                &component_class.name,
                *node,
                span,
                category,
                code,
                message_text,
                related_messages,
                deprecated_info,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_non_direct_template_diagnostic(
    id: TemplateId,
    file_name: &str,
    template: &str,
    component_sf: Option<P<SourceFile>>,
    component_name: &str,
    mapping_node: P<tsrs_ast::Node>,
    span: &ParseSourceSpan,
    category: NgDiagnosticCategory,
    code: i32,
    message_text: NgDiagnosticMessageText,
    related_messages: Option<&[TemplateRelatedMessage]>,
    deprecated_info: Option<&DeprecatedDiagnosticInfo>,
) -> TemplateDiagnostic {
    let reports_deprecated = deprecated_info.is_some_and(|d| d.reports_deprecated);
    let sf = match get_or_parse_template_source_file(file_name, template) {
        Ok(sf) => sf,
        Err(err) => {
            let mut related_information: Vec<NgRelatedInformation> = Vec::new();
            if let Some(rms) = related_messages {
                for rm in rms {
                    let file = rm.source_file.or(component_sf);
                    related_information.push(NgRelatedInformation {
                        category: NgDiagnosticCategory::Message,
                        code: 0,
                        file,
                        file_name: file.map(|f| f.file_name().to_owned()),
                        start: rm.start,
                        length: rm.end.saturating_sub(rm.start),
                        message_text: rm.text.clone(),
                    });
                }
            }

            let failure_chain = make_diagnostic_chain(
                format!(
                    "Failed to report an error in '{file_name}' at {}:{}",
                    span.start.line + 1,
                    span.start.col + 1
                ),
                Some(vec![make_diagnostic_chain(err, None)]),
            );
            let (start, length) = node_start_and_width(mapping_node, component_sf)
                .map_or((None, None), |(s, w)| (Some(s), Some(w)));
            let diagnostic = NgDiagnostic {
                category,
                code,
                file: component_sf,
                file_name: component_sf.map(|f| f.file_name().to_owned()),
                start,
                length,
                message_text: NgDiagnosticMessageText::Chain(add_diagnostic_chain(
                    message_text,
                    vec![failure_chain],
                )),
                related_information,
                source: "ngtsc",
                reports_unnecessary: false,
                reports_deprecated,
            };

            return TemplateDiagnostic {
                diagnostic,
                source_file: component_sf,
                type_check_id: id,
                span: None,
                error_code: crate::diagnostics::error_code_from_diagnostic_code(code),
            };
        }
    };

    let mut related_information: Vec<NgRelatedInformation> = Vec::new();
    if let Some(rms) = related_messages {
        for rm in rms {
            let (file, rm_file_name) = match rm.source_file {
                Some(f) => (f, f.file_name().to_owned()),
                None => (sf, file_name.to_owned()),
            };
            related_information.push(NgRelatedInformation {
                category: NgDiagnosticCategory::Message,
                code: 0,
                file: Some(file),
                file_name: Some(rm_file_name),
                start: rm.start,
                length: rm.end.saturating_sub(rm.start),
                message_text: rm.text.clone(),
            });
        }
    }

    if let Some(dep) = deprecated_info {
        related_information.extend(dep.related_messages.iter().cloned());
    }

    let type_for_message = match category {
        NgDiagnosticCategory::Warning => "Warning",
        NgDiagnosticCategory::Suggestion => "Suggestion",
        NgDiagnosticCategory::Message => "Message",
        NgDiagnosticCategory::Error => "Error",
    };

    if let Some(comp_sf) = component_sf
        && let Some((start, width)) = node_start_and_width(mapping_node, Some(comp_sf))
    {
        related_information.push(NgRelatedInformation {
            category: NgDiagnosticCategory::Message,
            code: 0,
            file: Some(comp_sf),
            file_name: Some(comp_sf.file_name().to_owned()),
            start,
            length: width,
            message_text: format!(
                "{type_for_message} occurs in the template of component {component_name}."
            ),
        });
    }

    let diagnostic = NgDiagnostic {
        category,
        code,
        file: Some(sf),
        file_name: Some(file_name.to_owned()),
        start: Some(span.start.offset as u32),
        length: Some(span.end.offset.saturating_sub(span.start.offset) as u32),
        message_text,
        related_information,
        source: "ngtsc",
        reports_unnecessary: false,
        reports_deprecated,
    };

    TemplateDiagnostic {
        diagnostic,
        source_file: component_sf,
        type_check_id: id,
        span: Some(span.clone()),
        error_code: crate::diagnostics::error_code_from_diagnostic_code(code),
    }
}

fn is_access_on_this(text: &str, start: usize) -> bool {
    let bytes = text.as_bytes();
    (start >= 5 && &bytes[start - 5..start] == b"this.")
        || (start >= 7 && &bytes[start - 7..start] == b"(this).")
}

/// Determines whether a TypeScript semantic diagnostic from a TCB should be surfaced as a template
/// type-checking diagnostic.
///
/// Filters out synthetic TCB artifacts (`TS6133`, `TS6199`, `TS2695`, `TS7006`, and `TS2341` on
/// `this.<privateProp>` reads).
///
/// Mirrors `shouldReportDiagnostic` in `@angular/compiler-cli/src/ngtsc/typecheck/src/diagnostics.ts`.
pub fn should_report_diagnostic(diagnostic: P<Diagnostic>) -> bool {
    match diagnostic.code() {
        6133 /* '$var' is declared but its value is never read. */
        | 6199 /* All variables are unused. */
        | 2695 /* Left side of comma operator is unused and has no side effects. */
        | 7006 /* Parameter '$event' implicitly has an 'any' type. */
        | 2318 /* Cannot find global type '...' (noLib environments). */ => false,
        2341 /* Property 'X' is private and only accessible within class 'Y'. */ => {
            if let (Some(file), Some(start)) = (diagnostic.file(), diagnostic.pos())
                && is_access_on_this(file.text(), start as usize)
            {
                return false;
            }
            true
        }
        _ => true,
    }
}

/// Translates a `tsrs_ast::Diagnostic` from a `.ngtypecheck.ts` shim or inline TCB back to a
/// [`TemplateDiagnostic`] pointing at the exact [`ParseSourceSpan`] in the component's `.html` or
/// inline `.ts` template.
///
/// Returns `None` if the diagnostic falls outside TCB code, has no span comment, or is marked with
/// `/*D:ignore*/` / `/*ignore*/`.
///
/// Mirrors `translateDiagnostic` in `@angular/compiler-cli/src/ngtsc/typecheck/src/diagnostics.ts`.
pub fn translate_diagnostic(
    diagnostic: P<Diagnostic>,
    resolver: &dyn TypeCheckSourceResolver,
) -> Option<TemplateDiagnostic> {
    let file = diagnostic.file()?;
    let start = diagnostic.pos()?;
    let full_mapping = get_source_mapping(file, start, resolver, true)?;

    let ng_from_ts = NgDiagnostic::from_ts_diagnostic(diagnostic);
    let deprecated_info = ng_from_ts.reports_deprecated.then(|| DeprecatedDiagnosticInfo {
        reports_deprecated: true,
        related_messages: ng_from_ts.related_information.clone(),
    });

    Some(make_template_diagnostic(
        full_mapping.source_location.id,
        &full_mapping.source_mapping,
        &full_mapping.span,
        ng_from_ts.category,
        ng_from_ts.code,
        ng_from_ts.message_text,
        None,
        deprecated_info.as_ref(),
    ))
}

/// Filters and translates a `tsrs_ast::Diagnostic` from a TCB using [`should_report_diagnostic`]
/// followed by [`translate_diagnostic`].
pub fn convert_diagnostic(
    diagnostic: P<Diagnostic>,
    resolver: &dyn TypeCheckSourceResolver,
) -> Option<TemplateDiagnostic> {
    if !should_report_diagnostic(diagnostic) {
        return None;
    }
    translate_diagnostic(diagnostic, resolver)
}

/// Converts template [`ParseError`]s into [`TemplateDiagnostic`]s (`NG5002`).
///
/// Mirrors `getTemplateDiagnostics` in `@angular/compiler-cli/src/ngtsc/typecheck/src/context.ts`.
pub fn get_template_diagnostics(
    parse_errors: &[ParseError],
    template_id: &str,
    source_mapping: &TemplateSourceMapping,
) -> Vec<TemplateDiagnostic> {
    let code = ng_error_code(ErrorCode::TemplateParseError);
    parse_errors
        .iter()
        .map(|error| {
            let mut span = error.span.clone();
            if span.start.offset == span.end.offset
                && span.start.offset < span.start.file.content.len()
            {
                span.end = span.end.move_by(1);
            }
            let category = match error.level {
                ParseErrorLevel::Error => NgDiagnosticCategory::Error,
                ParseErrorLevel::Warning => NgDiagnosticCategory::Warning,
            };
            make_template_diagnostic(
                template_id,
                source_mapping,
                &span,
                category,
                code,
                error.msg.clone(),
                None,
                None,
            )
        })
        .collect()
}
