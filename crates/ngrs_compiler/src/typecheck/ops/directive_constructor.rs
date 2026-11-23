//! Port of `@angular/compiler/src/typecheck/ops/directive_constructor.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/directive_constructor.ts`

use indexmap::IndexMap;

use crate::render3::view::t2_api::{DirectiveOwner, MatchSource};

use crate::typecheck::api::TcbDirectiveMetadata;
use crate::typecheck::comments::ExpressionIdentifier;
use crate::typecheck::oob::ElementOrTemplate;

use super::base::{CircularFallback, TcbOp};
use super::bindings::{
    TcbAttrValue, TcbBoundAttribute, TcbDirectiveInput, get_bound_attributes, widen_binding,
};
use super::codegen::TcbExpr;
use super::context::Context;
use super::expression::unwrap_writable_signal;
use super::inputs::translate_input;
use super::scope::Scope;
use super::signal_forms::{CustomFormControlType, expand_bound_attributes_for_field};

/// A [`TcbOp`] which constructs an instance of a generic directive with types inferred from its
/// bound inputs via a type constructor call.
pub struct TcbDirectiveCtorOp {
    scope: Scope,
    node: DirectiveOwner,
    dir: TcbDirectiveMetadata,
    custom_form_control_type: Option<CustomFormControlType>,
    directive_index: Option<usize>,
}

impl TcbDirectiveCtorOp {
    pub fn new(
        scope: Scope,
        node: DirectiveOwner,
        dir: TcbDirectiveMetadata,
        custom_form_control_type: Option<CustomFormControlType>,
        directive_index: Option<usize>,
    ) -> Self {
        Self {
            scope,
            node,
            dir,
            custom_form_control_type,
            directive_index,
        }
    }
}

impl TcbOp for TcbDirectiveCtorOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let mut generic_inputs: IndexMap<String, TcbDirectiveInput> = IndexMap::new();
        let mut id = TcbExpr::new(tcb.allocate_id());

        let (bound_attrs, span): (Vec<TcbBoundAttribute>, _) = match &self.node {
            DirectiveOwner::HostElement(h) => (Vec::new(), &h.source_span),
            DirectiveOwner::Element(el) => {
                let el_or_tpl = ElementOrTemplate::Element(el.clone());
                let mut attrs = get_bound_attributes(&self.dir, &el_or_tpl);
                if self.custom_form_control_type.is_some()
                    && let Some(extra) = expand_bound_attributes_for_field(
                        &self.dir,
                        &el_or_tpl,
                        self.custom_form_control_type,
                    )
                {
                    attrs.extend(extra);
                }
                (attrs, &el.start_source_span)
            }
            DirectiveOwner::Template(tpl) => {
                let el_or_tpl = ElementOrTemplate::Template(tpl.clone());
                let mut attrs = get_bound_attributes(&self.dir, &el_or_tpl);
                if self.custom_form_control_type.is_some()
                    && let Some(extra) = expand_bound_attributes_for_field(
                        &self.dir,
                        &el_or_tpl,
                        self.custom_form_control_type,
                    )
                {
                    attrs.extend(extra);
                }
                (attrs, &tpl.start_source_span)
            }
        };

        let identifier = if self.dir.match_source == MatchSource::HostDirective {
            ExpressionIdentifier::HostDirective
        } else {
            ExpressionIdentifier::Directive
        };
        id.add_expression_identifier(identifier, self.directive_index)
            .add_parse_span_info(span);

        for attr in &bound_attrs {
            if !tcb.env.config().check_type_of_attributes
                && matches!(attr.value, TcbAttrValue::Text(_))
            {
                continue;
            }
            for input in &attr.inputs {
                if generic_inputs.contains_key(&input.field_name) {
                    continue;
                }
                let expression = translate_input(&attr.value, tcb, self.scope);
                generic_inputs.insert(
                    input.field_name.clone(),
                    TcbDirectiveInput::Binding {
                        field: input.field_name.clone(),
                        expression,
                        original_expression: attr.value.clone(),
                        source_span: attr.source_span.clone(),
                        is_two_way_binding: input.is_two_way_binding,
                    },
                );
            }
        }

        for entry in &self.dir.inputs {
            if !generic_inputs.contains_key(&entry.class_property_name) {
                generic_inputs.insert(
                    entry.class_property_name.clone(),
                    TcbDirectiveInput::Unset {
                        field: entry.class_property_name.clone(),
                    },
                );
            }
        }

        let inputs_vec: Vec<TcbDirectiveInput> = generic_inputs.into_values().collect();
        let mut type_ctor = tcb_call_type_ctor(&self.dir, tcb, &inputs_vec);
        type_ctor.mark_ignore_diagnostics();
        self.scope.add_statement(
            tcb,
            TcbExpr::new(format!("var {} = {}", id.print(), type_ctor.print())),
        );
        Some(id)
    }

    fn circular_fallback(&self) -> CircularFallback {
        CircularFallback::Op(Box::new(TcbDirectiveCtorCircularFallbackOp::new(
            self.scope,
            self.dir.clone(),
        )))
    }
}

/// Fallback [`TcbOp`] used when a generic directive's type inference circularly depends on its own
/// type (`var _tN = _ctor(null!)`).
pub struct TcbDirectiveCtorCircularFallbackOp {
    scope: Scope,
    dir: TcbDirectiveMetadata,
}

impl TcbDirectiveCtorCircularFallbackOp {
    pub fn new(scope: Scope, dir: TcbDirectiveMetadata) -> Self {
        Self { scope, dir }
    }
}

impl TcbOp for TcbDirectiveCtorCircularFallbackOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let id = tcb.allocate_id();
        let type_ctor = tcb.env.type_ctor_for(&self.dir);
        self.scope.add_statement(
            tcb,
            TcbExpr::new(format!("var {id} = {}(null!)", type_ctor.print())),
        );
        Some(TcbExpr::new(id))
    }
}

fn tcb_call_type_ctor(
    dir: &TcbDirectiveMetadata,
    tcb: &mut Context<'_>,
    inputs: &[TcbDirectiveInput],
) -> TcbExpr {
    let type_ctor = tcb.env.type_ctor_for(dir);
    let mut literal = String::from("{ ");

    for (i, input) in inputs.iter().enumerate() {
        let property_name = TcbExpr::quote_and_escape(input.field());
        let is_last = i + 1 == inputs.len();

        match input {
            TcbDirectiveInput::Binding {
                expression,
                original_expression,
                source_span,
                is_two_way_binding,
                ..
            } => {
                let mut expr = widen_binding(expression.clone(), tcb, original_expression);
                if *is_two_way_binding && tcb.env.config().allow_signals_in_two_way_bindings {
                    expr = unwrap_writable_signal(expr, tcb);
                }
                expr.wrap_for_type_checker();
                let assignment = TcbExpr::new(format!("{property_name}: {}", expr.print()))
                    .with_parse_span_info(source_span);
                literal.push_str(&assignment.print());
            }
            TcbDirectiveInput::Unset { .. } => {
                use std::fmt::Write as _;
                let _ = write!(literal, "{property_name}: 0 as any");
            }
        }

        if is_last {
            literal.push(' ');
        } else {
            literal.push_str(", ");
        }
    }

    literal.push('}');
    TcbExpr::new(format!("{}({literal})", type_ctor.print()))
}
