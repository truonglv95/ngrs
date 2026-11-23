//! Port of `@angular/compiler/src/typecheck/ops/variables.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/variables.ts`

use crate::render3::r3_ast::{Template, Variable};

use super::base::TcbOp;
use super::codegen::{TcbExpr, declare_variable};
use super::context::Context;
use super::references::LocalSymbol;
use super::scope::Scope;

/// A [`TcbOp`] which renders an implicit block variable (e.g. `$index`, `$count`, `$first` in `@for`).
pub struct TcbBlockImplicitVariableOp {
    scope: Scope,
    r#type: TcbExpr,
    variable: Variable,
}

impl TcbBlockImplicitVariableOp {
    pub fn new(scope: Scope, r#type: TcbExpr, variable: Variable) -> Self {
        Self {
            scope,
            r#type,
            variable,
        }
    }
}

impl TcbOp for TcbBlockImplicitVariableOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let id = TcbExpr::new(tcb.allocate_id()).with_parse_span_info(&self.variable.key_span);
        let variable = declare_variable(&id, self.r#type.clone())
            .with_parse_span_info(&self.variable.source_span);
        self.scope.add_statement(tcb, variable);
        Some(id)
    }
}

/// A [`TcbOp`] which creates an expression for a `let-` [`Variable`] on a [`Template`]'s context.
pub struct TcbTemplateVariableOp {
    scope: Scope,
    template: Template,
    variable: Variable,
}

impl TcbTemplateVariableOp {
    pub fn new(scope: Scope, template: Template, variable: Variable) -> Self {
        Self {
            scope,
            template,
            variable,
        }
    }
}

impl TcbOp for TcbTemplateVariableOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let ctx = self
            .scope
            .resolve(tcb, &LocalSymbol::Template(self.template.clone()));
        let id = TcbExpr::new(tcb.allocate_id()).with_parse_span_info(&self.variable.key_span);
        let prop_name = if self.variable.value.is_empty() {
            "$implicit"
        } else {
            &self.variable.value
        };
        let mut initializer = TcbExpr::new(format!("{}.{prop_name}", ctx.print()));
        if let Some(value_span) = &self.variable.value_span {
            initializer
                .add_parse_span_info(value_span)
                .wrap_for_type_checker();
        }
        let variable = TcbExpr::new(format!("var {} = {}", id.print(), initializer.print()))
            .with_parse_span_info(&self.variable.source_span);
        self.scope.add_statement(tcb, variable);
        Some(id)
    }
}

/// A [`TcbOp`] which renders a variable defined inside block syntax (e.g. `@if (expr; as alias)`).
pub struct TcbBlockVariableOp {
    scope: Scope,
    initializer: TcbExpr,
    variable: Variable,
}

impl TcbBlockVariableOp {
    pub fn new(scope: Scope, initializer: TcbExpr, variable: Variable) -> Self {
        Self {
            scope,
            initializer,
            variable,
        }
    }
}

impl TcbOp for TcbBlockVariableOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let id = TcbExpr::new(tcb.allocate_id()).with_parse_span_info(&self.variable.key_span);
        self.initializer.wrap_for_type_checker();
        let variable = TcbExpr::new(format!("var {} = {}", id.print(), self.initializer.print()))
            .with_parse_span_info(&self.variable.source_span);
        self.scope.add_statement(tcb, variable);
        Some(id)
    }
}
