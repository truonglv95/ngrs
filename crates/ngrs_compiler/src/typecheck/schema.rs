//! Port of `@angular/compiler/src/typecheck/schema.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/schema.ts`

use crate::core::SchemaMetadata;
use crate::render3::r3_ast::HostElement;
use crate::util::ParseSourceSpan;

/// Checks non-Angular DOM elements, unclaimed properties, and unclaimed events in a template,
/// recording diagnostics when nodes do not conform to the DOM specification.
pub trait DomSchemaChecker {
    /// Checks a non-Angular element and records any diagnostics about it.
    fn check_element(
        &mut self,
        id: &str,
        tag_name: &str,
        source_span_for_diagnostics: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
        host_is_standalone: bool,
    );

    /// Checks a property binding on a template element and records any diagnostics about it.
    fn check_template_element_property(
        &mut self,
        id: &str,
        tag_name: &str,
        name: &str,
        span: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
        host_is_standalone: bool,
    );

    /// Checks an unclaimed event binding on a template element and records any diagnostics about it.
    fn check_template_element_event(
        &mut self,
        id: &str,
        tag_name: &str,
        event_name: &str,
        span: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
        has_component: bool,
    );

    /// Checks a property binding on a host element and records any diagnostics about it.
    fn check_host_element_property(
        &mut self,
        id: &str,
        element: &HostElement,
        name: &str,
        span: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
    );
}

/// No-op [`DomSchemaChecker`] implementation that ignores all schema checks.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopDomSchemaChecker;

impl DomSchemaChecker for NoopDomSchemaChecker {
    fn check_element(
        &mut self,
        _id: &str,
        _tag_name: &str,
        _source_span_for_diagnostics: &ParseSourceSpan,
        _schemas: &[SchemaMetadata],
        _host_is_standalone: bool,
    ) {
    }

    fn check_template_element_property(
        &mut self,
        _id: &str,
        _tag_name: &str,
        _name: &str,
        _span: &ParseSourceSpan,
        _schemas: &[SchemaMetadata],
        _host_is_standalone: bool,
    ) {
    }

    fn check_template_element_event(
        &mut self,
        _id: &str,
        _tag_name: &str,
        _event_name: &str,
        _span: &ParseSourceSpan,
        _schemas: &[SchemaMetadata],
        _has_component: bool,
    ) {
    }

    fn check_host_element_property(
        &mut self,
        _id: &str,
        _element: &HostElement,
        _name: &str,
        _span: &ParseSourceSpan,
        _schemas: &[SchemaMetadata],
    ) {
    }
}
