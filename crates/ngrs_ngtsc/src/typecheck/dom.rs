//! DOM schema validation during template and host-binding type-checking (`DomSchemaCheckerImpl`).
//!
//! Records `NG8001` (`ErrorCode::SchemaInvalidElement`), `NG8002`
//! (`ErrorCode::SchemaInvalidAttribute`), and `NG8030` (`ErrorCode::UnclaimedEventBinding`) with
//! standalone vs `NgModule` hints.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/dom.ts`.

use std::fmt::Write as _;
use std::rc::Rc;

use ngrs_compiler::core::{CUSTOM_ELEMENTS_SCHEMA, NO_ERRORS_SCHEMA, SchemaMetadata};
use ngrs_compiler::render3::r3_ast::HostElement;
use ngrs_compiler::schema::{DomElementSchemaRegistry, ElementSchemaRegistry};
use ngrs_compiler::typecheck::schema::DomSchemaChecker;
use ngrs_compiler::util::ParseSourceSpan;

use crate::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};

use super::api::TemplateDiagnostic;
use super::diagnostics::make_template_diagnostic;
use super::source::TypeCheckSourceResolver;

/// Shared stateless [`DomElementSchemaRegistry`] instance.
pub const REGISTRY: DomElementSchemaRegistry = DomElementSchemaRegistry;

fn is_unclaimed_event_candidate(event_name: &str) -> bool {
    let mut chars = event_name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    let mut has_upper = first.is_ascii_uppercase();
    for ch in chars {
        if !(ch.is_ascii_alphanumeric() || ch == '$' || ch == '_') {
            return false;
        }
        if ch.is_ascii_uppercase() {
            has_upper = true;
        }
    }
    has_upper
}

/// Checks non-Angular DOM elements, unclaimed properties, and unclaimed events against
/// [`DomElementSchemaRegistry`], recording [`TemplateDiagnostic`]s (`NG8001`, `NG8002`, `NG8030`).
///
/// Mirrors `RegistryDomSchemaChecker` in `@angular/compiler-cli/src/ngtsc/typecheck/src/dom.ts`.
pub struct DomSchemaCheckerImpl {
    resolver: Rc<dyn TypeCheckSourceResolver>,
    diagnostics: Vec<TemplateDiagnostic>,
}

/// Alias matching Angular's `RegistryDomSchemaChecker` name.
pub type RegistryDomSchemaChecker = DomSchemaCheckerImpl;

impl DomSchemaCheckerImpl {
    /// Creates a new [`DomSchemaCheckerImpl`] backed by `resolver`.
    pub fn new(resolver: Rc<dyn TypeCheckSourceResolver>) -> Self {
        Self {
            resolver,
            diagnostics: Vec::new(),
        }
    }

    /// Returns all DOM schema diagnostics recorded so far.
    pub fn diagnostics(&self) -> &[TemplateDiagnostic] {
        &self.diagnostics
    }

    /// Consumes the checker and returns all recorded diagnostics.
    pub fn into_diagnostics(self) -> Vec<TemplateDiagnostic> {
        self.diagnostics
    }
}

impl DomSchemaChecker for DomSchemaCheckerImpl {
    fn check_element(
        &mut self,
        id: &str,
        tag_name: &str,
        source_span_for_diagnostics: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
        host_is_standalone: bool,
    ) {
        let name = tag_name.strip_prefix(":xhtml:").unwrap_or(tag_name);

        if !REGISTRY.has_element(name, schemas) {
            let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
                return;
            };

            let schemas_label = if host_is_standalone {
                "'@Component.schemas'"
            } else {
                "'@NgModule.schemas'"
            };
            let import_hint = if host_is_standalone {
                "included in the '@Component.imports' of this component"
            } else {
                "part of this module"
            };
            let mut error_msg = format!(
                "'{name}' is not a known element:\n\
                 1. If '{name}' is an Angular component, then verify that it is {import_hint}.\n"
            );
            if name.contains('-') {
                let _ = write!(
                    error_msg,
                    "2. If '{name}' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the {schemas_label} of this component to suppress this message."
                );
            } else {
                let _ = write!(
                    error_msg,
                    "2. To allow any element add 'NO_ERRORS_SCHEMA' to the {schemas_label} of this component."
                );
            }

            let diag = make_template_diagnostic(
                id,
                &mapping,
                source_span_for_diagnostics,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::SchemaInvalidElement),
                error_msg,
                None,
                None,
            );
            self.diagnostics.push(diag);
        }
    }

    fn check_template_element_property(
        &mut self,
        id: &str,
        tag_name: &str,
        name: &str,
        span: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
        host_is_standalone: bool,
    ) {
        let report = REGISTRY.validate_property(name);
        if report.error {
            let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
                return;
            };
            let diag = make_template_diagnostic(
                id,
                &mapping,
                span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::SchemaInvalidAttribute),
                report.msg.unwrap_or_default(),
                None,
                None,
            );
            self.diagnostics.push(diag);
            return;
        }

        if !REGISTRY.has_property(tag_name, name, schemas) {
            let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
                return;
            };

            let decorator = if host_is_standalone {
                "@Component"
            } else {
                "@NgModule"
            };
            let schemas_label = format!("'{decorator}.schemas'");
            let local_tag_name = if let Some(after_first_colon) = tag_name.strip_prefix(':') {
                match after_first_colon.find(':') {
                    Some(idx) => &after_first_colon[idx + 1..],
                    None => tag_name,
                }
            } else {
                tag_name
            };

            let mut error_msg =
                format!("Can't bind to '{name}' since it isn't a known property of '{local_tag_name}'.");
            if local_tag_name.starts_with("ng-") {
                let _ = write!(
                    error_msg,
                    "\n1. If '{name}' is an Angular directive, then add 'CommonModule' to the '{decorator}.imports' of this component.\
                     \n2. To allow any property add 'NO_ERRORS_SCHEMA' to the {schemas_label} of this component."
                );
            } else if local_tag_name.contains('-') {
                let import_hint = if host_is_standalone {
                    "included in the '@Component.imports' of this component"
                } else {
                    "part of this module"
                };
                let _ = write!(
                    error_msg,
                    "\n1. If '{local_tag_name}' is an Angular component and it has '{name}' input, then verify that it is {import_hint}.\
                     \n2. If '{local_tag_name}' is a Web Component then add 'CUSTOM_ELEMENTS_SCHEMA' to the {schemas_label} of this component to suppress this message.\
                     \n3. To allow any property add 'NO_ERRORS_SCHEMA' to the {schemas_label} of this component."
                );
            }

            let diag = make_template_diagnostic(
                id,
                &mapping,
                span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::SchemaInvalidAttribute),
                error_msg,
                None,
                None,
            );
            self.diagnostics.push(diag);
        }
    }

    fn check_template_element_event(
        &mut self,
        id: &str,
        tag_name: &str,
        event_name: &str,
        span: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
        has_component: bool,
    ) {
        if !is_unclaimed_event_candidate(event_name) {
            return;
        }

        if REGISTRY.is_known_event_of_any_element(event_name) {
            return;
        }

        if schemas.iter().any(|schema| {
            schema.name == NO_ERRORS_SCHEMA.name
                || (schema.name == CUSTOM_ELEMENTS_SCHEMA.name && !has_component)
        }) {
            return;
        }

        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };

        let error_msg = format!(
            "Event '{event_name}' is not emitted by any directive applied to '{tag_name}' and it isn't a known native DOM event.\
             \n1. If '{event_name}' is an output of a directive, make sure the directive is applied to the element and check the output's name for typos.\
             \n2. If you're listening to a custom event dispatched by a descendant element, dash-separated event names (e.g. 'my-event') are exempt from this check.\
             \n3. To disable this check entirely, set 'strictUnclaimedEventNames' to false or remove it from the compiler options."
        );

        let diag = make_template_diagnostic(
            id,
            &mapping,
            span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::UnclaimedEventBinding),
            error_msg,
            None,
            None,
        );
        self.diagnostics.push(diag);
    }

    fn check_host_element_property(
        &mut self,
        id: &str,
        element: &HostElement,
        name: &str,
        span: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
    ) {
        let report = REGISTRY.validate_property(name);
        if report.error {
            let Some(mapping) = self.resolver.get_host_bindings_mapping(id) else {
                return;
            };
            let diag = make_template_diagnostic(
                id,
                &mapping,
                span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::SchemaInvalidAttribute),
                report.msg.unwrap_or_default(),
                None,
                None,
            );
            self.diagnostics.push(diag);
            return;
        }

        for tag_name in &element.tag_names {
            if REGISTRY.has_property(tag_name, name, schemas) {
                continue;
            }

            let Some(mapping) = self.resolver.get_host_bindings_mapping(id) else {
                return;
            };
            let error_message =
                format!("Can't bind to '{name}' since it isn't a known property of '{tag_name}'.");
            let diag = make_template_diagnostic(
                id,
                &mapping,
                span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::SchemaInvalidAttribute),
                error_message,
                None,
                None,
            );
            self.diagnostics.push(diag);
            break;
        }
    }
}
