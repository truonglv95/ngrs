//! Port of `@angular/compiler/src/typecheck/ops/for_block.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/for_block.ts`

use indexmap::IndexSet;

use crate::expression_parser::ast::AST;
use crate::render3::r3_ast::{ForLoopBlock, Variable};
use crate::render3::view::t2_api::TemplateEntity;

use super::base::TcbOp;
use super::codegen::{TcbExpr, get_statements_block};
use super::context::Context;
use super::expression::{ExpressionResolveHooks, tcb_expression, translate_with_hooks};
use super::references::LocalSymbol;
use super::scope::{Scope, TcbScopedNode};

/// A [`TcbOp`] which renders a `@for` block as a TypeScript `for (const _tN of (expr)!) { ... }`
/// loop.
pub struct TcbForOfOp {
    scope: Scope,
    block: ForLoopBlock,
}

impl TcbForOfOp {
    pub fn new(scope: Scope, block: ForLoopBlock) -> Self {
        Self { scope, block }
    }
}

impl TcbOp for TcbForOfOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let check_body = tcb.env.config().check_control_flow_bodies;
        let children: &[crate::render3::r3_ast::Node] = if check_body {
            &self.block.children
        } else {
            &[]
        };
        let loop_scope = self.scope.create_child_scope(
            tcb,
            self.scope,
            Some(TcbScopedNode::ForLoopBlock(self.block.clone())),
            Some(children),
            None,
        );

        let initializer_id =
            loop_scope.resolve(tcb, &LocalSymbol::Variable(self.block.item.clone()));
        let initializer = TcbExpr::new(format!("const {}", initializer_id.print()))
            .with_parse_span_info(&self.block.item.key_span);

        let expr =
            tcb_expression(&self.block.expression, tcb, self.scope).wrapped_for_type_checker();
        let expression = TcbExpr::new(format!("{}!", expr.print()))
            .with_parse_span_info(self.block.expression.source_span);

        let track_expr = self.block.track_by.as_ref().map(|track_by| {
            let mut track_hooks = ForLoopTrackHooks::new(&self.block);
            translate_with_hooks(&track_by.ast, tcb, loop_scope, &mut track_hooks)
        });
        let mut statements = loop_scope.render(tcb);
        if let Some(expr) = track_expr {
            statements.push(expr);
        }

        self.scope.add_statement(
            tcb,
            TcbExpr::new(format!(
                "for ({} of {}) {{\n{} }}",
                initializer.print(),
                expression.print(),
                get_statements_block(&statements, false)
            )),
        );
        None
    }
}

struct ForLoopTrackHooks<'a> {
    block: &'a ForLoopBlock,
    allowed_variables: IndexSet<Variable>,
}

impl<'a> ForLoopTrackHooks<'a> {
    fn new(block: &'a ForLoopBlock) -> Self {
        let mut allowed_variables = IndexSet::new();
        allowed_variables.insert(block.item.clone());
        for variable in &block.context_variables {
            if variable.value == "$index" {
                allowed_variables.insert(variable.clone());
            }
        }
        Self {
            block,
            allowed_variables,
        }
    }
}

impl ExpressionResolveHooks for ForLoopTrackHooks<'_> {
    fn pre_resolve(
        &mut self,
        ast: &AST,
        tcb: &mut Context<'_>,
        _scope: Scope,
    ) -> Option<TcbExpr> {
        if let AST::PropertyRead(pr) = ast
            && matches!(
                pr.receiver.as_ref(),
                AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
            )
            && let Some(target) = tcb.bound_target.get_expression_target(ast)
        {
            let is_allowed = matches!(
                target,
                TemplateEntity::Variable(v) if self.allowed_variables.contains(v)
            );
            if !is_allowed {
                tcb.oob_recorder
                    .illegal_for_loop_track_access(&tcb.id, self.block, pr);
            }
        }
        None
    }
}
