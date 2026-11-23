//! Port of `@angular/compiler/src/typecheck/ops/switch_block.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/switch_block.ts`

use crate::render3::r3_ast::{SwitchBlock, SwitchBlockCaseGroup};

use super::base::TcbOp;
use super::codegen::{TcbExpr, get_statements_block};
use super::context::Context;
use super::expression::tcb_expression;
use super::scope::Scope;

/// A [`TcbOp`] which renders a `@switch` block as a TypeScript `switch (...) { ... }` statement.
pub struct TcbSwitchOp {
    scope: Scope,
    block: SwitchBlock,
}

impl TcbSwitchOp {
    pub fn new(scope: Scope, block: SwitchBlock) -> Self {
        Self { scope, block }
    }

    fn generate_guard(
        &self,
        tcb: &mut Context<'_>,
        group_index: usize,
        group: &SwitchBlockCaseGroup,
        switch_value: &TcbExpr,
    ) -> Option<TcbExpr> {
        let has_default = group.cases.iter().any(|c| c.expression.is_none());

        if !has_default {
            let mut guard: Option<TcbExpr> = None;
            for switch_case in &group.cases {
                if let Some(case_expr) = &switch_case.expression {
                    let mut expression = tcb_expression(case_expr, tcb, self.scope);
                    expression.mark_ignore_diagnostics();
                    let comparison = TcbExpr::new(format!(
                        "{} === {}",
                        switch_value.print(),
                        expression.print()
                    ));
                    guard = Some(match guard {
                        None => comparison,
                        Some(prev) => {
                            TcbExpr::new(format!("({}) || ({})", prev.print(), comparison.print()))
                        }
                    });
                }
            }
            return guard;
        }

        let mut guard: Option<TcbExpr> = None;
        for (idx, current_group) in self.block.groups.iter().enumerate() {
            if idx == group_index {
                continue;
            }
            for switch_case in &current_group.cases {
                let Some(case_expr) = &switch_case.expression else {
                    continue;
                };
                let mut expression = tcb_expression(case_expr, tcb, self.scope);
                expression.mark_ignore_diagnostics();
                let comparison = TcbExpr::new(format!(
                    "{} !== {}",
                    switch_value.print(),
                    expression.print()
                ));
                guard = Some(match guard {
                    None => comparison,
                    Some(prev) => {
                        TcbExpr::new(format!("({}) && ({})", prev.print(), comparison.print()))
                    }
                });
            }
        }

        guard
    }
}

impl TcbOp for TcbSwitchOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let switch_expression = tcb_expression(&self.block.expression, tcb, self.scope);
        let mut clauses: Vec<TcbExpr> = Vec::new();

        for (group_index, current) in self.block.groups.iter().enumerate() {
            let check_body = tcb.env.config().check_control_flow_bodies;
            let guard = if check_body {
                self.generate_guard(tcb, group_index, current, &switch_expression)
            } else {
                None
            };
            let children: &[crate::render3::r3_ast::Node] = if check_body {
                &current.children
            } else {
                &[]
            };
            let clause_scope =
                self.scope
                    .create_child_scope(tcb, self.scope, None, Some(children), guard);

            let mut statements = clause_scope.render(tcb);
            statements.push(TcbExpr::new("break"));

            for (index, switch_case) in current.cases.iter().enumerate() {
                let statements_str = if index + 1 == current.cases.len() {
                    get_statements_block(&statements, true)
                } else {
                    String::new()
                };

                let source = match &switch_case.expression {
                    None => format!("default: {statements_str}"),
                    Some(case_expr) => format!(
                        "case {}: {statements_str}",
                        tcb_expression(case_expr, tcb, self.scope).print()
                    ),
                };
                clauses.push(TcbExpr::new(source));
            }
        }

        if let Some(exhaustive_check) = &self.block.exhaustive_check {
            let translate_expr = exhaustive_check
                .expression
                .as_ref()
                .unwrap_or(&self.block.expression);
            let switch_value = tcb_expression(translate_expr, tcb, self.scope);
            let exhaustive_id = tcb.allocate_id();
            clauses.push(TcbExpr::new(format!(
                "default: const tcbExhaustive{exhaustive_id}: never = {};",
                switch_value.print()
            )));
        }

        let clauses_str = clauses
            .iter()
            .map(TcbExpr::print)
            .collect::<Vec<_>>()
            .join("\n");
        self.scope.add_statement(
            tcb,
            TcbExpr::new(format!(
                "switch ({}) {{ {clauses_str} }}",
                switch_expression.print()
            )),
        );

        None
    }
}
