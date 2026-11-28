//! Orchestrator running [`SourceFileValidationRule`]s over TypeScript [`SourceFile`]s
//! (`SourceFileValidator`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/validation/src/source_file_validator.ts`.

use ngrs_compiler::typecheck::api::TypeCheckingConfig;
use tsrs_ast::{Node, SourceFile};
use tsrs_core::P;

use crate::diagnostics::NgDiagnostic;
use crate::imports::ImportedSymbolsTracker;
use crate::reflection::ReflectionHost;
use crate::util::typescript::is_dts_path;

use super::rules::api::RuleNodeFilter;
use super::rules::{
    ForbiddenRequiredInitializerInvocationRule, InitializerApiUsageRule,
    SourceFileValidationRule, StandaloneImportUsageTracker, UnusedStandaloneImportsRule,
};

/// Validates that TypeScript [`SourceFile`]s conform to Angular source-level validation rules.
///
/// Mirrors `SourceFileValidator` in
/// `@angular/compiler-cli/src/ngtsc/validation/src/source_file_validator.ts`.
pub struct SourceFileValidator<'a> {
    rules: Vec<Box<dyn SourceFileValidationRule + 'a>>,
}

impl<'a> SourceFileValidator<'a> {
    /// Creates a [`SourceFileValidator`] configured with all standard Angular rules:
    /// - [`InitializerApiUsageRule`]
    /// - [`UnusedStandaloneImportsRule`]
    /// - [`ForbiddenRequiredInitializerInvocationRule`]
    pub fn new<T: StandaloneImportUsageTracker + 'a>(
        reflector: &'a dyn ReflectionHost,
        imported_symbols_tracker: &'a ImportedSymbolsTracker,
        template_type_checker: T,
        type_checking_config: TypeCheckingConfig,
    ) -> Self {
        let rules: Vec<Box<dyn SourceFileValidationRule + 'a>> = vec![
            Box::new(InitializerApiUsageRule::new(
                reflector,
                imported_symbols_tracker,
            )),
            Box::new(UnusedStandaloneImportsRule::new(
                template_type_checker,
                type_checking_config,
                imported_symbols_tracker,
            )),
            Box::new(ForbiddenRequiredInitializerInvocationRule::new(
                reflector,
                imported_symbols_tracker,
            )),
        ];
        Self { rules }
    }

    /// Creates a [`SourceFileValidator`] from an explicit list of rules.
    pub fn with_rules(rules: Vec<Box<dyn SourceFileValidationRule + 'a>>) -> Self {
        Self { rules }
    }

    /// Appends an additional [`SourceFileValidationRule`].
    pub fn add_rule<R: SourceFileValidationRule + 'a>(&mut self, rule: R) {
        self.rules.push(Box::new(rule));
    }

    /// Runs all applicable rules on `source_file` and returns collected [`NgDiagnostic`]s, or
    /// `None` if the file is valid or skipped (`.d.ts` or `.ngtypecheck.ts`).
    pub fn get_diagnostics_for_file(&self, source_file: P<SourceFile>) -> Option<Vec<NgDiagnostic>> {
        if source_file.is_declaration_file()
            || is_dts_path(source_file.file_name())
            || source_file.file_name().ends_with(".ngtypecheck.ts")
        {
            return None;
        }

        let mut any_rules: Vec<&dyn SourceFileValidationRule> = Vec::new();
        let mut class_rules: Vec<&dyn SourceFileValidationRule> = Vec::new();
        let mut call_rules: Vec<&dyn SourceFileValidationRule> = Vec::new();

        for rule in &self.rules {
            let r = rule.as_ref();
            if r.should_check(source_file) {
                match r.node_filter() {
                    RuleNodeFilter::Any => any_rules.push(r),
                    RuleNodeFilter::ClassDeclarationOnly => class_rules.push(r),
                    RuleNodeFilter::CallExpressionOnly => call_rules.push(r),
                }
            }
        }

        if any_rules.is_empty() && class_rules.is_empty() && call_rules.is_empty() {
            return None;
        }

        let mut file_diagnostics = Vec::new();
        source_file.as_node().for_each_child(&mut |child| {
            walk_children(
                child,
                &any_rules,
                &class_rules,
                &call_rules,
                &mut file_diagnostics,
            );
            false
        });

        (!file_diagnostics.is_empty()).then_some(file_diagnostics)
    }
}

fn walk_children(
    node: P<Node>,
    any_rules: &[&dyn SourceFileValidationRule],
    class_rules: &[&dyn SourceFileValidationRule],
    call_rules: &[&dyn SourceFileValidationRule],
    file_diagnostics: &mut Vec<NgDiagnostic>,
) {
    for &rule in any_rules {
        let diags = rule.check_node(node);
        if !diags.is_empty() {
            file_diagnostics.extend(diags);
        }
    }
    match node.kind() {
        tsrs_ast::Kind::ClassDeclaration => {
            for &rule in class_rules {
                let diags = rule.check_node(node);
                if !diags.is_empty() {
                    file_diagnostics.extend(diags);
                }
            }
        }
        tsrs_ast::Kind::CallExpression => {
            for &rule in call_rules {
                let diags = rule.check_node(node);
                if !diags.is_empty() {
                    file_diagnostics.extend(diags);
                }
            }
        }
        _ => {}
    }
    if any_rules.is_empty() && call_rules.is_empty() {
        // Only `ClassDeclarationOnly` rules are active: skip walking inside types, expressions,
        // and non-block/non-function statements where `ClassDeclaration` cannot appear!
        if matches!(
            node.kind(),
            tsrs_ast::Kind::ImportDeclaration
                | tsrs_ast::Kind::InterfaceDeclaration
                | tsrs_ast::Kind::TypeAliasDeclaration
                | tsrs_ast::Kind::EnumDeclaration
                | tsrs_ast::Kind::PropertyDeclaration
                | tsrs_ast::Kind::Decorator
        ) {
            return;
        }
    }
    node.for_each_child(&mut |child| {
        walk_children(child, any_rules, class_rules, call_rules, file_diagnostics);
        false
    });
}
