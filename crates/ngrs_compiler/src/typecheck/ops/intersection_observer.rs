//! Port of `@angular/compiler/src/typecheck/ops/intersection_observer.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/intersection_observer.ts`

use crate::expression_parser::ast::AST;

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;
use super::expression::tcb_expression;
use super::scope::Scope;

/// A [`TcbOp`] used to type-check the options object of an `on viewport(...)` `@defer` trigger
/// against `IntersectionObserver`.
pub struct TcbIntersectionObserverOp {
    scope: Scope,
    options: AST,
}

impl TcbIntersectionObserverOp {
    pub fn new(scope: Scope, options: AST) -> Self {
        Self { scope, options }
    }
}

impl TcbOp for TcbIntersectionObserverOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let options = tcb_expression(&self.options, tcb, self.scope);
        self.scope.add_statement(
            tcb,
            TcbExpr::new(format!("new IntersectionObserver(null!, {})", options.print())),
        );
        None
    }
}
