//! Port of `@angular/compiler/src/typecheck/ops/base.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/base.ts`

use super::codegen::TcbExpr;
use super::context::Context;

/// Replacement value or operation used while a [`TcbOp`] is executing to break circular references.
pub enum CircularFallback {
    Expr(TcbExpr),
    Op(Box<dyn TcbOp>),
}

/// Abstract code generation operation involved in the construction of a Type Check Block.
pub trait TcbOp {
    /// Set to `true` if this operation is optional and only executed when depended upon by
    /// another operation.
    fn optional(&self) -> bool;

    /// Executes the operation, potentially inserting statements into its scope and returning a
    /// [`TcbExpr`] referencing the operation's result.
    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr>;

    /// Replacement value or operation used while this `TcbOp` is executing (i.e. to resolve
    /// circular references during its execution). Defaults to `null!`.
    fn circular_fallback(&self) -> CircularFallback {
        CircularFallback::Expr(TcbExpr::new("null!"))
    }
}
