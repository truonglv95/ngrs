//! 1:1 Conformance test suite for `@angular/compiler/test/shadow_css/*_spec.ts`

#[path = "conformance_shadow_css/utils.rs"]
pub mod utils;

#[path = "conformance_shadow_css/at_rules_spec.rs"]
mod at_rules_spec;
#[path = "conformance_shadow_css/host_and_host_context_spec.rs"]
mod host_and_host_context_spec;
#[path = "conformance_shadow_css/keyframes_spec.rs"]
mod keyframes_spec;
#[path = "conformance_shadow_css/nesting_spec.rs"]
mod nesting_spec;
#[path = "conformance_shadow_css/ng_deep_spec.rs"]
mod ng_deep_spec;
#[path = "conformance_shadow_css/process_rules_spec.rs"]
mod process_rules_spec;
#[path = "conformance_shadow_css/repeat_groups_spec.rs"]
mod repeat_groups_spec;
#[path = "conformance_shadow_css/shadow_css_spec.rs"]
mod shadow_css_spec;
