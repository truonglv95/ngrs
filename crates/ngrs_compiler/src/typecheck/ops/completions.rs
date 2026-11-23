//! Port of `@angular/compiler/src/typecheck/ops/completions.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/completions.ts`

use crate::typecheck::comments::ExpressionIdentifier;

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;
use super::scope::Scope;

/// A [`TcbOp`] which generates a `this. /*T:COMPCOMP*/ /*D:ignore*/;` completion point for the
/// component context when `enableTemplateTypeChecker` is enabled.
pub struct TcbComponentContextCompletionOp {
    scope: Scope,
}

impl TcbComponentContextCompletionOp {
    pub fn new(scope: Scope) -> Self {
        Self { scope }
    }
}

impl TcbOp for TcbComponentContextCompletionOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let mut ctx = TcbExpr::new("this.");
        ctx.mark_ignore_diagnostics();
        ctx.add_expression_identifier(ExpressionIdentifier::ComponentCompletion, None);
        self.scope.add_statement(tcb, ctx);
        None
    }
}
