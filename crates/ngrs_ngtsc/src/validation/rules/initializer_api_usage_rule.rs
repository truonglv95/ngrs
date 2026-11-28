//! Validation rule flagging Angular initializer APIs (`input`, `output`, `model`, `viewChild`,
//! `viewChildren`, `contentChild`, `contentChildren`) invoked outside `@Component` / `@Directive`
//! property initializers (`InitializerApiUsageRule`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/validation/src/rules/initializer_api_usage_rule.ts`.

use tsrs_ast::{
    Kind, Node, SourceFile, is_call_expression, is_class_declaration, is_parenthesized_expression,
    is_property_declaration,
};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, NgDiagnostic, make_diagnostic};
use crate::imports::ImportedSymbolsTracker;
use crate::reflection::ReflectionHost;

use super::api::{RuleNodeFilter, SourceFileValidationRule};
use super::initializer_api::{ALL_INITIALIZER_FNS, try_parse_initializer_api};

/// Flags Angular initializer APIs (`input`, `output`, `outputFromObservable`, `model`,
/// `viewChild`, `viewChildren`, `contentChild`, `contentChildren`) invoked outside of a
/// `@Component` or `@Directive` class property initializer.
///
/// Mirrors `InitializerApiUsageRule` in
/// `@angular/compiler-cli/src/ngtsc/validation/src/rules/initializer_api_usage_rule.ts`.
pub struct InitializerApiUsageRule<'a> {
    reflector: &'a dyn ReflectionHost,
    imported_symbols_tracker: &'a ImportedSymbolsTracker,
}

impl<'a> InitializerApiUsageRule<'a> {
    /// Creates a new [`InitializerApiUsageRule`].
    pub fn new(
        reflector: &'a dyn ReflectionHost,
        imported_symbols_tracker: &'a ImportedSymbolsTracker,
    ) -> Self {
        Self {
            reflector,
            imported_symbols_tracker,
        }
    }
}

impl SourceFileValidationRule for InitializerApiUsageRule<'_> {
    fn should_check(&self, source_file: P<SourceFile>) -> bool {
        ALL_INITIALIZER_FNS.iter().any(|api| {
            self.imported_symbols_tracker.has_named_import(
                source_file,
                api.function_name,
                api.owning_module,
            ) || self
                .imported_symbols_tracker
                .has_namespace_import(source_file, api.owning_module)
        })
    }

    #[inline]
    fn node_filter(&self) -> RuleNodeFilter {
        RuleNodeFilter::CallExpressionOnly
    }

    fn check_node(&self, node: P<Node>) -> Vec<NgDiagnostic> {
        if !is_call_expression(node) {
            return Vec::new();
        }

        let Some(identified) = try_parse_initializer_api(
            ALL_INITIALIZER_FNS,
            node,
            self.reflector,
            self.imported_symbols_tracker,
        ) else {
            return Vec::new();
        };

        // Unwrap enclosing `ParenthesizedExpression` / `AsExpression` wrappers around the call.
        let mut expr_node = node;
        while let Some(parent) = expr_node.parent()
            && (is_parenthesized_expression(parent) || parent.kind() == Kind::AsExpression)
        {
            expr_node = parent;
        }

        let Some(parent) = expr_node.parent() else {
            return Vec::new();
        };

        let function_name = if identified.is_required {
            format!("{}.required", identified.api.function_name)
        } else {
            identified.api.function_name.to_owned()
        };

        if is_property_declaration(parent) && parent.initializer() == Some(expr_node) {
            let mut cur = Some(parent);
            while let Some(n) = cur {
                if is_class_declaration(n) {
                    break;
                }
                cur = n.parent();
            }

            if let Some(closest_class) = cur
                && is_class_declaration(closest_class)
            {
                let decorators = self.reflector.get_decorators_of_declaration(closest_class);
                let is_component_or_directive = decorators.is_some_and(|decs| {
                    decs.iter().any(|dec| {
                        dec.import.as_ref().is_some_and(|imp| {
                            imp.from == "@angular/core"
                                && (imp.name == "Component" || imp.name == "Directive")
                        })
                    })
                });

                if is_component_or_directive {
                    return Vec::new();
                }

                return vec![make_diagnostic(
                    ErrorCode::UnsupportedInitializerApiUsage,
                    expr_node,
                    format!(
                        "Unsupported call to the {function_name} function. This function can only be used as the initializer of a property on a @Component or @Directive class."
                    ),
                    None,
                )];
            }
        }

        vec![make_diagnostic(
            ErrorCode::UnsupportedInitializerApiUsage,
            expr_node,
            format!(
                "Unsupported call to the {function_name} function. This function can only be called in the initializer of a class member."
            ),
            None,
        )]
    }
}
