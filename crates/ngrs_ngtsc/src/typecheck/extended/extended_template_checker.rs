//! Implementation of [`ExtendedTemplateChecker`] (`ExtendedTemplateCheckerImpl`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/src/extended_template_checker.ts`.

use crate::core::{DiagnosticCategoryLabel, NgCompilerOptions};
use crate::diagnostics::NgDiagnosticCategory;
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{OptimizeFor, TemplateDiagnostic, TemplateTypeChecker};

use super::api::{ExtendedTemplateChecker, TemplateCheck, TemplateCheckFactory, TemplateContext};
use super::checks::all_diagnostic_factories;

struct ConfiguredCheck {
    check: Box<dyn TemplateCheck>,
    category_label: DiagnosticCategoryLabel,
    category: NgDiagnosticCategory,
}

/// Concrete [`ExtendedTemplateChecker`] running all configured Angular extended template checks
/// while honoring `NgCompilerOptions::extended_diagnostics` (`Warning` / `Error` / `Suppress`).
///
/// Mirrors `ExtendedTemplateCheckerImpl` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/src/extended_template_checker.ts`.
pub struct ExtendedTemplateCheckerImpl<'a> {
    template_type_checker: &'a mut dyn TemplateTypeChecker,
    checks: Vec<ConfiguredCheck>,
}

impl<'a> ExtendedTemplateCheckerImpl<'a> {
    /// Creates an [`ExtendedTemplateCheckerImpl`] configured with all 13 built-in Angular extended
    /// template diagnostic checks and `options`.
    pub fn new(
        template_type_checker: &'a mut dyn TemplateTypeChecker,
        options: &NgCompilerOptions,
    ) -> Self {
        Self::with_factories(template_type_checker, all_diagnostic_factories(), options)
    }

    /// Creates an [`ExtendedTemplateCheckerImpl`] from a custom slice of [`TemplateCheckFactory`]s.
    pub fn with_factories(
        template_type_checker: &'a mut dyn TemplateTypeChecker,
        factories: &[TemplateCheckFactory],
        options: &NgCompilerOptions,
    ) -> Self {
        let mut checks = Vec::with_capacity(factories.len());

        for factory in factories {
            let category_label = options
                .extended_diagnostics
                .as_ref()
                .map_or(DiagnosticCategoryLabel::Warning, |cfg| {
                    cfg.get_check_category(factory.name)
                });

            let Some(category) = category_label.to_diagnostic_category() else {
                // `DiagnosticCategoryLabel::Suppress`: skip this check entirely.
                continue;
            };

            let Some(check) = factory.create(options) else {
                continue;
            };

            checks.push(ConfiguredCheck {
                check,
                category_label,
                category,
            });
        }

        Self {
            template_type_checker,
            checks,
        }
    }

    /// Returns the number of active (non-suppressed) checks configured on this checker.
    #[inline]
    pub fn active_check_count(&self) -> usize {
        self.checks.len()
    }
}

impl ExtendedTemplateChecker for ExtendedTemplateCheckerImpl<'_> {
    fn get_diagnostics_for_component(
        &mut self,
        component: &ClassDeclaration,
    ) -> Vec<TemplateDiagnostic> {
        let Some(template) = self
            .template_type_checker
            .get_template(component, OptimizeFor::SingleFile)
        else {
            return Vec::new();
        };

        let mut diagnostics = Vec::new();
        for configured in &mut self.checks {
            let code = configured.check.code();
            let mut ctx = TemplateContext::new(
                self.template_type_checker,
                component,
                code,
                configured.category_label,
                configured.category,
            );
            diagnostics.extend(configured.check.run(&mut ctx, component, &template));
        }

        diagnostics
    }
}
