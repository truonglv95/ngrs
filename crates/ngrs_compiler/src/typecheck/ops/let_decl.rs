//! Port of `@angular/compiler/src/typecheck/ops/let.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/let.ts`

use crate::render3::r3_ast::LetDeclaration;

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;
use super::expression::tcb_expression;
use super::scope::Scope;

/// A [`TcbOp`] which generates a `const _tN = (expr)` declaration for a `@let` declaration.
pub struct TcbLetDeclarationOp {
    scope: Scope,
    node: LetDeclaration,
}

impl TcbLetDeclarationOp {
    pub fn new(scope: Scope, node: LetDeclaration) -> Self {
        Self { scope, node }
    }
}

impl TcbOp for TcbLetDeclarationOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let id = TcbExpr::new(tcb.allocate_id()).with_parse_span_info(&self.node.name_span);
        let value =
            tcb_expression(&self.node.value, tcb, self.scope).wrapped_for_type_checker();
        let var_statement = TcbExpr::new(format!("const {} = {}", id.print(), value.print()))
            .with_parse_span_info(&self.node.source_span);
        self.scope.add_statement(tcb, var_statement);
        Some(id)
    }
}
