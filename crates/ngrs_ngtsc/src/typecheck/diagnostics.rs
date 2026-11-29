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
        let parsed = {
            let _arena_guard = tsrs_core::arena::enter_thread_arena();
            parse_source_file(
                SourceFileParseOptions {
                    file_name: sf_file_name.clone(),
                    path: Path::new(&sf_file_name),
                    ..Default::default()
                },
                template,
                ScriptKind::JSX,
            )
        };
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

    let mut ng_from_ts = NgDiagnostic::from_ts_diagnostic(diagnostic);
    restore_call_argument_elaboration_chain(file, start, diagnostic.len().unwrap_or(0), &mut ng_from_ts);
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

/// Validates `angularCompilerOptions` compatibility with `strictTemplates` and
/// `extendedDiagnostics`, producing 1:1 Angular configuration diagnostics (`NG4003`, `NG4004`,
/// `NG4005`).
///
/// Mirrors `verifyCompatibleTypeCheckOptions` in
/// `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
pub fn verify_compatible_type_check_options_json(
    raw_ng_opts: &serde_json::Map<String, serde_json::Value>,
) -> Vec<NgDiagnostic> {
    const ALLOWED_CATEGORIES: &[&str] = &["warning", "error", "suppress"];

    let mut diagnostics = Vec::new();
    let Some(ext_val) = raw_ng_opts.get("extendedDiagnostics") else {
        return diagnostics;
    };
    let Some(ext_obj) = ext_val.as_object() else {
        return diagnostics;
    };

    if raw_ng_opts.get("strictTemplates").and_then(serde_json::Value::as_bool) == Some(false) {
        let msg = [
            "Angular compiler option \"extendedDiagnostics\" is configured, however \"strictTemplates\" is disabled.",
            "",
            "Using \"extendedDiagnostics\" requires that \"strictTemplates\" is also enabled.",
            "",
            "One of the following actions is required:",
            "1. Remove \"strictTemplates: false\" to enable it.",
            "2. Remove \"extendedDiagnostics\" configuration to disable them.",
        ]
        .join("\n");
        diagnostics.push(make_typecheck_config_diagnostic(
            ErrorCode::ConfigExtendedDiagnosticsImpliesStrictTemplates,
            msg,
        ));
    }

    if let Some(default_cat) = ext_obj
        .get("defaultCategory")
        .and_then(serde_json::Value::as_str)
        && !default_cat.is_empty()
        && !ALLOWED_CATEGORIES.contains(&default_cat)
    {
        let msg = format!(
            "Angular compiler option \"extendedDiagnostics.defaultCategory\" has an unknown diagnostic category: \"{default_cat}\".\n\nAllowed diagnostic categories are:\n{}",
            ALLOWED_CATEGORIES.join("\n")
        );
        diagnostics.push(make_typecheck_config_diagnostic(
            ErrorCode::ConfigExtendedDiagnosticsUnknownCategoryLabel,
            msg,
        ));
    }

    if let Some(checks_obj) = ext_obj.get("checks").and_then(serde_json::Value::as_object) {
        let supported_names: Vec<&str> = super::extended::SUPPORTED_DIAGNOSTIC_NAMES
            .iter()
            .copied()
            .map(crate::diagnostics::ExtendedTemplateDiagnosticName::as_str)
            .collect();

        for (check_name, cat_val) in checks_obj {
            if !supported_names.contains(&check_name.as_str()) {
                let msg = format!(
                    "Angular compiler option \"extendedDiagnostics.checks\" has an unknown check: \"{check_name}\".\n\nAllowed check names are:\n{}",
                    supported_names.join("\n")
                );
                diagnostics.push(make_typecheck_config_diagnostic(
                    ErrorCode::ConfigExtendedDiagnosticsUnknownCheck,
                    msg,
                ));
            }

            let cat_str = cat_val.as_str().unwrap_or_default();
            if !ALLOWED_CATEGORIES.contains(&cat_str) {
                let msg = format!(
                    "Angular compiler option \"extendedDiagnostics.checks['{check_name}']\" has an unknown diagnostic category: \"{cat_str}\".\n\nAllowed diagnostic categories are:\n{}",
                    ALLOWED_CATEGORIES.join("\n")
                );
                diagnostics.push(make_typecheck_config_diagnostic(
                    ErrorCode::ConfigExtendedDiagnosticsUnknownCategoryLabel,
                    msg,
                ));
            }
        }
    }

    diagnostics
}

fn make_typecheck_config_diagnostic(code: ErrorCode, message: String) -> NgDiagnostic {
    NgDiagnostic {
        category: NgDiagnosticCategory::Error,
        code: ng_error_code(code),
        file: None,
        file_name: None,
        start: None,
        length: None,
        message_text: NgDiagnosticMessageText::Flat(message),
        related_information: Vec::new(),
        source: "ngtsc",
        reports_unnecessary: false,
        reports_deprecated: false,
    }
}

/// TypeScript 7 (`tsrs_checker`) elides the outer `TS2345` (`Argument of type '{0}' is not
/// assignable to parameter of type '{1}'.`) wrapper when the inner elaboration is `TS2739`,
/// `TS2740`, or `TS2741` (`Type '{0}' is missing ... from type '{1}'` / `Property '{0}' is missing
/// in type '{1}' but required in type '{2}'.`). TypeScript 5.x (used by Angular) preserves `TS2345`
/// as the head of a `DiagnosticMessageChain` whenever the error node is a call argument.
fn restore_call_argument_elaboration_chain(
    file: P<SourceFile>,
    start: u32,
    len: u32,
    diag: &mut NgDiagnostic,
) {
    if !matches!(diag.code, 2739..=2741) {
        return;
    }
    if !is_direct_call_argument_at_span(file.as_node(), start, start.saturating_add(len)) {
        return;
    }

    let head_msg = match &diag.message_text {
        NgDiagnosticMessageText::Flat(s) => s.as_str(),
        NgDiagnosticMessageText::Chain(c) => c.message_text.as_str(),
    };
    let Some((src_ty, dst_ty)) = extract_missing_props_source_and_target(diag.code, head_msg)
    else {
        return;
    };

    let outer_text =
        format!("Argument of type '{src_ty}' is not assignable to parameter of type '{dst_ty}'.");
    let inner_chain = match std::mem::replace(
        &mut diag.message_text,
        NgDiagnosticMessageText::Flat(String::new()),
    ) {
        NgDiagnosticMessageText::Flat(text) => crate::diagnostics::NgDiagnosticMessageChain {
            message_text: text,
            category: diag.category,
            code: diag.code,
            next: Vec::new(),
        },
        NgDiagnosticMessageText::Chain(chain) => chain,
    };

    diag.code = 2345;
    diag.message_text = NgDiagnosticMessageText::Chain(crate::diagnostics::NgDiagnosticMessageChain {
        message_text: outer_text,
        category: diag.category,
        code: 2345,
        next: vec![inner_chain],
    });
}

fn extract_missing_props_source_and_target(code: i32, msg: &str) -> Option<(String, String)> {
    if matches!(code, 2739 | 2740) {
        let rest = msg.strip_prefix("Type '")?;
        let (src, after_src) = rest.split_once("' is missing the following properties from type '")?;
        let (dst, _) = after_src.split_once("':")?;
        Some((src.to_owned(), dst.to_owned()))
    } else if code == 2741 {
        let (_, after_prop) = msg.split_once("' is missing in type '")?;
        let (src, after_src) = after_prop.split_once("' but required in type '")?;
        let dst = after_src.strip_suffix("'.").unwrap_or(after_src);
        Some((src.to_owned(), dst.to_owned()))
    } else {
        None
    }
}

fn is_direct_call_argument_at_span(root: P<tsrs_ast::Node>, start: u32, end: u32) -> bool {
    let mut found = false;
    visit_for_call_arg(root, start, end, &mut found);
    found
}

fn visit_for_call_arg(node: P<tsrs_ast::Node>, start: u32, end: u32, found: &mut bool) {
    if *found {
        return;
    }
    if tsrs_ast::is_call_expression(node) {
        let ce = node.as_call_expression();
        for &arg in ce.arguments().nodes() {
            let mut cur = arg;
            loop {
                if node_matches_trimmed_span(cur, start, end) {
                    *found = true;
                    return;
                }
                if tsrs_ast::is_parenthesized_expression(cur) {
                    cur = cur.as_parenthesized_expression().expression();
                } else {
                    break;
                }
            }
        }
    }
    node.for_each_child(&mut |child| {
        visit_for_call_arg(child, start, end, found);
        *found
    });
}

fn node_matches_trimmed_span(node: P<tsrs_ast::Node>, start: u32, end: u32) -> bool {
    let (Some(raw_pos), Some(raw_end)) = (node.pos().source_offset(), node.end().source_offset())
    else {
        return false;
    };
    let trimmed = trim_leading_ws_in_sf(node, raw_pos);
    trimmed == start && raw_end == end
}

fn trim_leading_ws_in_sf(node: P<tsrs_ast::Node>, raw_pos: u32) -> u32 {
    let Some(sf) = get_source_file(node) else {
        return raw_pos;
    };
    let bytes = sf.text().as_bytes();
    let mut p = raw_pos as usize;
    while p < bytes.len() {
        if bytes[p].is_ascii_whitespace() {
            p += 1;
        } else if p + 1 < bytes.len() && bytes[p] == b'/' && bytes[p + 1] == b'*' {
            p += 2;
            while p + 1 < bytes.len() && !(bytes[p] == b'*' && bytes[p + 1] == b'/') {
                p += 1;
            }
            if p + 1 < bytes.len() {
                p += 2;
            } else {
                p = bytes.len();
            }
        } else {
            break;
        }
    }
    p as u32
}
