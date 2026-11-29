//! All 13 Angular Extended Template Diagnostic checks (`crates/ngrs_ngtsc/src/typecheck/extended/checks/`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/` and
//! `ALL_DIAGNOSTIC_FACTORIES` in `@angular/compiler-cli/src/ngtsc/typecheck/extended/index.ts`.

pub mod defer_trigger_misconfiguration;
pub mod interpolated_signal_not_invoked;
pub mod invalid_banana_in_box;
pub mod missing_control_flow_directive;
pub mod missing_ngforof_let;
pub mod missing_structural_directive;
pub mod nullish_coalescing_not_nullable;
pub mod numeric_css_property_requires_unit;
pub mod optional_chain_not_nullable;
pub mod skip_hydration_not_static;
pub mod suffix_not_supported;
pub mod text_attribute_not_binding;
pub mod uninvoked_function_in_event_binding;
pub mod unparenthesized_nullish_coalescing;
pub mod unused_let_declaration;

use super::api::TemplateCheckFactory;

/// Built-in Angular extended template check factories active in Angular `< 21.0.0` (or when
/// explicitly enabled in `angularCompilerOptions.extendedDiagnostics.checks`).
pub static LEGACY_NG20_DIAGNOSTIC_FACTORIES: &[TemplateCheckFactory] = &[
    nullish_coalescing_not_nullable::FACTORY,
    optional_chain_not_nullable::FACTORY,
];

/// All 13 built-in Angular extended template check factories in canonical registration order.
///
/// Mirrors `ALL_DIAGNOSTIC_FACTORIES` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/index.ts`.
pub static ALL_DIAGNOSTIC_FACTORIES: &[TemplateCheckFactory] = &[
    invalid_banana_in_box::FACTORY,
    unparenthesized_nullish_coalescing::FACTORY,
    missing_control_flow_directive::FACTORY,
    missing_structural_directive::FACTORY,
    text_attribute_not_binding::FACTORY,
    missing_ngforof_let::FACTORY,
    suffix_not_supported::FACTORY,
    interpolated_signal_not_invoked::FACTORY,
    uninvoked_function_in_event_binding::FACTORY,
    unused_let_declaration::FACTORY,
    skip_hydration_not_static::FACTORY,
    defer_trigger_misconfiguration::FACTORY,
    numeric_css_property_requires_unit::FACTORY,
];

/// Returns all 13 built-in Angular extended template check factories.
#[inline]
pub const fn all_diagnostic_factories() -> &'static [TemplateCheckFactory] {
    ALL_DIAGNOSTIC_FACTORIES
}
