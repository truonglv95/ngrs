//! Diagnostic type formatting (`describe_resolved_type`) and causal dynamic value tracing
//! (`trace_dynamic_value`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/diagnostics.ts`.

use tsrs_ast::{Kind, Node, get_source_file_of_node};
use tsrs_core::P;

use super::dynamic::{DynamicValue, DynamicValueVisitor};
use super::result::ResolvedValue;
use super::synthetic::SyntheticValue;
use crate::diagnostics::{NgRelatedInformation, make_related_information};
use crate::imports::Reference;
use crate::reflection::FunctionDefinition;

/// Derives a human-readable type representation from a [`ResolvedValue`] for compiler diagnostics,
/// expanding object and array contents up to 1 level deep.
///
/// Mirrors `describeResolvedType(value, 1)` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/diagnostics.ts`.
#[inline]
pub fn describe_resolved_type(value: &ResolvedValue) -> String {
    describe_resolved_type_with_max_depth(value, 1)
}

/// Derives a human-readable type representation from a [`ResolvedValue`] with an explicit
/// `max_depth` nesting limit for objects and arrays.
pub fn describe_resolved_type_with_max_depth(value: &ResolvedValue, max_depth: usize) -> String {
    match value {
        ResolvedValue::Null => "null".to_owned(),
        ResolvedValue::Undefined => "undefined".to_owned(),
        ResolvedValue::Number(_) => "number".to_owned(),
        ResolvedValue::Boolean(_) => "boolean".to_owned(),
        ResolvedValue::String(_) => "string".to_owned(),
        ResolvedValue::Map(map) => {
            if max_depth == 0 {
                return "object".to_owned();
            }
            if map.is_empty() {
                return "{}".to_owned();
            }
            let entries: Vec<String> = map
                .iter()
                .map(|(key, v)| {
                    format!(
                        "{}: {}",
                        quote_key(key),
                        describe_resolved_type_with_max_depth(v, max_depth - 1)
                    )
                })
                .collect();
            format!("{{ {} }}", entries.join("; "))
        }
        ResolvedValue::Module(_) => "(module)".to_owned(),
        ResolvedValue::Enum(ev) => ev.enum_ref.debug_name().unwrap_or("(anonymous)").to_owned(),
        ResolvedValue::Reference(r) => r.debug_name().unwrap_or("(anonymous)").to_owned(),
        ResolvedValue::Array(arr) => {
            if max_depth == 0 {
                return "Array".to_owned();
            }
            let elems: Vec<String> = arr
                .iter()
                .map(|v| describe_resolved_type_with_max_depth(v, max_depth - 1))
                .collect();
            format!("[{}]", elems.join(", "))
        }
        ResolvedValue::Dynamic(_) => "(not statically analyzable)".to_owned(),
        ResolvedValue::KnownFn(_) => "Function".to_owned(),
        ResolvedValue::Synthetic(_) => "unknown".to_owned(),
    }
}

fn quote_key(key: &str) -> String {
    if !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        key.to_owned()
    } else {
        format!("'{}'", key.replace('\'', "\\'"))
    }
}

/// Builds a causal trace of [`NgRelatedInformation`] entries explaining why `node` evaluated to
/// `value` (`DynamicValue`).
///
/// Mirrors `traceDynamicValue` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/diagnostics.ts`.
pub fn trace_dynamic_value(node: P<Node>, value: &DynamicValue) -> Vec<NgRelatedInformation> {
    let mut visitor = TraceDynamicValueVisitor {
        origin_node: node,
        current_container_node: None,
    };
    value.accept(&mut visitor)
}

struct TraceDynamicValueVisitor {
    origin_node: P<Node>,
    current_container_node: Option<P<Node>>,
}

impl TraceDynamicValueVisitor {
    fn should_trace(&mut self, node: P<Node>) -> bool {
        if node == self.origin_node {
            return false;
        }
        let container = get_container_node(node);
        if container.is_some() && container == self.current_container_node {
            return false;
        }
        self.current_container_node = container;
        true
    }
}

impl DynamicValueVisitor<Vec<NgRelatedInformation>> for TraceDynamicValueVisitor {
    fn visit_dynamic_input(
        &mut self,
        value: &DynamicValue,
        input: &DynamicValue,
    ) -> Vec<NgRelatedInformation> {
        let mut trace = input.accept(self);
        if self.should_trace(value.node) {
            let info = make_related_information(
                value.node,
                "Unable to evaluate this expression statically.",
            );
            trace.insert(0, info);
        }
        trace
    }

    fn visit_synthetic_input(
        &mut self,
        value: &DynamicValue,
        _synthetic: &SyntheticValue,
    ) -> Vec<NgRelatedInformation> {
        vec![make_related_information(
            value.node,
            "Unable to evaluate this expression further.",
        )]
    }

    fn visit_dynamic_string(&mut self, value: &DynamicValue) -> Vec<NgRelatedInformation> {
        vec![make_related_information(
            value.node,
            "A string value could not be determined statically.",
        )]
    }

    fn visit_external_reference(
        &mut self,
        value: &DynamicValue,
        ref_: &Reference,
    ) -> Vec<NgRelatedInformation> {
        let description = match ref_.debug_name() {
            Some(name) => format!("'{name}'"),
            None => "an anonymous declaration".to_owned(),
        };
        vec![make_related_information(
            value.node,
            format!(
                "A value for {description} cannot be determined statically, as it is an external declaration."
            ),
        )]
    }

    fn visit_complex_function_call(
        &mut self,
        value: &DynamicValue,
        fn_def: &FunctionDefinition,
    ) -> Vec<NgRelatedInformation> {
        vec![
            make_related_information(
                value.node,
                "Unable to evaluate function call of complex function. A function must have exactly one return statement.",
            ),
            make_related_information(fn_def.node, "Function is declared here."),
        ]
    }

    fn visit_invalid_expression_type(&mut self, value: &DynamicValue) -> Vec<NgRelatedInformation> {
        vec![make_related_information(
            value.node,
            "Unable to evaluate an invalid expression.",
        )]
    }

    fn visit_unknown(&mut self, value: &DynamicValue) -> Vec<NgRelatedInformation> {
        vec![make_related_information(
            value.node,
            "Unable to evaluate statically.",
        )]
    }

    fn visit_circular_reference(&mut self, value: &DynamicValue) -> Vec<NgRelatedInformation> {
        vec![make_related_information(
            value.node,
            "Unable to evaluate circular reference statically.",
        )]
    }

    fn visit_unknown_identifier(&mut self, value: &DynamicValue) -> Vec<NgRelatedInformation> {
        vec![make_related_information(value.node, "Unknown reference.")]
    }

    fn visit_dynamic_type(&mut self, value: &DynamicValue) -> Vec<NgRelatedInformation> {
        vec![make_related_information(value.node, "Dynamic type.")]
    }

    fn visit_unsupported_syntax(&mut self, value: &DynamicValue) -> Vec<NgRelatedInformation> {
        vec![make_related_information(
            value.node,
            "This syntax is not supported.",
        )]
    }
}

fn get_container_node(node: P<Node>) -> Option<P<Node>> {
    let mut current = Some(node);
    while let Some(curr) = current {
        match curr.kind() {
            Kind::ExpressionStatement
            | Kind::VariableStatement
            | Kind::ReturnStatement
            | Kind::IfStatement
            | Kind::SwitchStatement
            | Kind::DoStatement
            | Kind::WhileStatement
            | Kind::ForStatement
            | Kind::ForInStatement
            | Kind::ForOfStatement
            | Kind::ContinueStatement
            | Kind::BreakStatement
            | Kind::ThrowStatement
            | Kind::ObjectBindingPattern
            | Kind::ArrayBindingPattern => return Some(curr),
            _ => current = curr.parent(),
        }
    }
    get_source_file_of_node(node).map(|sf| sf.as_node())
}
