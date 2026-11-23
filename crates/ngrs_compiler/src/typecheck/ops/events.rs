//! Port of `@angular/compiler/src/typecheck/ops/events.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/events.ts`

use indexmap::IndexSet;

use crate::expression_parser::ast::{AST, ParsedEventType, PropertyRead};
use crate::render3::r3_ast::{BoundAttribute, BoundEvent, LetDeclaration};
use crate::render3::view::t2_api::DirectiveOwner;

use crate::typecheck::api::TcbDirectiveMetadata;
use crate::typecheck::comments::ExpressionIdentifier;

use super::base::TcbOp;
use super::bindings::check_split_two_way_binding;
use super::codegen::{TcbExpr, get_statements_block};
use super::context::Context;
use super::expression::{ExpressionResolveHooks, translate_with_hooks};
use super::references::LocalSymbol;
use super::scope::Scope;

const EVENT_PARAMETER: &str = "$event";

enum EventParamType {
    Infer,
    Any,
    Explicit(String),
}

fn tcb_event_handler_expression(ast: &AST, tcb: &mut Context<'_>, scope: Scope) -> TcbExpr {
    let mut hooks = EventHandlerResolveHooks;
    translate_with_hooks(ast, tcb, scope, &mut hooks)
}

struct EventHandlerResolveHooks;

impl ExpressionResolveHooks for EventHandlerResolveHooks {
    fn pre_resolve(
        &mut self,
        ast: &AST,
        _tcb: &mut Context<'_>,
        _scope: Scope,
    ) -> Option<TcbExpr> {
        if let AST::PropertyRead(pr) = ast
            && matches!(pr.receiver.as_ref(), AST::ImplicitReceiver(_))
            && pr.name == EVENT_PARAMETER
        {
            return Some(TcbExpr::new(EVENT_PARAMETER).with_parse_span_info(pr.name_span));
        }
        None
    }

    fn is_valid_let_declaration_access(
        &self,
        _tcb: &Context<'_>,
        _scope: Scope,
        _target: &LetDeclaration,
        _ast: &PropertyRead,
    ) -> bool {
        // Event listeners are allowed to read `@let` declarations before they're declared since
        // the callback won't be executed immediately.
        true
    }
}

/// A [`TcbOp`] which generates code to check `(event)` bindings that correspond to `@Output()`s of
/// a directive or component.
pub struct TcbDirectiveOutputsOp {
    scope: Scope,
    node: DirectiveOwner,
    inputs: Option<Vec<BoundAttribute>>,
    outputs: Vec<BoundEvent>,
    dir: TcbDirectiveMetadata,
}

impl TcbDirectiveOutputsOp {
    pub fn new(
        scope: Scope,
        node: DirectiveOwner,
        inputs: Option<Vec<BoundAttribute>>,
        outputs: Vec<BoundEvent>,
        dir: TcbDirectiveMetadata,
    ) -> Self {
        Self {
            scope,
            node,
            inputs,
            outputs,
            dir,
        }
    }
}

impl TcbOp for TcbDirectiveOutputsOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let mut dir_id: Option<TcbExpr> = None;

        for output in &self.outputs {
            if output.r#type == ParsedEventType::LegacyAnimation
                || !self.dir.outputs.has_binding_property_name(&output.name)
            {
                continue;
            }

            if tcb.env.config().check_type_of_output_events
                && let Some(inputs) = &self.inputs
                && let Some(input_name) = output.name.strip_suffix("Change")
            {
                check_split_two_way_binding(input_name, output, inputs, tcb);
            }

            let Some(entries) = self.dir.outputs.get_by_binding_property_name(&output.name) else {
                continue;
            };
            let field = &entries[0].class_property_name;

            let d_id = if let Some(existing) = &dir_id { existing.clone() } else {
                let resolved = self.scope.resolve_directive(tcb, &self.node, &self.dir);
                dir_id = Some(resolved.clone());
                resolved
            };

            let output_field = TcbExpr::new(format!(
                "{}[{}]",
                d_id.print(),
                TcbExpr::quote_and_escape(field)
            ))
            .with_parse_span_info(&output.key_span);

            if tcb.env.config().check_type_of_output_events {
                let handler = tcb_create_event_handler(
                    output,
                    tcb,
                    self.scope,
                    EventParamType::Infer,
                    None,
                );
                let call = TcbExpr::new(format!(
                    "{}.subscribe({})",
                    output_field.print(),
                    handler.print()
                ))
                .with_parse_span_info(&output.source_span);
                self.scope.add_statement(tcb, call);
            } else {
                self.scope.add_statement(tcb, output_field);
                let handler =
                    tcb_create_event_handler(output, tcb, self.scope, EventParamType::Any, None);
                self.scope.add_statement(tcb, handler);
            }
        }

        None
    }
}

/// A [`TcbOp`] which checks unclaimed `(event)` bindings against the native DOM element (via
/// `addEventListener`), `window`/`document`, or animation event types.
pub struct TcbUnclaimedOutputsOp {
    scope: Scope,
    target: LocalSymbol,
    outputs: Vec<BoundEvent>,
    inputs: Option<Vec<BoundAttribute>>,
    claimed_outputs: Option<IndexSet<String>>,
    has_directives: bool,
    has_component: bool,
}

impl TcbUnclaimedOutputsOp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        scope: Scope,
        target: LocalSymbol,
        outputs: Vec<BoundEvent>,
        inputs: Option<Vec<BoundAttribute>>,
        claimed_outputs: Option<IndexSet<String>>,
        has_directives: bool,
        has_component: bool,
    ) -> Self {
        Self {
            scope,
            target,
            outputs,
            inputs,
            claimed_outputs,
            has_directives,
            has_component,
        }
    }
}

impl TcbOp for TcbUnclaimedOutputsOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let mut el_id: Option<TcbExpr> = None;

        for output in &self.outputs {
            if self
                .claimed_outputs
                .as_ref()
                .is_some_and(|c| c.contains(&output.name))
            {
                continue;
            }

            if tcb.env.config().check_type_of_output_events
                && let Some(inputs) = &self.inputs
                && let Some(input_name) = output.name.strip_suffix("Change")
                && check_split_two_way_binding(input_name, output, inputs, tcb)
            {
                continue;
            }

            if tcb.env.config().check_unclaimed_event_names
                && self.has_directives
                && output.r#type == ParsedEventType::Regular
                && output.target.is_none()
                && let LocalSymbol::Element(el) = &self.target
            {
                tcb.dom_schema_checker.check_template_element_event(
                    &tcb.id,
                    &el.name,
                    &output.name,
                    &output.key_span,
                    tcb.schemas,
                    self.has_component,
                );
            }

            if output.r#type == ParsedEventType::LegacyAnimation {
                let event_type = if tcb.env.config().check_type_of_animation_events {
                    let sym = tcb
                        .env
                        .reference_external_symbol("@angular/animations", "AnimationEvent");
                    EventParamType::Explicit(sym.print())
                } else {
                    EventParamType::Any
                };
                let handler = tcb_create_event_handler(output, tcb, self.scope, event_type, None);
                self.scope.add_statement(tcb, handler);
            } else if output.r#type == ParsedEventType::Animation {
                let sym = tcb
                    .env
                    .reference_external_symbol("@angular/core", "AnimationCallbackEvent");
                let handler = tcb_create_event_handler(
                    output,
                    tcb,
                    self.scope,
                    EventParamType::Explicit(sym.print()),
                    None,
                );
                self.scope.add_statement(tcb, handler);
            } else if tcb.env.config().check_type_of_dom_events {
                let target_expr = match output.target.as_deref() {
                    Some(t @ ("window" | "document")) => TcbExpr::new(t),
                    _ => if let Some(existing) = &el_id { existing.clone() } else {
                        let resolved = self.scope.resolve(tcb, &self.target);
                        el_id = Some(resolved.clone());
                        resolved
                    },
                };

                let dom_event_assertion = if let LocalSymbol::Element(el) = &self.target
                    && el.is_void
                    && tcb.env.config().allow_dom_event_assertion
                {
                    let assert_util = tcb
                        .env
                        .reference_external_symbol("@angular/core", "ɵassertType");
                    Some(TcbExpr::new(format!(
                        "{}<typeof {}>({EVENT_PARAMETER}.target)",
                        assert_util.print(),
                        target_expr.print()
                    )))
                } else {
                    None
                };

                let property_access =
                    TcbExpr::new(format!("{}.addEventListener", target_expr.print()))
                        .with_parse_span_info(&output.key_span);
                let handler = tcb_create_event_handler(
                    output,
                    tcb,
                    self.scope,
                    EventParamType::Infer,
                    dom_event_assertion,
                );
                let call = TcbExpr::new(format!(
                    "{}({}, {})",
                    property_access.print(),
                    TcbExpr::quote_and_escape(&output.name),
                    handler.print()
                ))
                .with_parse_span_info(&output.source_span);
                self.scope.add_statement(tcb, call);
            } else {
                let handler =
                    tcb_create_event_handler(output, tcb, self.scope, EventParamType::Any, None);
                self.scope.add_statement(tcb, handler);
            }
        }

        None
    }
}

#[allow(clippy::needless_pass_by_value)]
fn tcb_create_event_handler(
    event: &BoundEvent,
    tcb: &mut Context<'_>,
    scope: Scope,
    event_type: EventParamType,
    assertion_expression: Option<TcbExpr>,
) -> TcbExpr {
    let handler = tcb_event_handler_expression(&event.handler.ast, tcb, scope);
    let mut statements = Vec::with_capacity(2);
    if let Some(assert_expr) = assertion_expression {
        statements.push(assert_expr);
    }
    statements.push(handler);

    let event_param_type: Option<&str> = match &event_type {
        EventParamType::Infer => None,
        EventParamType::Any => Some("any"),
        EventParamType::Explicit(s) => Some(s.as_str()),
    };

    let guards = scope.guards(tcb);
    let mut body = format!("{{\n{} }}", get_statements_block(&statements, false));
    if let Some(g) = guards {
        body = format!("{{ if ({}) {body} }}", g.print());
    }

    let param_src = match event_param_type {
        None => EVENT_PARAMETER.to_string(),
        Some(ty) => format!("{EVENT_PARAMETER}: {ty}"),
    };
    let event_param = TcbExpr::new(param_src)
        .with_expression_identifier(ExpressionIdentifier::EventParameter, None);

    TcbExpr::new(format!("({}): any => {body}", event_param.print()))
}
