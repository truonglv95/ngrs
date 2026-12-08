//! Angular compiler options (`NgCompilerOptions`, `ExtendedDiagnosticsConfig`,
//! `DiagnosticCategoryLabel`, and `I18nDuplicateTranslation`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/core/api/src/public_options.ts` and
//! `@angular/compiler-cli/src/ngtsc/core/api/src/options.ts`.

use indexmap::IndexMap;
use ngrs_compiler::typecheck::api::{TcbDiagnosticBehavior, TypeCheckingConfig};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
};

use crate::cycles::CycleHandlingStrategy;
use crate::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnostic, NgDiagnosticCategory,
    NgDiagnosticMessageText, ng_error_code,
};
use crate::transform::CompilationMode;

/// Severity label for configurable Angular template/extended diagnostics (`warning` | `error` | `suppress`).
///
/// Mirrors `DiagnosticCategoryLabel` in
/// `@angular/compiler-cli/src/ngtsc/core/api/src/public_options.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DiagnosticCategoryLabel {
    #[default]
    Warning,
    Error,
    Suppress,
}

impl DiagnosticCategoryLabel {
    /// Parses `"warning"`, `"error"`, or `"suppress"`.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "warning" => Some(Self::Warning),
            "error" => Some(Self::Error),
            "suppress" => Some(Self::Suppress),
            _ => None,
        }
    }

    /// Converts this label into [`TcbDiagnosticBehavior`].
    #[inline]
    pub const fn to_tcb_behavior(self) -> TcbDiagnosticBehavior {
        match self {
            Self::Warning => TcbDiagnosticBehavior::Warning,
            Self::Error => TcbDiagnosticBehavior::Error,
            Self::Suppress => TcbDiagnosticBehavior::Suppress,
        }
    }

    /// Converts this label into an [`NgDiagnosticCategory`], or `None` when suppressed.
    #[inline]
    pub const fn to_diagnostic_category(self) -> Option<NgDiagnosticCategory> {
        match self {
            Self::Warning => Some(NgDiagnosticCategory::Warning),
            Self::Error => Some(NgDiagnosticCategory::Error),
            Self::Suppress => None,
        }
    }
}

/// Per-check overrides inside [`ExtendedDiagnosticsConfig`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtendedDiagnosticsChecks {
    pub invalid_banana_in_box: Option<DiagnosticCategoryLabel>,
    pub nullish_coalescing_not_nullable: Option<DiagnosticCategoryLabel>,
    pub optional_chain_not_nullable: Option<DiagnosticCategoryLabel>,
    pub missing_control_flow_directive: Option<DiagnosticCategoryLabel>,
    pub missing_structural_directive: Option<DiagnosticCategoryLabel>,
    pub missing_ng_for_of_let: Option<DiagnosticCategoryLabel>,
    pub text_attribute_not_binding: Option<DiagnosticCategoryLabel>,
    pub suffix_not_supported: Option<DiagnosticCategoryLabel>,
    pub interpolated_signal_not_invoked: Option<DiagnosticCategoryLabel>,
    pub uninvoked_function_in_event_binding: Option<DiagnosticCategoryLabel>,
    pub unused_let_declaration: Option<DiagnosticCategoryLabel>,
    pub skip_hydration_not_static: Option<DiagnosticCategoryLabel>,
    pub uninvoked_track_function: Option<DiagnosticCategoryLabel>,
    pub unused_standalone_imports: Option<DiagnosticCategoryLabel>,
    pub control_flow_preventing_content_projection: Option<DiagnosticCategoryLabel>,
    pub unparenthesized_nullish_coalescing: Option<DiagnosticCategoryLabel>,
    pub uninvoked_function_in_text_interpolation: Option<DiagnosticCategoryLabel>,
    pub defer_trigger_misconfiguration: Option<DiagnosticCategoryLabel>,
    pub numeric_css_property_requires_unit: Option<DiagnosticCategoryLabel>,
    pub extra: IndexMap<String, DiagnosticCategoryLabel>,
}

/// Configuration for Angular extended diagnostics (`angularCompilerOptions.extendedDiagnostics`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtendedDiagnosticsConfig {
    pub default_category: DiagnosticCategoryLabel,
    pub checks: ExtendedDiagnosticsChecks,
}

impl ExtendedDiagnosticsConfig {
    /// Resolves the effective [`DiagnosticCategoryLabel`] for a specific
    /// [`ExtendedTemplateDiagnosticName`], checking typed fields first, then `checks.extra` by
    /// camelCase name, and falling back to `self.default_category`.
    pub fn get_check_category(
        &self,
        name: ExtendedTemplateDiagnosticName,
    ) -> DiagnosticCategoryLabel {
        let typed = match name {
            ExtendedTemplateDiagnosticName::InvalidBananaInBox => {
                self.checks.invalid_banana_in_box
            }
            ExtendedTemplateDiagnosticName::NullishCoalescingNotNullable => {
                self.checks.nullish_coalescing_not_nullable
            }
            ExtendedTemplateDiagnosticName::OptionalChainNotNullable => {
                self.checks.optional_chain_not_nullable
            }
            ExtendedTemplateDiagnosticName::MissingControlFlowDirective => {
                self.checks.missing_control_flow_directive
            }
            ExtendedTemplateDiagnosticName::MissingStructuralDirective => {
                self.checks.missing_structural_directive
            }
            ExtendedTemplateDiagnosticName::TextAttributeNotBinding => {
                self.checks.text_attribute_not_binding
            }
            ExtendedTemplateDiagnosticName::UninvokedFunctionInEventBinding => {
                self.checks.uninvoked_function_in_event_binding
            }
            ExtendedTemplateDiagnosticName::MissingNgForOfLet => {
                self.checks.missing_ng_for_of_let
            }
            ExtendedTemplateDiagnosticName::SuffixNotSupported => {
                self.checks.suffix_not_supported
            }
            ExtendedTemplateDiagnosticName::SkipHydrationNotStatic => {
                self.checks.skip_hydration_not_static
            }
            ExtendedTemplateDiagnosticName::InterpolatedSignalNotInvoked => {
                self.checks.interpolated_signal_not_invoked
            }
            ExtendedTemplateDiagnosticName::ControlFlowPreventingContentProjection => {
                self.checks.control_flow_preventing_content_projection
            }
            ExtendedTemplateDiagnosticName::UnusedLetDeclaration => {
                self.checks.unused_let_declaration
            }
            ExtendedTemplateDiagnosticName::UninvokedTrackFunction => {
                self.checks.uninvoked_track_function
            }
            ExtendedTemplateDiagnosticName::UnusedStandaloneImports => {
                self.checks.unused_standalone_imports
            }
            ExtendedTemplateDiagnosticName::UnparenthesizedNullishCoalescing => {
                self.checks.unparenthesized_nullish_coalescing
            }
            ExtendedTemplateDiagnosticName::UninvokedFunctionInTextInterpolation => {
                self.checks.uninvoked_function_in_text_interpolation
            }
            ExtendedTemplateDiagnosticName::DeferTriggerMisconfiguration => {
                self.checks.defer_trigger_misconfiguration
            }
            ExtendedTemplateDiagnosticName::NumericCssPropertyRequiresUnit => {
                self.checks.numeric_css_property_requires_unit
            }
        };

        typed
            .or_else(|| self.checks.extra.get(name.as_str()).copied())
            .unwrap_or(self.default_category)
    }

    /// Resolves the effective [`DiagnosticCategoryLabel`] for `unusedStandaloneImports`.
    pub fn unused_standalone_imports_category(&self) -> DiagnosticCategoryLabel {
        self.get_check_category(ExtendedTemplateDiagnosticName::UnusedStandaloneImports)
    }

    /// Resolves the effective [`DiagnosticCategoryLabel`] for
    /// `controlFlowPreventingContentProjection`.
    pub fn control_flow_projection_category(&self) -> DiagnosticCategoryLabel {
        self.get_check_category(
            ExtendedTemplateDiagnosticName::ControlFlowPreventingContentProjection,
        )
    }
}

/// Action taken when i18n translations are missing or duplicated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum I18nTranslationAction {
    Error,
    #[default]
    Warning,
    Ignore,
}

/// Complete set of TypeScript + Angular (`angularCompilerOptions`) compiler options consumed by
/// [`NgCompiler`](super::NgCompiler) and [`NgCompilerHost`](super::NgCompilerHost).
///
/// Mirrors `NgCompilerOptions` in
/// `@angular/compiler-cli/src/ngtsc/core/api/src/options.ts`.
#[derive(Debug, Clone)]
pub struct NgCompilerOptions {
    /// Underlying TypeScript compiler options (`target`, `module`, `declaration`, `outDir`, etc.).
    pub ts_options: P<CompilerOptions>,

    // ---- Compilation & TargetOptions ----
    pub compilation_mode: CompilationMode,
    pub annotations_as: Option<String>,
    pub annotate_for_closure_compiler: bool,
    pub flat_module_out_file: Option<String>,
    pub flat_module_id: Option<String>,
    pub flat_module_private_symbol_prefix: Option<String>,
    pub generate_deep_reexports: bool,
    pub generate_extra_imports_in_local_mode: bool,
    pub only_publish_public_typings_for_ng_modules: bool,
    pub support_test_bed: bool,
    pub support_jit_mode: bool,
    pub enable_hmr: bool,
    pub compile_non_exported_classes: bool,
    pub cycle_handling_strategy: Option<CycleHandlingStrategy>,
    pub use_host_for_import_generation: bool,
    pub use_host_for_import_and_alias_generation: bool,

    // ---- Strictness & Template / TypeChecking Options ----
    pub strict_templates: bool,
    pub strict_templates_explicit: Option<bool>,
    pub full_template_type_check: bool,
    pub strict_injection_parameters: bool,
    pub strict_standalone: bool,
    pub strict_null_input_types: Option<bool>,
    pub strict_attribute_types: Option<bool>,
    pub strict_safe_navigation_types: Option<bool>,
    pub strict_dom_local_ref_types: Option<bool>,
    pub strict_output_event_types: Option<bool>,
    pub strict_dom_event_types: Option<bool>,
    pub strict_context_generics: Option<bool>,
    pub strict_literal_types: Option<bool>,
    pub strict_input_types: Option<bool>,
    pub strict_input_access_modifiers: bool,
    pub type_check_host_bindings: Option<bool>,
    pub preserve_whitespaces: bool,
    pub enable_block_syntax: bool,
    pub enable_let_syntax: bool,
    pub implicit_standalone_value: Option<bool>,
    pub forbid_orphan_rendering: bool,
    pub external_runtime_styles: bool,
    pub strip_styles: bool,
    pub legacy_optional_chaining: bool,
    pub enable_css_var_namespacing: Option<bool>,
    pub enable_template_source_locations: bool,
    pub enable_template_type_checker: bool,
    pub experimental_allow_emit_declaration_only: bool,

    // ---- i18n Options ----
    pub enable_i18n_legacy_message_id_format: bool,
    pub i18n_use_external_ids: bool,
    pub i18n_in_locale: Option<String>,
    pub i18n_in_format: Option<String>,
    pub i18n_in_file: Option<String>,
    pub i18n_in_missing_dependencies: Option<I18nTranslationAction>,
    pub i18n_out_locale: Option<String>,
    pub i18n_out_format: Option<String>,
    pub i18n_out_file: Option<String>,
    pub i18n_normalize_line_endings_in_icus: bool,
    pub i18n_preserve_significant_whitespace: bool,

    // ---- Diagnostics, Core & Tracing ----
    pub extended_diagnostics: Option<ExtendedDiagnosticsConfig>,
    pub disable_type_script_version_check: bool,
    pub trace_performance: Option<String>,
    pub angular_core_version: Option<String>,
    pub debug: Option<bool>,
    pub skip_metadata_emit: bool,
    pub skip_template_codegen: bool,
    /// Optional workspace root directory (matching `@angular/build`'s `workspaceRoot` /
    /// `host.getCurrentDirectory()`) used to resolve project-relative HMR IDs and debug info paths
    /// across monorepo apps, shared libraries (`libs/*`), and sub-tsconfigs (e.g. `.storybook`).
    pub workspace_root: Option<String>,
    /// Internal override when compiling `@angular/core` itself.
    pub is_core: Option<bool>,
    /// Internal testing flag allowing poisoned metadata to be used during resolution.
    pub use_poisoned_data: bool,
}

impl Default for NgCompilerOptions {
    fn default() -> Self {
        let ts_options = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            ..CompilerOptions::default()
        });
        Self::with_ts_options(ts_options)
    }
}

impl NgCompilerOptions {
    /// Creates [`NgCompilerOptions`] with sensible modern Angular defaults wrapped around
    /// `ts_options`.
    pub fn with_ts_options(ts_options: P<CompilerOptions>) -> Self {
        Self {
            ts_options,
            compilation_mode: CompilationMode::Full,
            annotations_as: None,
            annotate_for_closure_compiler: false,
            flat_module_out_file: None,
            flat_module_id: None,
            flat_module_private_symbol_prefix: None,
            generate_deep_reexports: false,
            generate_extra_imports_in_local_mode: false,
            only_publish_public_typings_for_ng_modules: false,
            support_test_bed: true,
            support_jit_mode: true,
            enable_hmr: false,
            compile_non_exported_classes: true,
            cycle_handling_strategy: None,
            use_host_for_import_generation: false,
            use_host_for_import_and_alias_generation: false,
            strict_templates: false,
            strict_templates_explicit: None,
            full_template_type_check: false,
            strict_injection_parameters: false,
            strict_standalone: false,
            strict_null_input_types: None,
            strict_attribute_types: None,
            strict_safe_navigation_types: None,
            strict_dom_local_ref_types: None,
            strict_output_event_types: None,
            strict_dom_event_types: None,
            strict_context_generics: None,
            strict_literal_types: None,
            strict_input_types: None,
            strict_input_access_modifiers: false,
            type_check_host_bindings: None,
            preserve_whitespaces: false,
            enable_block_syntax: true,
            enable_let_syntax: true,
            implicit_standalone_value: None,
            forbid_orphan_rendering: false,
            external_runtime_styles: false,
            strip_styles: false,
            legacy_optional_chaining: false,
            enable_css_var_namespacing: None,
            enable_template_source_locations: false,
            enable_template_type_checker: false,
            experimental_allow_emit_declaration_only: false,
            enable_i18n_legacy_message_id_format: true,
            i18n_use_external_ids: true,
            i18n_in_locale: None,
            i18n_in_format: None,
            i18n_in_file: None,
            i18n_in_missing_dependencies: None,
            i18n_out_locale: None,
            i18n_out_format: None,
            i18n_out_file: None,
            i18n_normalize_line_endings_in_icus: false,
            i18n_preserve_significant_whitespace: true,
            extended_diagnostics: None,
            disable_type_script_version_check: false,
            trace_performance: None,
            angular_core_version: None,
            debug: None,
            skip_metadata_emit: false,
            skip_template_codegen: false,
            workspace_root: None,
            is_core: None,
            use_poisoned_data: false,
        }
    }

    /// Enables Angular strict mode (`strictTemplates`, `strictInjectionParameters`, and
    /// `strictInputAccessModifiers`).
    pub fn strict() -> Self {
        Self {
            strict_templates: true,
            strict_injection_parameters: true,
            strict_input_access_modifiers: true,
            ..Self::default()
        }
    }

    /// Computes [`TypeCheckingConfig`] from `self` and `self.ts_options`.
    ///
    /// Mirrors `determineTypeCheckingConfig` in
    /// `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
    pub fn to_type_checking_config(&self) -> TypeCheckingConfig {
        let strict_templates = self.strict_templates;
        let strict_null_checks = self.ts_options.strict_null_checks.is_true()
            || (self.ts_options.strict_null_checks.is_unknown() && self.ts_options.strict.is_true());

        let check_template_bodies = strict_templates || self.full_template_type_check;
        let check_type_of_input_bindings = self.strict_input_types.unwrap_or(strict_templates);

        let strict_null_input_bindings = strict_null_checks
            && check_type_of_input_bindings
            && self.strict_null_input_types.unwrap_or(true);

        let unused_standalone_imports = self
            .extended_diagnostics
            .as_ref()
            .map_or(TcbDiagnosticBehavior::Warning, |ext| {
                ext.unused_standalone_imports_category().to_tcb_behavior()
            });

        let control_flow_preventing_content_projection = self
            .extended_diagnostics
            .as_ref()
            .map_or(TcbDiagnosticBehavior::Warning, |ext| {
                ext.control_flow_projection_category().to_tcb_behavior()
            });

        TypeCheckingConfig {
            apply_template_context_guards: strict_templates,
            check_template_bodies,
            always_check_schema_in_template_bodies: check_template_bodies
                || self.annotate_for_closure_compiler,
            check_control_flow_bodies: strict_templates || self.full_template_type_check,
            check_type_of_input_bindings,
            honor_access_modifiers_for_input_bindings: self.strict_input_access_modifiers,
            strict_null_input_bindings,
            check_type_of_attributes: self.strict_attribute_types.unwrap_or(strict_templates),
            check_type_of_dom_bindings: false,
            check_type_of_output_events: self.strict_output_event_types.unwrap_or(strict_templates),
            check_type_of_animation_events: self
                .strict_output_event_types
                .unwrap_or(strict_templates),
            check_type_of_dom_events: self.strict_dom_event_types.unwrap_or(strict_templates),
            check_unclaimed_event_names: false,
            check_type_of_dom_references: self
                .strict_dom_local_ref_types
                .unwrap_or(strict_templates),
            check_type_of_non_dom_references: true,
            check_type_of_pipes: strict_templates || self.full_template_type_check,
            strict_safe_navigation_types: self
                .strict_safe_navigation_types
                .unwrap_or(strict_templates),
            use_context_generic_type: self.strict_context_generics.unwrap_or(strict_templates),
            strict_literal_types: self.strict_literal_types.unwrap_or(strict_templates),
            enable_template_type_checker: self.enable_template_type_checker,
            use_inline_type_constructors: true,
            control_flow_preventing_content_projection,
            unused_standalone_imports,
            allow_signals_in_two_way_bindings: true,
            allow_dom_event_assertion: !strict_templates
                && self.angular_core_version.as_deref().is_none_or(|ver| {
                    super::feature_detection::core_version_supports_feature(ver, ">= 20.2.0")
                }),
            check_unknown_elements: check_template_bodies,
            check_type_of_ng_template_bindings: strict_templates,
        }
    }

    /// Validates option combinations and returns any configuration [`NgDiagnostic`]s, matching
    /// `verifyCompatibleTypeCheckOptions` and `verifyEmitDeclarationOnly` in `compiler.ts`.
    pub fn validate_options(&self) -> Vec<NgDiagnostic> {
        let mut out = Vec::new();
        if self.extended_diagnostics.is_some() && self.strict_templates_explicit == Some(false) {
            out.push(NgDiagnostic {
                category: NgDiagnosticCategory::Error,
                code: ng_error_code(ErrorCode::ConfigExtendedDiagnosticsImpliesStrictTemplates),
                file: None,
                file_name: None,
                start: None,
                length: None,
                message_text: NgDiagnosticMessageText::Flat(
                    "Angular compiler option \"extendedDiagnostics\" is configured, however \"strictTemplates\" is disabled.\n\nUsing \"extendedDiagnostics\" requires that \"strictTemplates\" is also enabled.\n\nOne of the following actions is required:\n1. Remove \"strictTemplates: false\" to enable it.\n2. Remove \"extendedDiagnostics\" configuration to disable them.".to_owned(),
                ),
                related_information: Vec::new(),
                source: "angular",
                reports_unnecessary: false,
                reports_deprecated: false,
            });
        }
        if self.ts_options.emit_declaration_only.is_true()
            && !self.experimental_allow_emit_declaration_only
        {
            out.push(NgDiagnostic {
                category: NgDiagnosticCategory::Error,
                code: ng_error_code(ErrorCode::ConfigEmitDeclarationOnlyUnsupported),
                file: None,
                file_name: None,
                start: None,
                length: None,
                message_text: NgDiagnosticMessageText::Flat(
                    "TS compiler option \"emitDeclarationOnly\" is not supported.".to_owned(),
                ),
                related_information: Vec::new(),
                source: "angular",
                reports_unnecessary: false,
                reports_deprecated: false,
            });
        }
        out
    }
}
