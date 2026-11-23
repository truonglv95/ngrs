//! Port of `@angular/compiler/src/typecheck/ops/if_block.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/if_block.ts`

use crate::render3::r3_ast::{IfBlock, IfBlockBranch};

use super::base::TcbOp;
use super::codegen::{TcbExpr, get_statements_block};
use super::context::Context;
use super::expression::tcb_expression;
use super::references::LocalSymbol;
use super::scope::{Scope, TcbScopedNode};

/// A [`TcbOp`] which renders an `@if` / `@else if` / `@else` template block as a TypeScript `if`
/// statement.
pub struct TcbIfBlockOp {
    scope: Scope,
    block: IfBlock,
    expression_scopes: Vec<(usize, Scope)>,
}

impl TcbIfBlockOp {
    pub fn new(scope: Scope, block: IfBlock) -> Self {
        Self {
            scope,
            block,
            expression_scopes: Vec::new(),
        }
    }

    fn get_expression_scope(&self, branch_index: usize) -> Option<Scope> {
        self.expression_scopes
            .iter()
            .find_map(|&(idx, s)| if idx == branch_index { Some(s) } else { None })
    }

    fn generate_branch(&mut self, tcb: &mut Context<'_>, index: usize) -> Option<TcbExpr> {
        let branch = self.block.branches.get(index)?.clone();

        let Some(branch_expr) = &branch.expression else {
            let branch_scope = self.get_branch_scope(tcb, self.scope, &branch, index);
            let rendered = branch_scope.render(tcb);
            return Some(TcbExpr::new(format!(
                "{{\n{}}}",
                get_statements_block(&rendered, false)
            )));
        };

        let outer_scope = self.scope.create_child_scope(
            tcb,
            self.scope,
            Some(TcbScopedNode::IfBlockBranch(branch.clone())),
            Some(&[]),
            None,
        );
        for stmt in outer_scope.render(tcb) {
            self.scope.add_statement(tcb, stmt);
        }
        self.expression_scopes.push((index, outer_scope));

        let mut expression = tcb_expression(branch_expr, tcb, self.scope);
        if let Some(alias) = &branch.expression_alias {
            let alias_id = outer_scope.resolve(tcb, &LocalSymbol::Variable(alias.clone()));
            expression = TcbExpr::new(format!("({}) && {}", expression.print(), alias_id.print()));
        }

        let body_scope = self.get_branch_scope(tcb, outer_scope, &branch, index);
        let body_rendered = body_scope.render(tcb);
        let if_statement = format!(
            "if ({}) {{\n{}}}",
            expression.print(),
            get_statements_block(&body_rendered, false)
        );
        let else_branch = self.generate_branch(tcb, index + 1);

        let combined = match else_branch {
            Some(else_expr) => format!("{if_statement} else {}", else_expr.print()),
            None => if_statement,
        };
        Some(TcbExpr::new(combined))
    }

    fn get_branch_scope(
        &self,
        tcb: &mut Context<'_>,
        parent_scope: Scope,
        branch: &IfBlockBranch,
        index: usize,
    ) -> Scope {
        let check_body = tcb.env.config().check_control_flow_bodies;
        let guard = if check_body {
            self.generate_branch_guard(tcb, index)
        } else {
            None
        };
        let children: &[crate::render3::r3_ast::Node] = if check_body {
            &branch.children
        } else {
            &[]
        };
        self.scope
            .create_child_scope(tcb, parent_scope, None, Some(children), guard)
    }

    fn generate_branch_guard(&self, tcb: &mut Context<'_>, index: usize) -> Option<TcbExpr> {
        let mut guard: Option<TcbExpr> = None;

        for i in 0..=index {
            let branch = &self.block.branches[i];
            let Some(branch_expr) = &branch.expression else {
                continue;
            };
            let expr_scope = self.get_expression_scope(i).unwrap_or_else(|| {
                panic!("Could not determine expression scope of branch at index {i}")
            });

            let mut expression = tcb_expression(branch_expr, tcb, expr_scope);
            if let Some(alias) = &branch.expression_alias {
                let alias_id = expr_scope.resolve(tcb, &LocalSymbol::Variable(alias.clone()));
                expression =
                    TcbExpr::new(format!("({}) && {}", expression.print(), alias_id.print()));
            }
            expression.mark_ignore_diagnostics();

            let comparison_expr = if i == index {
                expression
            } else {
                TcbExpr::new(format!("!({})", expression.print()))
            };

            guard = Some(match guard {
                None => comparison_expr,
                Some(prev) => TcbExpr::new(format!(
                    "({}) && ({})",
                    prev.print(),
                    comparison_expr.print()
                )),
            });
        }

        guard
    }
}

impl TcbOp for TcbIfBlockOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        if let Some(root) = self.generate_branch(tcb, 0) {
            self.scope.add_statement(tcb, root);
        }
        None
    }
}
