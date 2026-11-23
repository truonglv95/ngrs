//! Port of `@angular/compiler/src/typecheck/ops/signal_forms.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/signal_forms.ts`

use indexmap::IndexSet;

use crate::expression_parser::ast::{AST, BindingType, Call, PropertyRead, SafeCall};
use crate::render3::r3_ast::{BoundAttribute, Element};
use crate::render3::view::t2_api::DirectiveOwner;

use crate::typecheck::api::TcbDirectiveMetadata;
use crate::typecheck::oob::{ElementOrTemplate, FormFieldUnsupportedNode};

use super::base::TcbOp;
use super::bindings::{TcbAttrValue, TcbBoundAttribute, TcbBoundAttributeInput};
use super::codegen::{TcbExpr, declare_variable};
use super::context::Context;
use super::expression::tcb_expression;
use super::scope::Scope;

/// Possible types of custom form control directives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CustomFormControlType {
    Value,
    Checkbox,
}

const FORM_CONTROL_INPUT_FIELDS: &[&str] = &[
    "errors",
    "dirty",
    "disabled",
    "disabledReasons",
    "hidden",
    "invalid",
    "name",
    "pending",
    "readonly",
    "touched",
    "max",
    "maxLength",
    "min",
    "minLength",
    "pattern",
    "required",
];

const FORM_CONTROL_OPTIONAL_FIELDS: &[&str] = &["max", "maxLength", "min", "minLength"];

/// Returns the set of input field names banned on custom form controls using a `FormField` directive.
pub fn custom_form_control_banned_input_fields() -> IndexSet<String> {
    let mut set: IndexSet<String> = FORM_CONTROL_INPUT_FIELDS
        .iter()
        .map(|&s| s.to_string())
        .collect();
    set.insert("value".to_string());
    set.insert("checked".to_string());
    set
}

fn default_native_unsupported_binding_fields(
    node: &Element,
    input_type: Option<&str>,
    has_dynamic_type: bool,
) -> IndexSet<String> {
    let mut set = custom_form_control_banned_input_fields();
    set.insert("maxlength".to_string());
    set.insert("minlength".to_string());

    let _ = node;
    let is_possibly_date_or_time = has_dynamic_type
        || matches!(
            input_type,
            Some("date" | "time" | "month" | "week" | "datetime-local")
        );

    if is_possibly_date_or_time {
        set.shift_remove("min");
        set.shift_remove("max");
    }

    set
}

/// A [`TcbOp`] which checks a signal forms `FormField` directive on a native `<input>`,
/// `<select>`, or `<textarea>` element.
pub struct TcbNativeFieldOp {
    scope: Scope,
    node: Element,
    input_type: Option<String>,
    has_dynamic_type: bool,
    unsupported_binding_fields: IndexSet<String>,
}

impl TcbNativeFieldOp {
    pub fn new(scope: Scope, node: Element, input_type: Option<String>) -> Self {
        let has_dynamic_type = input_type.is_none()
            && node.inputs.iter().any(|input| {
                (input.r#type == BindingType::Property || input.r#type == BindingType::Attribute)
                    && input.name == "type"
            });
        let unsupported_binding_fields = default_native_unsupported_binding_fields(
            &node,
            input_type.as_deref(),
            has_dynamic_type,
        );
        Self {
            scope,
            node,
            input_type,
            has_dynamic_type,
            unsupported_binding_fields,
        }
    }

    fn execute_native_field(&self, tcb: &mut Context<'_>) {
        let field_binding = self
            .node
            .inputs
            .iter()
            .find(|input| input.r#type == BindingType::Property && input.name == "formField");

        let Some(field_binding) = field_binding else {
            return;
        };

        check_unsupported_field_bindings(
            &DirectiveOwner::Element(self.node.clone()),
            &self.unsupported_binding_fields,
            tcb,
        );

        let raw_expected_type = self.get_expected_type_from_dom_node();
        let span = field_binding
            .value_span
            .as_ref()
            .unwrap_or(&field_binding.source_span);

        match raw_expected_type {
            None => {
                let signal = extract_field_value_signal(&field_binding.value.ast, tcb, self.scope);
                let id = TcbExpr::new(tcb.allocate_id());
                let union_type = TcbExpr::new(
                    "{ (): string; set: (v: string) => void; } | { (): number | null; set: (v: number | null) => void; }",
                );
                let assignment = TcbExpr::new(format!("{} = {}", id.print(), signal.print()))
                    .with_parse_span_info(span);
                self.scope
                    .add_statement(tcb, declare_variable(&id, union_type));
                self.scope.add_statement(tcb, assignment);
            }
            Some(expected_str) => {
                let expected_type = TcbExpr::new(expected_str);
                let value = extract_field_value(&field_binding.value.ast, tcb, self.scope);
                let id = TcbExpr::new(tcb.allocate_id());
                let assignment = TcbExpr::new(format!("{} = {}", id.print(), value.print()))
                    .with_parse_span_info(span);
                self.scope
                    .add_statement(tcb, declare_variable(&id, expected_type));
                self.scope.add_statement(tcb, assignment);
            }
        }
    }

    fn get_expected_type_from_dom_node(&self) -> Option<&'static str> {
        if self.node.name == "textarea" || self.node.name == "select" {
            return Some("string");
        }
        if self.node.name != "input" {
            return Some("never");
        }

        match self.input_type.as_deref() {
            Some("checkbox") => return Some("boolean"),
            Some("radio") => return Some("string"),
            Some("number" | "range" | "datetime-local") => {
                return Some("string | number | null");
            }
            Some("date" | "month" | "time" | "week") => {
                return Some("string | number | Date | null");
            }
            _ => {}
        }

        if self.has_dynamic_type {
            return Some("string | number | boolean | Date | null");
        }

        if matches!(self.input_type.as_deref(), Some("text") | None) {
            return None;
        }

        Some("string")
    }
}

impl TcbOp for TcbNativeFieldOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        self.execute_native_field(tcb);
        None
    }
}

/// Variation of [`TcbNativeFieldOp`] with specific logic for `<input type="radio">` buttons.
pub struct TcbNativeRadioButtonFieldOp {
    inner: TcbNativeFieldOp,
}

impl TcbNativeRadioButtonFieldOp {
    pub fn new(scope: Scope, node: Element) -> Self {
        let mut inner = TcbNativeFieldOp::new(scope, node, Some("radio".to_string()));
        inner.unsupported_binding_fields.shift_remove("value");
        Self { inner }
    }
}

impl TcbOp for TcbNativeRadioButtonFieldOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        self.inner.execute_native_field(tcb);

        if let Some(value_binding) = self
            .inner
            .node
            .inputs
            .iter()
            .find(|attr| attr.r#type == BindingType::Property && attr.name == "value")
        {
            let id = TcbExpr::new(tcb.allocate_id());
            let value = tcb_expression(&value_binding.value, tcb, self.inner.scope);
            let assignment = TcbExpr::new(format!("{} = {}", id.print(), value.print()))
                .with_parse_span_info(&value_binding.source_span);
            self.inner
                .scope
                .add_statement(tcb, declare_variable(&id, TcbExpr::new("string")));
            self.inner.scope.add_statement(tcb, assignment);
        }

        None
    }
}

/// Expands the set of bound inputs with synthetic bindings derived from a `formField` binding.
pub fn expand_bound_attributes_for_field(
    directive: &TcbDirectiveMetadata,
    node: &ElementOrTemplate,
    custom_form_control_type: Option<CustomFormControlType>,
) -> Option<Vec<TcbBoundAttribute>> {
    let inputs = match node {
        ElementOrTemplate::Element(el) => &el.inputs,
        ElementOrTemplate::Template(tpl) => &tpl.inputs,
    };
    let field_binding = inputs
        .iter()
        .find(|input| input.r#type == BindingType::Property && input.name == "formField")?;

    let mut bound_inputs: Option<Vec<TcbBoundAttribute>> = None;

    let primary_input = match custom_form_control_type {
        Some(CustomFormControlType::Value) => get_synthetic_field_bound_input(
            directive,
            "value",
            "value",
            field_binding,
            custom_form_control_type,
        ),
        Some(CustomFormControlType::Checkbox) => get_synthetic_field_bound_input(
            directive,
            "checked",
            "value",
            field_binding,
            custom_form_control_type,
        ),
        None => None,
    };

    if let Some(primary) = primary_input {
        bound_inputs.get_or_insert_with(Vec::new).push(primary);
    }

    for &name in FORM_CONTROL_INPUT_FIELDS {
        if let Some(input) = get_synthetic_field_bound_input(
            directive,
            name,
            name,
            field_binding,
            custom_form_control_type,
        ) {
            bound_inputs.get_or_insert_with(Vec::new).push(input);
        }
    }

    bound_inputs
}

fn is_field_directive(meta: &TcbDirectiveMetadata) -> bool {
    if meta.name != "FormField" {
        return false;
    }
    if meta.r#ref.module_name.as_deref() == Some("@angular/forms/signals") {
        return true;
    }
    meta.has_ng_field_directive
}

fn get_synthetic_field_bound_input(
    dir: &TcbDirectiveMetadata,
    input_name: &str,
    field_property_name: &str,
    field_binding: &BoundAttribute,
    custom_field_type: Option<CustomFormControlType>,
) -> Option<TcbBoundAttribute> {
    let inputs = dir.inputs.get_by_binding_property_name(input_name)?;
    if inputs.is_empty() {
        return None;
    }

    let span = field_binding.value.ast.span();
    let source_span = field_binding.value.ast.source_span();
    let outer_call = AST::Call(Call::new(
        span,
        source_span,
        field_binding.value.ast.clone(),
        Vec::new(),
        source_span,
    ));
    let read = AST::PropertyRead(PropertyRead::new(
        span,
        source_span,
        source_span,
        outer_call,
        field_property_name,
    ));

    let is_two_way_binding = (custom_field_type == Some(CustomFormControlType::Value)
        && input_name == "value")
        || (custom_field_type == Some(CustomFormControlType::Checkbox) && input_name == "checked");

    let value_ast = if is_two_way_binding {
        read
    } else if FORM_CONTROL_OPTIONAL_FIELDS.contains(&field_property_name) {
        AST::SafeCall(SafeCall::new(
            span,
            source_span,
            read,
            Vec::new(),
            source_span,
        ))
    } else {
        AST::Call(Call::new(span, source_span, read, Vec::new(), source_span))
    };

    Some(TcbBoundAttribute {
        value: TcbAttrValue::Ast(value_ast),
        source_span: field_binding.source_span.clone(),
        key_span: Some(field_binding.key_span.clone()),
        inputs: inputs
            .iter()
            .map(|input| TcbBoundAttributeInput {
                field_name: input.class_property_name.clone(),
                required: input.required,
                is_signal: input.is_signal,
                transform_type: input.transform_type.clone(),
                is_two_way_binding,
            })
            .collect(),
    })
}

/// Determines if a directive is a custom signal form control and returns its kind.
pub fn get_custom_field_directive_type(
    meta: &TcbDirectiveMetadata,
) -> Option<CustomFormControlType> {
    if has_model_input("value", meta) {
        Some(CustomFormControlType::Value)
    } else if has_model_input("checked", meta) {
        Some(CustomFormControlType::Checkbox)
    } else {
        None
    }
}

/// Determines if a directive usage is a `FormField` on a native `<input>`, `<select>`, or
/// `<textarea>` element without custom controls or `ControlValueAccessor`s.
pub fn is_native_field<'a>(
    dir: &TcbDirectiveMetadata,
    node: &'a ElementOrTemplate,
    all_directive_matches: &[TcbDirectiveMetadata],
) -> Option<&'a Element> {
    if !is_field_directive(dir) {
        return None;
    }
    let ElementOrTemplate::Element(el) = node else {
        return None;
    };
    if el.name != "input" && el.name != "select" && el.name != "textarea" {
        return None;
    }
    let no_custom = all_directive_matches.iter().all(|meta| {
        get_custom_field_directive_type(meta).is_none() && !is_control_value_accessor_like(meta)
    });
    if no_custom { Some(el) } else { None }
}

fn is_control_value_accessor_like(meta: &TcbDirectiveMetadata) -> bool {
    meta.public_methods.contains("writeValue")
        && meta.public_methods.contains("registerOnChange")
        && meta.public_methods.contains("registerOnTouched")
}

/// Checks whether a node has bindings that are unsupported on signal form fields.
pub fn check_unsupported_field_bindings(
    node: &DirectiveOwner,
    unsupported_binding_fields: &IndexSet<String>,
    tcb: &mut Context<'_>,
) {
    let inputs = match node {
        DirectiveOwner::HostElement(h) => &h.bindings,
        DirectiveOwner::Element(el) => &el.inputs,
        DirectiveOwner::Template(tpl) => &tpl.inputs,
    };

    for input in inputs {
        let is_unsupported = match input.r#type {
            BindingType::Property | BindingType::TwoWay => {
                unsupported_binding_fields.contains(&input.name)
            }
            BindingType::Attribute => {
                unsupported_binding_fields.contains(&input.name.to_lowercase())
            }
            _ => false,
        };
        if is_unsupported {
            tcb.oob_recorder.form_field_unsupported_binding(
                &tcb.id,
                &FormFieldUnsupportedNode::BoundAttribute(input.clone()),
            );
        }
    }

    match node {
        DirectiveOwner::Element(el) => {
            for attr in &el.attributes {
                if unsupported_binding_fields.contains(&attr.name.to_lowercase()) {
                    tcb.oob_recorder.form_field_unsupported_binding(
                        &tcb.id,
                        &FormFieldUnsupportedNode::TextAttribute(attr.clone()),
                    );
                }
            }
        }
        DirectiveOwner::Template(tpl) => {
            for attr in &tpl.attributes {
                if unsupported_binding_fields.contains(&attr.name.to_lowercase()) {
                    tcb.oob_recorder.form_field_unsupported_binding(
                        &tcb.id,
                        &FormFieldUnsupportedNode::TextAttribute(attr.clone()),
                    );
                }
            }
        }
        DirectiveOwner::HostElement(_) => {}
    }
}

fn extract_field_value(expression: &AST, tcb: &mut Context<'_>, scope: Scope) -> TcbExpr {
    let mut inner_call = TcbExpr::new(format!("{}()", tcb_expression(expression, tcb, scope).print()));
    inner_call.mark_ignore_diagnostics();
    TcbExpr::new(format!("{}.value()", inner_call.print()))
}

fn extract_field_value_signal(expression: &AST, tcb: &mut Context<'_>, scope: Scope) -> TcbExpr {
    let mut inner_call = TcbExpr::new(format!("{}()", tcb_expression(expression, tcb, scope).print()));
    inner_call.mark_ignore_diagnostics();
    TcbExpr::new(format!("{}.value", inner_call.print()))
}

fn has_model_input(name: &str, meta: &TcbDirectiveMetadata) -> bool {
    meta.inputs.has_binding_property_name(name)
        && meta
            .outputs
            .has_binding_property_name(&format!("{name}Change"))
}

/// Determines whether a node is a signal form control based on its matching directives.
pub fn is_form_control(all_directive_matches: &[TcbDirectiveMetadata]) -> bool {
    let mut result = false;
    for m in all_directive_matches {
        if m.inputs.has_binding_property_name("formField") {
            if !is_field_directive(m) {
                return false;
            }
            result = true;
        }
    }
    result
}
