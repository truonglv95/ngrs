//! `nullishCoalescingNotNullable` (`NG8102`): detects `??` nullish coalescing operations whose
//! left side does not include `null` or `undefined` in its type.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/nullish_coalescing_not_nullable/index.ts`.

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

/// Flags redundant `??` operations when the left operand cannot be `null` or `undefined`.
#[derive(Debug, Default)]
pub struct NullishCoalescingNotNullableCheck;

impl TemplateCheckWithVisitor for NullishCoalescingNotNullableCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::NullishCoalescingNotNullable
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
        let TemplateCheckNode::Ast(ast @ AST::Binary(bin)) = node else {
            return Vec::new();
        };
        if bin.operation != "??" {
            return Vec::new();
        }

        let Some(symbol_left @ Symbol::Expression(_)) = ctx
            .template_type_checker
            .get_symbol_of_node(bin.left.as_ref().into(), component)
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

        let message = "The left side of this nullish coalescing operation does not include 'null' or 'undefined' in its type, therefore the '??' operator can be safely removed.";

        ctx.make_template_diagnostic(mapping.span, message)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for NullishCoalescingNotNullableCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::NullishCoalescingNotNullable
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
    Some(Box::new(NullishCoalescingNotNullableCheck))
}

/// Factory for [`NullishCoalescingNotNullableCheck`] (`NG8102`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::NullishCoalescingNotNullable,
    ExtendedTemplateDiagnosticName::NullishCoalescingNotNullable,
    create,
);
