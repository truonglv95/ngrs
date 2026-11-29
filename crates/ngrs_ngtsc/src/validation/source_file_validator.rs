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

/// Thread-safe (`Sync`), allocation-free [`SourceFileValidator`] storing concrete rules inline for
/// shared parallel validation across all source files on the Rayon worker pool.
pub struct ParallelSourceFileValidator<'a, T: StandaloneImportUsageTracker> {
    init_rule: super::rules::SyncInitializerApiUsageRule<'a>,
    unused_rule: UnusedStandaloneImportsRule<'a, T>,
    forbidden_rule: super::rules::SyncForbiddenRequiredInitializerInvocationRule<'a>,
}

impl<'a, T: StandaloneImportUsageTracker + Sync> ParallelSourceFileValidator<'a, T> {
    pub fn new(
        reflector: &'a (dyn ReflectionHost + Sync + 'a),
        imported_symbols_tracker: &'a ImportedSymbolsTracker,
        template_type_checker: T,
        type_checking_config: TypeCheckingConfig,
    ) -> Self {
        Self {
            init_rule: super::rules::SyncInitializerApiUsageRule::new(
                reflector,
                imported_symbols_tracker,
            ),
            unused_rule: UnusedStandaloneImportsRule::new(
                template_type_checker,
                type_checking_config,
                imported_symbols_tracker,
            ),
            forbidden_rule: super::rules::SyncForbiddenRequiredInitializerInvocationRule::new(
                reflector,
                imported_symbols_tracker,
            ),
        }
    }

    pub fn get_diagnostics_for_file(&self, source_file: P<SourceFile>) -> Option<Vec<NgDiagnostic>> {
        if source_file.is_declaration_file()
            || is_dts_path(source_file.file_name())
            || source_file.file_name().ends_with(".ngtypecheck.ts")
        {
            return None;
        }

        let mut class_rules: [&dyn SourceFileValidationRule; 2] = [&self.unused_rule, &self.forbidden_rule];
        let mut class_len = 0usize;
        if self.unused_rule.should_check(source_file) {
            class_rules[class_len] = &self.unused_rule;
            class_len += 1;
        }
        if self.forbidden_rule.should_check(source_file) {
            class_rules[class_len] = &self.forbidden_rule;
            class_len += 1;
        }
        let check_calls = self.init_rule.should_check(source_file);
        let init_dyn: &dyn SourceFileValidationRule = &self.init_rule;
        let call_slice: &[&dyn SourceFileValidationRule] = if check_calls {
            std::slice::from_ref(&init_dyn)
        } else {
            &[]
        };
        let class_slice = &class_rules[..class_len];

        if class_slice.is_empty() && call_slice.is_empty() {
            return None;
        }

        let mut file_diagnostics = Vec::new();
        source_file.as_node().for_each_child(&mut |child| {
            walk_children(
                child,
                &[],
                class_slice,
                call_slice,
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
    if any_rules.is_empty() {
        // When no `Any` rules are active, imports and pure TypeScript type subtrees can never
        // contain `ClassDeclaration`s or executable `CallExpression`s!
        if matches!(
            node.kind(),
            tsrs_ast::Kind::ImportDeclaration
                | tsrs_ast::Kind::InterfaceDeclaration
                | tsrs_ast::Kind::TypeAliasDeclaration
                | tsrs_ast::Kind::EnumDeclaration
                | tsrs_ast::Kind::TypeReference
                | tsrs_ast::Kind::FunctionType
                | tsrs_ast::Kind::UnionType
                | tsrs_ast::Kind::IntersectionType
                | tsrs_ast::Kind::TypeLiteral
                | tsrs_ast::Kind::ArrayType
                | tsrs_ast::Kind::TupleType
                | tsrs_ast::Kind::LiteralType
        ) {
            return;
        }
        if call_rules.is_empty()
            && matches!(
                node.kind(),
                tsrs_ast::Kind::PropertyDeclaration | tsrs_ast::Kind::Decorator
            )
        {
            return;
        }
    }
    node.for_each_child(&mut |child| {
        walk_children(child, any_rules, class_rules, call_rules, file_diagnostics);
        false
    });
}
