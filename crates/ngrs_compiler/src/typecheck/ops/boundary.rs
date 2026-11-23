//! Port of `@angular/compiler/src/typecheck/ops/boundary.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/boundary.ts`

use crate::render3::r3_ast::BoundaryBlock;

use super::base::TcbOp;
use super::codegen::{TcbExpr, get_statements_block};
use super::context::Context;
use super::expression::tcb_expression;
use super::scope::{Scope, TcbScopedNode};

/// A [`TcbOp`] which renders a `@boundary` / `@error` template block as a `try { ... } catch (err) { ... }`
/// statement.
pub struct TcbBoundaryOp {
    scope: Scope,
    block: BoundaryBlock,
}

impl TcbBoundaryOp {
    pub fn new(scope: Scope, block: BoundaryBlock) -> Self {
        Self { scope, block }
    }

    fn generate_catch_branch(&self, tcb: &mut Context<'_>, index: usize) -> Vec<TcbExpr> {
        let Some(error_block) = self.block.error_blocks.get(index).cloned() else {
            return Vec::new();
        };

        let check_body = tcb.env.config().check_control_flow_bodies;
        let outer_scope = self.scope.create_child_scope(
            tcb,
            self.scope,
            Some(TcbScopedNode::BoundaryErrorBlock(error_block.clone())),
            Some(&[]),
            None,
        );

        let mut result_statements = outer_scope.render(tcb);

        let expression = error_block
            .expression
            .as_ref()
            .map(|expr| tcb_expression(expr, tcb, outer_scope));

        let children: &[crate::render3::r3_ast::Node] = if check_body {
            &error_block.children
        } else {
            &[]
        };
        let body_scope =
            self.scope
                .create_child_scope(tcb, outer_scope, None, Some(children), None);
        let body_rendered = body_scope.render(tcb);
        let body_block_str = format!("{{\n{}}}", get_statements_block(&body_rendered, false));

        let next_branch_statements = self.generate_catch_branch(tcb, index + 1);

        if let Some(expr) = expression {
            let else_part = if !next_branch_statements.is_empty() {
                format!(
                    " else {{\n{}}}",
                    get_statements_block(&next_branch_statements, false)
                )
            } else {
                String::new()
            };
            result_statements.push(TcbExpr::new(format!(
                "if ({}) {body_block_str}{else_part}",
                expr.print()
            )));
        } else {
            result_statements.push(TcbExpr::new(body_block_str));
        }

        result_statements
    }
}

impl TcbOp for TcbBoundaryOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let check_body = tcb.env.config().check_control_flow_bodies;
        let try_children: &[crate::render3::r3_ast::Node] = if check_body {
            &self.block.children
        } else {
            &[]
        };
        let try_body_scope =
            self.scope
                .create_child_scope(tcb, self.scope, None, Some(try_children), None);
        let try_rendered = try_body_scope.render(tcb);
        let try_block_str = format!("{{\n{}}}", get_statements_block(&try_rendered, false));

        if !self.block.error_blocks.is_empty() {
            let inner_catch_statements = self.generate_catch_branch(tcb, 0);
            let catch_block_str = format!(
                "{{\n{}}}",
                get_statements_block(&inner_catch_statements, false)
            );
            let try_statement =
                TcbExpr::new(format!("try {try_block_str} catch (err) {catch_block_str}"));
            self.scope.add_statement(tcb, try_statement);
        } else {
            self.scope.add_statement(tcb, TcbExpr::new(try_block_str));
        }

        None
    }
}
