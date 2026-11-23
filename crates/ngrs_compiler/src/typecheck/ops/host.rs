//! Port of `@angular/compiler/src/typecheck/ops/host.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/host.ts`

use crate::render3::r3_ast::HostElement;

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;
use super::scope::Scope;

/// A [`TcbOp`] which creates a `document.createElement(...)` expression for the host element of a
/// component or directive.
pub struct TcbHostElementOp {
    scope: Scope,
    element: HostElement,
}

impl TcbHostElementOp {
    pub fn new(scope: Scope, element: HostElement) -> Self {
        Self { scope, element }
    }
}

impl TcbOp for TcbHostElementOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let id = tcb.allocate_id();
        let tag_names = if self.element.tag_names.len() == 1 {
            format!("\"{}\"", self.element.tag_names[0])
        } else {
            let union = self
                .element
                .tag_names
                .iter()
                .map(|t| format!("\"{t}\""))
                .collect::<Vec<_>>()
                .join(" | ");
            format!("null! as {union}")
        };

        let initializer = TcbExpr::new(format!("document.createElement({tag_names})"))
            .with_parse_span_info(&self.element.source_span);
        self.scope.add_statement(
            tcb,
            TcbExpr::new(format!("var {id} = {}", initializer.print())),
        );
        Some(TcbExpr::new(id))
    }
}
