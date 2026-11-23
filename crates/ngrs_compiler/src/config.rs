//! Port of `@angular/compiler/src/config.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/config.ts`

use crate::core::ViewEncapsulation;

/// Configuration options for the Angular template compiler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompilerConfig {
    pub default_encapsulation: Option<ViewEncapsulation>,
    pub preserve_whitespaces: bool,
    pub strict_injection_parameters: bool,
}

impl Default for CompilerConfig {
    fn default() -> Self {
        Self {
            default_encapsulation: Some(ViewEncapsulation::Emulated),
            preserve_whitespaces: preserve_whitespaces_default(None, false),
            strict_injection_parameters: false,
        }
    }
}

impl CompilerConfig {
    /// Creates a new [`CompilerConfig`] with the given options, falling back to Angular defaults.
    pub fn new(
        default_encapsulation: Option<ViewEncapsulation>,
        preserve_whitespaces: Option<bool>,
        strict_injection_parameters: Option<bool>,
    ) -> Self {
        Self {
            default_encapsulation,
            preserve_whitespaces: preserve_whitespaces_default(preserve_whitespaces, false),
            strict_injection_parameters: strict_injection_parameters.unwrap_or(false),
        }
    }
}

/// Resolves the `preserve_whitespaces` setting from an optional override and default.
pub fn preserve_whitespaces_default(
    preserve_whitespaces_option: Option<bool>,
    default_setting: bool,
) -> bool {
    preserve_whitespaces_option.unwrap_or(default_setting)
}
