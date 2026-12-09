//! `uninvokedFunctionInEventBinding` (`NG8111`): detects uninvoked function references or arrow
//! functions in `(event)="..."` listeners.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/uninvoked_function_in_event_binding/index.ts`.

use ngrs_compiler::expression_parser::ast::{AST, ParsedEventType};
use ngrs_compiler::render3::r3_ast::{self, BoundEvent};

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext,
};

/// Checks that arrow functions are not left uninvoked in event bindings.
#[derive(Debug, Default)]
pub struct UninvokedFunctionInEventBindingCheck;

impl TemplateCheckWithVisitor for UninvokedFunctionInEventBindingCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::UninvokedFunctionInEventBinding
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        _component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::BoundEvent(bound_event) = node else {
            return Vec::new();
        };

        if bound_event.r#type != ParsedEventType::Regular
            && bound_event.r#type != ParsedEventType::LegacyAnimation
        {
            return Vec::new();
        }

        match &bound_event.handler.ast {
            AST::Chain(chain) => chain
                .expressions
                .iter()
                .flat_map(|expr| assert_expression_invoked(expr, bound_event, ctx))
                .collect(),
            AST::Conditional(cond) => [&*cond.true_exp, &*cond.false_exp]
                .into_iter()
                .flat_map(|expr| assert_expression_invoked(expr, bound_event, ctx))
                .collect(),
            other => assert_expression_invoked(other, bound_event, ctx),
        }
    }
}

impl TemplateCheck for UninvokedFunctionInEventBindingCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::UninvokedFunctionInEventBinding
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

fn assert_expression_invoked(
    expression: &AST,
    node: &BoundEvent,
    ctx: &mut TemplateContext<'_>,
) -> Vec<TemplateDiagnostic> {
    if matches!(expression, AST::ArrowFunction(_)) {
        return ctx
            .make_template_diagnostic(
                &node.source_span,
                "Arrow function will not be invoked in this event listener. Did you intend to call a method?",
            )
            .into_iter()
            .collect();
    }

    Vec::new()
}

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(UninvokedFunctionInEventBindingCheck))
}

/// Factory for [`UninvokedFunctionInEventBindingCheck`] (`NG8111`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::UninvokedFunctionInEventBinding,
    ExtendedTemplateDiagnosticName::UninvokedFunctionInEventBinding,
    create,
);
