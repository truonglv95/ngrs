//! `unparenthesizedNullishCoalescing` (`NG8114`): detects `??` mixed with `&&` or `||` without
//! parentheses.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/unparenthesized_nullish_coalescing/index.ts`.

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{Symbol, TemplateDiagnostic, TemplateSpan};
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

/// Ensures parentheses are used to disambiguate operator precedence when mixing `??` with `&&` or `||`.
#[derive(Debug, Default)]
pub struct UnparenthesizedNullishCoalescingCheck;

impl TemplateCheckWithVisitor for UnparenthesizedNullishCoalescingCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::UnparenthesizedNullishCoalescing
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

        if bin.operation != "&&" && bin.operation != "||" {
            return Vec::new();
        }

        let left_is_nullish =
            matches!(bin.left.as_ref(), AST::Binary(b) if b.operation == "??");
        let right_is_nullish =
            matches!(bin.right.as_ref(), AST::Binary(b) if b.operation == "??");

        if !left_is_nullish && !right_is_nullish {
            return Vec::new();
        }

        let span: TemplateSpan = if let Some(Symbol::Expression(expr_sym)) = ctx
            .template_type_checker
            .get_symbol_of_node(ast.into(), component)
            && let Some(mapping) = ctx
                .template_type_checker
                .get_source_mapping_at_tcb_location(&expr_sym.tcb_location)
        {
            mapping.span.into()
        } else {
            ast.source_span().into()
        };

        let message = format_extended_error(
            ErrorCode::UnparenthesizedNullishCoalescing,
            Some(
                "Parentheses are required to disambiguate precedence when mixing '??' with '&&' and '||'",
            ),
        );

        ctx.make_template_diagnostic(span, message)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for UnparenthesizedNullishCoalescingCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::UnparenthesizedNullishCoalescing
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

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(UnparenthesizedNullishCoalescingCheck))
}

/// Factory for [`UnparenthesizedNullishCoalescingCheck`] (`NG8114`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::UnparenthesizedNullishCoalescing,
    ExtendedTemplateDiagnosticName::UnparenthesizedNullishCoalescing,
    create,
);
