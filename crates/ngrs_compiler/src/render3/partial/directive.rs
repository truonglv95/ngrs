//! Partial directive declaration compiler (`ɵɵngDeclareDirective`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/directive.ts`

use indexmap::IndexMap;

use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::util::{
    R3CompiledExpression, convert_from_maybe_forward_ref_expression, generate_forward_ref,
    is_unsafe_object_key,
};
use crate::render3::view::api::{
    R3DirectiveMetadata, R3HostDirectiveMetadata, R3HostMetadata, R3InputMetadata, R3QueryMetadata,
    R3QueryPredicate,
};
use crate::render3::view::compiler::{
    create_directive_type, create_host_directives_mapping_array,
};
use crate::render3::view::util::{
    DefinitionMap, DirectiveBindingEntry, as_literal,
    conditionally_create_directive_binding_literal,
};

use super::util::to_optional_literal_map;

/// Compiles `ɵɵngDeclareDirective({...})` from [`R3DirectiveMetadata`].
pub fn compile_declare_directive_from_metadata(meta: &R3DirectiveMetadata) -> R3CompiledExpression {
    let definition_map = create_directive_definition_map(meta);
    let expression =
        o::import_expr(R3::declare_directive()).call_fn(vec![definition_map.to_literal_map_expr()]);
    let r#type = create_directive_type(meta);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

/// Gathers the partial declaration fields for a directive into a [`DefinitionMap`] (reused by
/// partial component compilation).
pub fn create_directive_definition_map(meta: &R3DirectiveMetadata) -> DefinitionMap {
    let mut definition_map = DefinitionMap::new();
    let min_version = get_minimum_version_for_partial_output(meta);

    definition_map.set("minVersion", Some(o::literal(min_version)));
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("type", Some(meta.r#type.value.clone()));
    definition_map.set("isStandalone", Some(o::literal(meta.is_standalone)));

    if let Some(selector) = &meta.selector {
        definition_map.set("selector", Some(o::literal(selector.as_str())));
    }

    let inputs_expr = if needs_new_input_partial_output(meta) {
        create_inputs_partial_metadata(&meta.inputs)
    } else {
        legacy_inputs_partial_metadata(&meta.inputs)
    };
    definition_map.set("inputs", inputs_expr);

    let output_entries: IndexMap<String, DirectiveBindingEntry> = meta
        .outputs
        .iter()
        .map(|(k, v)| (k.clone(), DirectiveBindingEntry::PublicName(v.clone())))
        .collect();
    definition_map.set(
        "outputs",
        conditionally_create_directive_binding_literal(&output_entries, false),
    );

    definition_map.set(
        "host",
        compile_host_metadata(&meta.host).map(o::Expression::LiteralMap),
    );

    definition_map.set("providers", meta.providers.clone());

    if !meta.queries.is_empty() {
        definition_map.set(
            "queries",
            Some(o::literal_arr(
                meta.queries
                    .iter()
                    .map(|q| o::Expression::LiteralMap(compile_query(q)))
                    .collect(),
            )),
        );
    }

    if !meta.view_queries.is_empty() {
        definition_map.set(
            "viewQueries",
            Some(o::literal_arr(
                meta.view_queries
                    .iter()
                    .map(|q| o::Expression::LiteralMap(compile_query(q)))
                    .collect(),
            )),
        );
    }

    if let Some(export_as) = &meta.export_as {
        definition_map.set("exportAs", Some(as_literal(export_as.clone())));
    }

    if meta.uses_inheritance {
        definition_map.set("usesInheritance", Some(o::literal(true)));
    }

    if meta.lifecycle.uses_on_changes {
        definition_map.set("usesOnChanges", Some(o::literal(true)));
    }

    if let Some(control_create) = &meta.control_create {
        let pass_through = match &control_create.pass_through_input {
            Some(input) => o::literal(input.as_str()),
            None => o::NULL_EXPR,
        };
        definition_map.set(
            "controlCreate",
            Some(o::literal_map(vec![(
                "passThroughInput".to_string(),
                pass_through,
                false,
            )])),
        );
    }

    if let Some(host_directives) = meta.host_directives.as_deref().filter(|hd| !hd.is_empty()) {
        definition_map.set(
            "hostDirectives",
            Some(o::Expression::LiteralArray(create_host_directives(
                host_directives,
            ))),
        );
    }

    definition_map.set("ngImport", Some(o::import_expr(R3::core())));

    definition_map
}

fn get_minimum_version_for_partial_output(meta: &R3DirectiveMetadata) -> &'static str {
    let mut min_version = "14.0.0";

    if meta
        .inputs
        .values()
        .any(|input| input.transform_function.is_some())
    {
        min_version = "16.1.0";
    }

    if needs_new_input_partial_output(meta) {
        min_version = "17.1.0";
    }

    if meta.queries.iter().any(|q| q.is_signal) || meta.view_queries.iter().any(|q| q.is_signal) {
        min_version = "17.2.0";
    }

    min_version
}

fn needs_new_input_partial_output(meta: &R3DirectiveMetadata) -> bool {
    meta.inputs.values().any(|input| input.is_signal)
}

fn compile_query(query: &R3QueryMetadata) -> o::LiteralMapExpr {
    let mut meta = DefinitionMap::new();
    meta.set(
        "propertyName",
        Some(o::literal(query.property_name.as_str())),
    );
    if query.first {
        meta.set("first", Some(o::literal(true)));
    }
    let predicate_expr = match &query.predicate {
        R3QueryPredicate::Selectors(selectors) => as_literal(selectors.clone()),
        R3QueryPredicate::Expression(maybe) => convert_from_maybe_forward_ref_expression(maybe),
    };
    meta.set("predicate", Some(predicate_expr));

    if !query.emit_distinct_changes_only {
        meta.set("emitDistinctChangesOnly", Some(o::literal(false)));
    }
    if query.descendants {
        meta.set("descendants", Some(o::literal(true)));
    }
    meta.set("read", query.read.clone());
    if query.r#static {
        meta.set("static", Some(o::literal(true)));
    }
    if query.is_signal {
        meta.set("isSignal", Some(o::literal(true)));
    }
    meta.to_literal_map()
}

fn compile_host_metadata(meta: &R3HostMetadata) -> Option<o::LiteralMapExpr> {
    let mut host_metadata = DefinitionMap::new();
    host_metadata.set(
        "attributes",
        to_optional_literal_map(&meta.attributes, Clone::clone).map(o::Expression::LiteralMap),
    );
    host_metadata.set(
        "listeners",
        to_optional_literal_map(&meta.listeners, |v| o::literal(v.as_str()))
            .map(o::Expression::LiteralMap),
    );
    host_metadata.set(
        "properties",
        to_optional_literal_map(&meta.properties, |v| o::literal(v.as_str()))
            .map(o::Expression::LiteralMap),
    );

    if let Some(style_attr) = meta
        .special_attributes
        .style_attr
        .as_deref()
        .filter(|s| !s.is_empty())
    {
        host_metadata.set("styleAttribute", Some(o::literal(style_attr)));
    }
    if let Some(class_attr) = meta
        .special_attributes
        .class_attr
        .as_deref()
        .filter(|s| !s.is_empty())
    {
        host_metadata.set("classAttribute", Some(o::literal(class_attr)));
    }

    if !host_metadata.values.is_empty() {
        Some(host_metadata.to_literal_map())
    } else {
        None
    }
}

fn create_host_directives(host_directives: &[R3HostDirectiveMetadata]) -> o::LiteralArrayExpr {
    let expressions: Vec<o::Expression> = host_directives
        .iter()
        .map(|current| {
            let dir_expr = if current.is_forward_reference {
                generate_forward_ref(current.directive.r#type.clone())
            } else {
                current.directive.r#type.clone()
            };
            let mut keys = vec![("directive".to_string(), dir_expr, false)];

            if let Some(inputs) = &current.inputs
                && let Some(inputs_literal) = create_host_directives_mapping_array(inputs)
            {
                keys.push((
                    "inputs".to_string(),
                    o::Expression::LiteralArray(inputs_literal),
                    false,
                ));
            }
            if let Some(outputs) = &current.outputs
                && let Some(outputs_literal) = create_host_directives_mapping_array(outputs)
            {
                keys.push((
                    "outputs".to_string(),
                    o::Expression::LiteralArray(outputs_literal),
                    false,
                ));
            }

            o::literal_map(keys)
        })
        .collect();

    o::LiteralArrayExpr::new(expressions, None, None)
}

fn create_inputs_partial_metadata(inputs: &IndexMap<String, R3InputMetadata>) -> Option<o::Expression> {
    if inputs.is_empty() {
        return None;
    }

    let entries = inputs
        .iter()
        .map(|(declared_name, value)| {
            let inner = o::literal_map(vec![
                (
                    "classPropertyName".to_string(),
                    as_literal(value.class_property_name.as_str()),
                    false,
                ),
                (
                    "publicName".to_string(),
                    as_literal(value.binding_property_name.as_str()),
                    false,
                ),
                ("isSignal".to_string(), as_literal(value.is_signal), false),
                ("isRequired".to_string(), as_literal(value.required), false),
                (
                    "transformFunction".to_string(),
                    value
                        .transform_function
                        .clone()
                        .unwrap_or(o::NULL_EXPR),
                    false,
                ),
            ]);
            (declared_name.clone(), inner, is_unsafe_object_key(declared_name))
        })
        .collect();

    Some(o::literal_map(entries))
}

fn legacy_inputs_partial_metadata(inputs: &IndexMap<String, R3InputMetadata>) -> Option<o::Expression> {
    if inputs.is_empty() {
        return None;
    }

    let entries = inputs
        .iter()
        .map(|(declared_name, value)| {
            let public_name = value.binding_property_name.as_str();
            let different_declaring_name = public_name != declared_name;
            let result = if different_declaring_name || value.transform_function.is_some() {
                let mut values = vec![as_literal(public_name), as_literal(declared_name.as_str())];
                if let Some(transform_fn) = &value.transform_function {
                    values.push(transform_fn.clone());
                }
                o::literal_arr(values)
            } else {
                as_literal(public_name)
            };
            (
                declared_name.clone(),
                result,
                is_unsafe_object_key(declared_name),
            )
        })
        .collect();

    Some(o::literal_map(entries))
}
