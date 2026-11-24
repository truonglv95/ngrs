//! Port of `@angular/compiler/src/typecheck/ops/inputs.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/inputs.ts`

use indexmap::IndexSet;

use crate::expression_parser::ast::BindingType;
use crate::property_mapping::{BindingPropertyName, ClassPropertyName};
use crate::render3::r3_ast::BoundAttribute;
use crate::render3::r3_identifiers::Identifiers as R3Identifiers;
use crate::render3::util::is_unsafe_object_key;
use crate::render3::view::t2_api::DirectiveOwner;
use crate::schema::{DomElementSchemaRegistry, ElementSchemaRegistry};

use crate::typecheck::api::TcbDirectiveMetadata;
use crate::typecheck::oob::ElementOrTemplate;

use super::base::TcbOp;
use super::bindings::{
    SyntheticFieldBindingKind, TcbAttrValue, get_bound_attributes, widen_ast_binding, widen_binding,
};
use super::codegen::{TcbExpr, declare_variable};
use super::context::Context;
use super::expression::{tcb_expression, unwrap_writable_signal};
use super::references::LocalSymbol;
use super::scope::Scope;
use super::signal_forms::{
    CustomFormControlType, check_unsupported_field_bindings,
    custom_form_control_banned_input_fields, expand_bound_attributes_for_field,
};

/// Translates a bound or static attribute value into a [`TcbExpr`].
pub fn translate_input(value: &TcbAttrValue, tcb: &mut Context<'_>, scope: Scope) -> TcbExpr {
    match value {
        TcbAttrValue::Text(s) => TcbExpr::new(TcbExpr::quote_and_escape(s)),
        TcbAttrValue::Ast(ast) => tcb_expression(ast, tcb, scope),
        TcbAttrValue::SyntheticField {
            field_ast,
            source_span,
            field_property_name,
            kind,
        } => {
            // In Angular (`signal_forms.ts`), `outerCall = new Call(span, sourceSpan, fieldBinding.value, ...)`
            // passes `fieldBinding.value` (`ASTWithSource`) as the `Call` receiver, so `visitCall`
            // translates the receiver via `this.translate(ast.receiver)` rather than unparenthesized
            // `PropertyRead` method-call syntax.
            let inner_expr = tcb_expression(field_ast, tcb, scope);
            let wrapped_outer = TcbExpr::new(format!("{}()", inner_expr.print()))
                .with_parse_span_info(*source_span)
                .wrapped_for_type_checker();
            let prop_access =
                TcbExpr::new(format!("{}.{field_property_name}", wrapped_outer.print()))
                    .with_parse_span_info(*source_span);
            match kind {
                SyntheticFieldBindingKind::Read => prop_access
                    .wrapped_for_type_checker()
                    .with_parse_span_info(*source_span),
                SyntheticFieldBindingKind::Call => TcbExpr::new(format!("{}()", prop_access.print()))
                    .with_parse_span_info(*source_span),
                SyntheticFieldBindingKind::SafeCall => {
                    let read_expr = prop_access
                        .wrapped_for_type_checker()
                        .with_parse_span_info(*source_span)
                        .wrapped_for_type_checker();
                    if tcb.env.config().strict_safe_navigation_types {
                        TcbExpr::new(format!("{}?.()", read_expr.print()))
                            .with_parse_span_info(*source_span)
                    } else {
                        TcbExpr::new(format!("({}!() as any)", read_expr.print()))
                            .with_parse_span_info(*source_span)
                    }
                }
            }
        }
    }
}

/// A [`TcbOp`] which generates code to check input bindings on an element or `<ng-template>` that
/// correspond to inputs of a directive or component.
pub struct TcbDirectiveInputsOp {
    scope: Scope,
    node: ElementOrTemplate,
    dir: TcbDirectiveMetadata,
    is_form_control: bool,
    custom_form_control_type: Option<CustomFormControlType>,
}

impl TcbDirectiveInputsOp {
    pub fn new(
        scope: Scope,
        node: ElementOrTemplate,
        dir: TcbDirectiveMetadata,
        is_form_control: bool,
        custom_form_control_type: Option<CustomFormControlType>,
    ) -> Self {
        Self {
            scope,
            node,
            dir,
            is_form_control,
            custom_form_control_type,
        }
    }

    fn owner(&self) -> DirectiveOwner {
        match &self.node {
            ElementOrTemplate::Element(el) => DirectiveOwner::Element(el.clone()),
            ElementOrTemplate::Template(tpl) => DirectiveOwner::Template(tpl.clone()),
        }
    }

    fn check_required_inputs(&self, seen_required_inputs: &IndexSet<ClassPropertyName>, tcb: &mut Context<'_>) {
        let mut missing: Vec<BindingPropertyName> = Vec::new();
        for input in &self.dir.inputs {
            if input.required && !seen_required_inputs.contains(&input.class_property_name) {
                missing.push(input.binding_property_name.clone());
            }
        }
        if !missing.is_empty() {
            tcb.oob_recorder.missing_required_inputs(
                &tcb.id,
                &self.node,
                &self.dir.name,
                self.dir.is_component,
                &missing,
            );
        }
    }
}

impl TcbOp for TcbDirectiveInputsOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let mut dir_id: Option<TcbExpr> = None;
        let mut seen_required_inputs: IndexSet<ClassPropertyName> = IndexSet::new();
        let mut bound_attrs = get_bound_attributes(&self.dir, &self.node);

        if self.custom_form_control_type.is_some() {
            let banned = custom_form_control_banned_input_fields();
            check_unsupported_field_bindings(&self.owner(), &banned, tcb);
        }

        if (self.custom_form_control_type.is_some() || self.is_form_control)
            && let Some(additional_bindings) = expand_bound_attributes_for_field(
                &self.dir,
                &self.node,
                self.custom_form_control_type,
            ) {
                bound_attrs.extend(additional_bindings);
            }

        let owner = self.owner();

        for attr in &bound_attrs {
            let translated = translate_input(&attr.value, tcb, self.scope);
            let mut assignment = widen_binding(translated, tcb, &attr.value);
            assignment.wrap_for_type_checker();

            for input in &attr.inputs {
                let field_name = &input.field_name;
                if input.required {
                    seen_required_inputs.insert(field_name.clone());
                }

                let mut target: TcbExpr = if self.dir.coerced_input_fields.contains(field_name) {
                    let r#type = if let Some(transform_type) = &input.transform_type {
                        TcbExpr::new(transform_type.clone())
                    } else {
                        let dir_type_ref = tcb.env.reference_tcb_value(&self.dir.r#ref);
                        let prop_name = format!("ngAcceptInputType_{field_name}");
                        let access = if is_unsafe_object_key(field_name) {
                            format!("[{}]", TcbExpr::quote_and_escape(&prop_name))
                        } else {
                            format!(".{prop_name}")
                        };
                        TcbExpr::new(format!("typeof {}{access}", dir_type_ref.print()))
                    };
                    let id = TcbExpr::new(tcb.allocate_id());
                    self.scope.add_statement(tcb, declare_variable(&id, r#type));
                    id
                } else if self.dir.undeclared_input_fields.contains(field_name) {
                    continue;
                } else if !tcb.env.config().honor_access_modifiers_for_input_bindings
                    && self.dir.restricted_input_fields.contains(field_name)
                {
                    let d_id = if let Some(existing) = &dir_id { existing.clone() } else {
                        let resolved = self.scope.resolve_directive(tcb, &owner, &self.dir);
                        dir_id = Some(resolved.clone());
                        resolved
                    };
                    let id = TcbExpr::new(tcb.allocate_id());
                    let r#type = TcbExpr::new(format!(
                        "(typeof {})[{}]",
                        d_id.print(),
                        TcbExpr::quote_and_escape(field_name)
                    ));
                    let temp = declare_variable(&id, r#type);
                    self.scope.add_statement(tcb, temp);

                    if !self.dir.string_literal_input_fields.contains(field_name)
                        && let Some(key_span) = &attr.key_span
                    {
                        let ref_stmt =
                            TcbExpr::new(format!("null! as typeof {}.{field_name}", d_id.print()))
                                .with_ignore_diagnostics()
                                .with_parse_span_info(key_span);
                        self.scope.add_statement(tcb, ref_stmt);
                    }
                    id
                } else {
                    let d_id = if let Some(existing) = &dir_id { existing.clone() } else {
                        let resolved = self.scope.resolve_directive(tcb, &owner, &self.dir);
                        dir_id = Some(resolved.clone());
                        resolved
                    };
                    if self.dir.string_literal_input_fields.contains(field_name) {
                        TcbExpr::new(format!(
                            "{}[{}]",
                            d_id.print(),
                            TcbExpr::quote_and_escape(field_name)
                        ))
                    } else {
                        TcbExpr::new(format!("{}.{field_name}", d_id.print()))
                    }
                };

                if input.is_signal {
                    let brand_ext = R3Identifiers::input_signal_brand_write_type();
                    let brand_sym = tcb.env.reference_external_symbol(
                        brand_ext.module_name.as_deref().unwrap_or("@angular/core"),
                        brand_ext
                            .name
                            .as_deref()
                            .unwrap_or("ɵINPUT_SIGNAL_BRAND_WRITE_TYPE"),
                    );
                    target = TcbExpr::new(format!("{}[{}]", target.print(), brand_sym.print()));
                }

                if let Some(key_span) = &attr.key_span {
                    target.add_parse_span_info(key_span);
                }

                if input.is_two_way_binding && tcb.env.config().allow_signals_in_two_way_bindings {
                    assignment = unwrap_writable_signal(assignment, tcb);
                }

                assignment = TcbExpr::new(format!("{} = {}", target.print(), assignment.print()));
            }

            assignment.add_parse_span_info(&attr.source_span);

            if !tcb.env.config().check_type_of_attributes
                && matches!(attr.value, TcbAttrValue::Text(_))
            {
                assignment.mark_ignore_diagnostics();
            }

            self.scope.add_statement(tcb, assignment);
        }

        self.check_required_inputs(&seen_required_inputs, tcb);

        None
    }
}

/// A [`TcbOp`] which checks unclaimed property/attribute/class/style/animation bindings against
/// the underlying DOM element (or evaluates their RHS expressions).
pub struct TcbUnclaimedInputsOp {
    scope: Scope,
    inputs: Vec<BoundAttribute>,
    target: LocalSymbol,
    claimed_inputs: Option<IndexSet<String>>,
}

impl TcbUnclaimedInputsOp {
    pub fn new(
        scope: Scope,
        inputs: Vec<BoundAttribute>,
        target: LocalSymbol,
        claimed_inputs: Option<IndexSet<String>>,
    ) -> Self {
        Self {
            scope,
            inputs,
            target,
            claimed_inputs,
        }
    }
}

impl TcbOp for TcbUnclaimedInputsOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let mut el_id: Option<TcbExpr> = None;
        let registry = DomElementSchemaRegistry;

        for binding in &self.inputs {
            let is_property_binding = binding.r#type == BindingType::Property
                || binding.r#type == BindingType::TwoWay;

            if is_property_binding
                && self
                    .claimed_inputs
                    .as_ref()
                    .is_some_and(|c| c.contains(&binding.name))
            {
                continue;
            }

            let raw_expr = tcb_expression(&binding.value, tcb, self.scope);
            let mut expr = widen_ast_binding(raw_expr, tcb, &binding.value.ast);

            if tcb.env.config().check_type_of_dom_bindings && is_property_binding {
                if binding.name != "style" && binding.name != "class" {
                    let e_id = if let Some(existing) = &el_id { existing.clone() } else {
                        let resolved = self.scope.resolve(tcb, &self.target);
                        el_id = Some(resolved.clone());
                        resolved
                    };
                    let property_name = registry.get_mapped_prop_name(&binding.name);
                    expr.wrap_for_type_checker();
                    let stmt = TcbExpr::new(format!(
                        "{}[{}] = {}",
                        e_id.print(),
                        TcbExpr::quote_and_escape(property_name),
                        expr.print()
                    ))
                    .with_parse_span_info(&binding.source_span);
                    self.scope.add_statement(tcb, stmt);
                } else {
                    self.scope.add_statement(tcb, expr);
                }
            } else {
                self.scope.add_statement(tcb, expr);
            }
        }

        None
    }
}
