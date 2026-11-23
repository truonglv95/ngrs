//! Port of `@angular/compiler/src/typecheck/ops/element.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/element.ts`

use crate::render3::r3_ast::Element;

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;
use super::scope::Scope;

/// A [`TcbOp`] which creates a `document.createElement("...")` variable declaration for a native
/// DOM element (or web component) from an [`Element`].
pub struct TcbElementOp {
    scope: Scope,
    element: Element,
}

impl TcbElementOp {
    pub fn new(scope: Scope, element: Element) -> Self {
        Self { scope, element }
    }
}

impl TcbOp for TcbElementOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let id = tcb.allocate_id();
        let span = &self.element.start_source_span;
        let id_node = TcbExpr::new(id).with_parse_span_info(span);
        let initializer = TcbExpr::new(format!("document.createElement(\"{}\")", self.element.name))
            .with_parse_span_info(span);
        let stmt = TcbExpr::new(format!("var {} = {}", id_node.print(), initializer.print()))
            .with_parse_span_info(span);
        self.scope.add_statement(tcb, stmt);
        Some(id_node)
    }
}
