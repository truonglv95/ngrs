//! Port of `@angular/compiler/src/typecheck/ops/directive_type.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/directive_type.ts`

use crate::render3::view::t2_api::{DirectiveOwner, MatchSource};

use crate::typecheck::api::TcbDirectiveMetadata;
use crate::typecheck::comments::ExpressionIdentifier;

use super::base::TcbOp;
use super::codegen::{TcbExpr, declare_variable};
use super::context::Context;
use super::scope::Scope;

fn execute_directive_type_op(
    tcb: &mut Context<'_>,
    scope: Scope,
    node: &DirectiveOwner,
    dir: &TcbDirectiveMetadata,
    directive_index: Option<usize>,
) -> TcbExpr {
    let raw_type = tcb.env.reference_tcb_value(&dir.r#ref);
    let r#type = match (&dir.is_generic, dir.type_parameters.as_deref()) {
        (false, _) | (_, None | Some([])) => raw_type,
        (true, Some(params)) => {
            let type_arguments = vec!["any"; params.len()].join(", ");
            TcbExpr::new(format!("{}<{type_arguments}>", raw_type.print()))
        }
    };

    let span = match node {
        DirectiveOwner::HostElement(h) => &h.source_span,
        DirectiveOwner::Element(el) => &el.start_source_span,
        DirectiveOwner::Template(tpl) => &tpl.start_source_span,
    };

    let identifier = if dir.match_source == MatchSource::HostDirective {
        ExpressionIdentifier::HostDirective
    } else {
        ExpressionIdentifier::Directive
    };

    let id = TcbExpr::new(tcb.allocate_id())
        .with_expression_identifier(identifier, directive_index)
        .with_parse_span_info(span);
    scope.add_statement(tcb, declare_variable(&id, r#type));
    id
}

/// A [`TcbOp`] which constructs an instance of a non-generic directive (`var _t1 = null! as Dir`).
pub struct TcbNonGenericDirectiveTypeOp {
    scope: Scope,
    node: DirectiveOwner,
    dir: TcbDirectiveMetadata,
    directive_index: Option<usize>,
}

impl TcbNonGenericDirectiveTypeOp {
    pub fn new(
        scope: Scope,
        node: DirectiveOwner,
        dir: TcbDirectiveMetadata,
        directive_index: Option<usize>,
    ) -> Self {
        Self {
            scope,
            node,
            dir,
            directive_index,
        }
    }
}

impl TcbOp for TcbNonGenericDirectiveTypeOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        assert!(
            !self.dir.is_generic,
            "Assertion Error: expected {} not to be generic.",
            self.dir.r#ref.name
        );
        Some(execute_directive_type_op(
            tcb,
            self.scope,
            &self.node,
            &self.dir,
            self.directive_index,
        ))
    }
}

/// A [`TcbOp`] which constructs an instance of a generic directive with all generic type parameters
/// set to `any` (`var _t1 = null! as Dir<any, ...>`), used when inline type constructors are
/// unavailable.
pub struct TcbGenericDirectiveTypeWithAnyParamsOp {
    scope: Scope,
    node: DirectiveOwner,
    dir: TcbDirectiveMetadata,
    directive_index: Option<usize>,
}

impl TcbGenericDirectiveTypeWithAnyParamsOp {
    pub fn new(
        scope: Scope,
        node: DirectiveOwner,
        dir: TcbDirectiveMetadata,
        directive_index: Option<usize>,
    ) -> Self {
        Self {
            scope,
            node,
            dir,
            directive_index,
        }
    }
}

impl TcbOp for TcbGenericDirectiveTypeWithAnyParamsOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        assert!(
            self.dir
                .type_parameters
                .as_ref()
                .is_some_and(|p| !p.is_empty()),
            "Assertion Error: expected typeParameters when creating a declaration for {}",
            self.dir.r#ref.name
        );
        Some(execute_directive_type_op(
            tcb,
            self.scope,
            &self.node,
            &self.dir,
            self.directive_index,
        ))
    }
}
