//! `optionalChainNotNullable` (`NG8107`): detects `?.` optional chaining operations whose left
//! side does not include `null` or `undefined` in its type.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/optional_chain_not_nullable/index.ts`.

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast;
use tsrs_checker::TypeFlags;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{Symbol, TemplateDiagnostic};
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext,
};

/// Flags redundant `?.` (`SafePropertyRead`, `SafeKeyedRead`, `SafeCall`) operations when the
/// receiver expression cannot be `null` or `undefined`.
#[derive(Debug, Default)]
pub struct OptionalChainNotNullableCheck;

impl TemplateCheckWithVisitor for OptionalChainNotNullableCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::OptionalChainNotNullable
    }

    #[inline]
    fn can_visit_structural_attributes(&self) -> bool {
        false
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::Ast(ast) = node else {
            return Vec::new();
        };

        let (receiver, is_safe_prop_read): (&AST, bool) = match ast {
            AST::SafePropertyRead(spr) => (&spr.receiver, true),
            AST::SafeKeyedRead(skr) => (&skr.receiver, false),
            AST::SafeCall(sc) => (&sc.receiver, false),
            _ => return Vec::new(),
        };

        let Some(symbol_left @ Symbol::Expression(_)) = ctx
            .template_type_checker
            .get_symbol_of_node(receiver.into(), component)
        else {
            return Vec::new();
        };

        let Some(type_left) = ctx.template_type_checker.get_type_of_symbol(&symbol_left) else {
            return Vec::new();
        };
        if type_left
            .flags()
            .intersects(TypeFlags::Any | TypeFlags::Unknown)
        {
            return Vec::new();
        }

        let Some(type_loc) = symbol_left.type_tcb_location() else {
            return Vec::new();
        };
        if !ctx
            .template_type_checker
            .is_non_nullable_type(type_left, type_loc)
        {
            return Vec::new();
        }

        let Some(Symbol::Expression(expr_sym)) = ctx
            .template_type_checker
            .get_symbol_of_node(ast.into(), component)
        else {
            return Vec::new();
        };
        let Some(mapping) = ctx
            .template_type_checker
            .get_source_mapping_at_tcb_location(&expr_sym.tcb_location)
        else {
            return Vec::new();
        };

        let span: crate::typecheck::api::TemplateSpan = if is_safe_prop_read {
            mapping.span.into()
        } else {
            ast.source_span().into()
        };

        let advice = if is_safe_prop_read {
            "the '?.' operator can be replaced with the '.' operator"
        } else {
            "the '?.' operator can be safely removed"
        };
        let message = format!(
            "The left side of this optional chain operation does not include 'null' or 'undefined' in its type, therefore {advice}."
        );

        ctx.make_template_diagnostic(span, message)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for OptionalChainNotNullableCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::OptionalChainNotNullable
    }

    fn run(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        template: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic> {
        self.run_with_visitor(ctx, component, template)
    }
}

fn create(options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    let strict_null_checks = options.ts_options.strict_null_checks.is_true()
        || (options.ts_options.strict_null_checks.is_unknown()
            && options.ts_options.strict.is_true());
    if !strict_null_checks {
        return None;
    }
    Some(Box::new(OptionalChainNotNullableCheck))
}

/// Factory for [`OptionalChainNotNullableCheck`] (`NG8107`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::OptionalChainNotNullable,
    ExtendedTemplateDiagnosticName::OptionalChainNotNullable,
    create,
);
