//! Linker configuration options (`LinkerOptions`, `PartialLinkerOptions`,
//! `DEFAULT_LINKER_OPTIONS`, `UnknownDeclarationVersionHandling`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/linker_options.ts`.

use serde::{Deserialize, Serialize};

/// Strategy when a partial declaration's `minVersion` does not match any supported partial-linker
/// version range.
///
/// Mirrors `LinkerOptions['unknownDeclarationVersionHandling']` in
/// `@angular/compiler-cli/linker/src/file_linker/linker_options.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnknownDeclarationVersionHandling {
    /// Silently process the declaration using the most recent partial-linker.
    Ignore,
    /// Log a warning and attempt to process the declaration using the most recent partial-linker.
    Warn,
    /// Treat the version mismatch as an error (default).
    #[default]
    Error,
}

impl UnknownDeclarationVersionHandling {
    /// Returns `"ignore"`, `"warn"`, or `"error"`.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ignore => "ignore",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

/// Options configuring Ivy Linker behavior.
///
/// Mirrors `LinkerOptions` in `@angular/compiler-cli/linker/src/file_linker/linker_options.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkerOptions {
    /// Whether to use source-mapping to compute the original source for external templates
    /// (default: `true`).
    pub source_mapping: bool,
    /// Whether to emit additional `NgModule` scope metadata (`declarations`, `imports`, `exports`)
    /// required by downstream JIT compilation (default: `false`).
    pub linker_jit_mode: bool,
    /// How to handle a partial declaration whose `minVersion` exceeds all supported linker
    /// versions (default: [`UnknownDeclarationVersionHandling::Error`]).
    pub unknown_declaration_version_handling: UnknownDeclarationVersionHandling,
    /// Whether to inject Angular 22+ `%NS%` CSS variable namespace placeholders (default: `false`).
    #[serde(default)]
    pub enable_css_var_namespacing: bool,
    /// Whether to emit Angular 20.1+ DOM-only instructions (`ɵɵdomElementStart`, etc.) for
    /// standalone components without directive dependencies (default: `true`).
    #[serde(default = "default_true")]
    pub enable_dom_only: bool,
}

const fn default_true() -> bool {
    true
}

/// Default linker options (`source_mapping: true`, `linker_jit_mode: false`,
/// `unknown_declaration_version_handling: Error`, `enable_css_var_namespacing: false`).
///
/// Mirrors `DEFAULT_LINKER_OPTIONS` in
/// `@angular/compiler-cli/linker/src/file_linker/linker_options.ts`.
pub const DEFAULT_LINKER_OPTIONS: LinkerOptions = LinkerOptions {
    source_mapping: true,
    linker_jit_mode: false,
    unknown_declaration_version_handling: UnknownDeclarationVersionHandling::Error,
    enable_css_var_namespacing: false,
    enable_dom_only: true,
};

impl Default for LinkerOptions {
    fn default() -> Self {
        DEFAULT_LINKER_OPTIONS
    }
}

/// Optional overrides corresponding to TypeScript's `Partial<LinkerOptions>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialLinkerOptions {
    pub source_mapping: Option<bool>,
    pub linker_jit_mode: Option<bool>,
    pub unknown_declaration_version_handling: Option<UnknownDeclarationVersionHandling>,
    #[serde(default)]
    pub enable_css_var_namespacing: Option<bool>,
    #[serde(default)]
    pub enable_dom_only: Option<bool>,
}

impl PartialLinkerOptions {
    /// Resolves this [`PartialLinkerOptions`] against [`DEFAULT_LINKER_OPTIONS`].
    #[inline]
    pub fn resolve(self) -> LinkerOptions {
        LinkerOptions {
            source_mapping: self
                .source_mapping
                .unwrap_or(DEFAULT_LINKER_OPTIONS.source_mapping),
            linker_jit_mode: self
                .linker_jit_mode
                .unwrap_or(DEFAULT_LINKER_OPTIONS.linker_jit_mode),
            unknown_declaration_version_handling: self
                .unknown_declaration_version_handling
                .unwrap_or(DEFAULT_LINKER_OPTIONS.unknown_declaration_version_handling),
            enable_css_var_namespacing: self
                .enable_css_var_namespacing
                .unwrap_or(DEFAULT_LINKER_OPTIONS.enable_css_var_namespacing),
            enable_dom_only: self
                .enable_dom_only
                .unwrap_or(DEFAULT_LINKER_OPTIONS.enable_dom_only),
        }
    }
}

impl From<LinkerOptions> for PartialLinkerOptions {
    fn from(opts: LinkerOptions) -> Self {
        Self {
            source_mapping: Some(opts.source_mapping),
            linker_jit_mode: Some(opts.linker_jit_mode),
            unknown_declaration_version_handling: Some(opts.unknown_declaration_version_handling),
            enable_css_var_namespacing: Some(opts.enable_css_var_namespacing),
            enable_dom_only: Some(opts.enable_dom_only),
        }
    }
}
