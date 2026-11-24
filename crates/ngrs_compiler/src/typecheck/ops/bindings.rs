//! Port of `@angular/compiler/src/typecheck/ops/bindings.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/bindings.ts`

use crate::expression_parser::ast::{AST, AbsoluteSourceSpan, BindingType};
use crate::ml_parser::tags::is_ng_template;
use crate::property_mapping::ClassPropertyName;
use crate::render3::r3_ast::{BoundAttribute, BoundEvent, TemplateAttr, TextAttribute};
use crate::render3::view::t2_api::{BindingConsumer, BindingNode};
use crate::util::ParseSourceSpan;

use crate::typecheck::api::TcbDirectiveMetadata;
use crate::typecheck::oob::{ElementOrTemplate, SplitTwoWayOutputConsumer, TcbDirectiveSummary};

use super::codegen::TcbExpr;
use super::context::Context;

/// Shape of a synthetic signal-forms `[formField]` property binding (`f().value`, `f().required()`,
/// or `f().max?.()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntheticFieldBindingKind {
    Read,
    Call,
    SafeCall,
}

/// Value of a [`TcbBoundAttribute`] (`AST | string` in TypeScript).
#[derive(Debug, Clone, PartialEq)]
pub enum TcbAttrValue {
    Ast(AST),
    Text(String),
    SyntheticField {
        field_ast: AST,
        source_span: AbsoluteSourceSpan,
        field_property_name: String,
        kind: SyntheticFieldBindingKind,
    },
}

/// Target directive input matched by a [`TcbBoundAttribute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcbBoundAttributeInput {
    pub field_name: ClassPropertyName,
    pub required: bool,
    pub is_signal: bool,
    pub transform_type: Option<String>,
    pub is_two_way_binding: bool,
}

/// Bound or static attribute matched to one or more directive inputs.
#[derive(Debug, Clone, PartialEq)]
pub struct TcbBoundAttribute {
    pub value: TcbAttrValue,
    pub source_span: ParseSourceSpan,
    pub key_span: Option<ParseSourceSpan>,
    pub inputs: Vec<TcbBoundAttributeInput>,
}

/// Directive input entry passed to a generic directive type constructor call.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum TcbDirectiveInput {
    Binding {
        field: String,
        expression: TcbExpr,
        original_expression: TcbAttrValue,
        source_span: ParseSourceSpan,
        is_two_way_binding: bool,
    },
    Unset {
        field: String,
    },
}

impl TcbDirectiveInput {
    pub fn field(&self) -> &str {
        match self {
            Self::Binding { field, .. } | Self::Unset { field } => field,
        }
    }
}

/// Collects all bound and static attributes on `node` that match inputs of `directive`.
pub fn get_bound_attributes(
    directive: &TcbDirectiveMetadata,
    node: &ElementOrTemplate,
) -> Vec<TcbBoundAttribute> {
    let mut bound_inputs = Vec::new();

    let mut process_bound = |attr: &BoundAttribute| {
        if attr.r#type != BindingType::Property && attr.r#type != BindingType::TwoWay {
            return;
        }
        if let Some(inputs) = directive.inputs.get_by_binding_property_name(&attr.name) {
            let is_two_way = attr.r#type == BindingType::TwoWay;
            bound_inputs.push(TcbBoundAttribute {
                value: TcbAttrValue::Ast(attr.value.ast.clone()),
                source_span: attr.source_span.clone(),
                key_span: Some(attr.key_span.clone()),
                inputs: inputs
                    .iter()
                    .map(|input| TcbBoundAttributeInput {
                        field_name: input.class_property_name.clone(),
                        required: input.required,
                        is_signal: input.is_signal,
                        transform_type: input.transform_type.clone(),
                        is_two_way_binding: is_two_way,
                    })
                    .collect(),
            });
        }
    };

    let process_text = |attr: &TextAttribute, out: &mut Vec<TcbBoundAttribute>| {
        if let Some(inputs) = directive.inputs.get_by_binding_property_name(&attr.name) {
            out.push(TcbBoundAttribute {
                value: TcbAttrValue::Text(attr.value.clone()),
                source_span: attr.source_span.clone(),
                key_span: attr.key_span.clone(),
                inputs: inputs
                    .iter()
                    .map(|input| TcbBoundAttributeInput {
                        field_name: input.class_property_name.clone(),
                        required: input.required,
                        is_signal: input.is_signal,
                        transform_type: input.transform_type.clone(),
                        is_two_way_binding: false,
                    })
                    .collect(),
            });
        }
    };

    match node {
        ElementOrTemplate::Template(tpl) => {
            if tpl.tag_name.as_deref().is_some_and(is_ng_template) {
                for attr in &tpl.inputs {
                    process_bound(attr);
                }
                for attr in &tpl.attributes {
                    process_text(attr, &mut bound_inputs);
                }
            }
            for attr in &tpl.template_attrs {
                match attr {
                    TemplateAttr::Bound(b) => {
                        if (b.r#type == BindingType::Property || b.r#type == BindingType::TwoWay)
                            && let Some(inputs) =
                                directive.inputs.get_by_binding_property_name(&b.name)
                            {
                                let is_two_way = b.r#type == BindingType::TwoWay;
                                bound_inputs.push(TcbBoundAttribute {
                                    value: TcbAttrValue::Ast(b.value.ast.clone()),
                                    source_span: b.source_span.clone(),
                                    key_span: Some(b.key_span.clone()),
                                    inputs: inputs
                                        .iter()
                                        .map(|input| TcbBoundAttributeInput {
                                            field_name: input.class_property_name.clone(),
                                            required: input.required,
                                            is_signal: input.is_signal,
                                            transform_type: input.transform_type.clone(),
                                            is_two_way_binding: is_two_way,
                                        })
                                        .collect(),
                                });
                            }
                    }
                    TemplateAttr::Text(t) => process_text(t, &mut bound_inputs),
                }
            }
        }
        ElementOrTemplate::Element(el) => {
            for attr in &el.inputs {
                process_bound(attr);
            }
            for attr in &el.attributes {
                process_text(attr, &mut bound_inputs);
            }
        }
    }

    bound_inputs
}

/// Checks whether a `[(prop)]` two-way binding was split across different consumers, recording
/// an out-of-band diagnostic if so.
pub fn check_split_two_way_binding(
    input_name: &str,
    output: &BoundEvent,
    inputs: &[BoundAttribute],
    tcb: &mut Context<'_>,
) -> bool {
    let Some(input) = inputs.iter().find(|i| i.name == input_name) else {
        return false;
    };
    if input.source_span != output.source_span {
        return false;
    }

    let Some(BindingConsumer::Directive(input_consumer)) = tcb
        .bound_target
        .get_consumer_of_binding(&BindingNode::BoundAttribute(input.clone()))
    else {
        return false;
    };

    let Some(output_consumer) = tcb
        .bound_target
        .get_consumer_of_binding(&BindingNode::BoundEvent(output.clone()))
    else {
        return false;
    };

    match output_consumer {
        BindingConsumer::Template(_) => false,
        BindingConsumer::Element(el) => {
            let input_summary = TcbDirectiveSummary::from(input_consumer);
            let out_summary = SplitTwoWayOutputConsumer::Element(el.clone());
            tcb.oob_recorder.split_two_way_binding(
                &tcb.id,
                input,
                output,
                &input_summary,
                &out_summary,
            );
            true
        }
        BindingConsumer::Directive(out_dir) => {
            if out_dir.r#ref != input_consumer.r#ref {
                let input_summary = TcbDirectiveSummary::from(input_consumer);
                let out_summary =
                    SplitTwoWayOutputConsumer::Directive(TcbDirectiveSummary::from(out_dir));
                tcb.oob_recorder.split_two_way_binding(
                    &tcb.id,
                    input,
                    output,
                    &input_summary,
                    &out_summary,
                );
                true
            } else {
                false
            }
        }
    }
}

/// Potentially widens the type of `expr` according to the [`TypeCheckingConfig`](crate::typecheck::api::TypeCheckingConfig).
pub fn widen_binding(
    expr: TcbExpr,
    tcb: &Context<'_>,
    original_value: &TcbAttrValue,
) -> TcbExpr {
    if !tcb.env.config().check_type_of_input_bindings {
        TcbExpr::new(format!("(({}) as any)", expr.print()))
    } else if !tcb.env.config().strict_null_input_bindings {
        if matches!(
            original_value,
            TcbAttrValue::Ast(AST::LiteralMap(_) | AST::LiteralArray(_))
        ) {
            expr
        } else {
            TcbExpr::new(format!("({})!", expr.print()))
        }
    } else {
        expr
    }
}

/// Variant of [`widen_binding`] accepting a borrowed [`AST`] directly.
pub fn widen_ast_binding(expr: TcbExpr, tcb: &Context<'_>, original_ast: &AST) -> TcbExpr {
    if !tcb.env.config().check_type_of_input_bindings {
        TcbExpr::new(format!("(({}) as any)", expr.print()))
    } else if !tcb.env.config().strict_null_input_bindings {
        if matches!(original_ast, AST::LiteralMap(_) | AST::LiteralArray(_)) {
            expr
        } else {
            TcbExpr::new(format!("({})!", expr.print()))
        }
    } else {
        expr
    }
}
