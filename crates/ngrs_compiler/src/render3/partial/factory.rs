//! Partial factory declaration compiler (`ɵɵngDeclareFactory`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/factory.ts`

use crate::output::output_ast as o;
use crate::render3::r3_factory::{FactoryTarget, R3FactoryMetadata, create_factory_type};
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::util::R3CompiledExpression;
use crate::render3::view::util::DefinitionMap;

use super::util::compile_dependencies;

const MINIMUM_PARTIAL_LINKER_VERSION: &str = "12.0.0";

/// Compiles `ɵɵngDeclareFactory({...})` from [`R3FactoryMetadata`].
pub fn compile_declare_factory_function(meta: &R3FactoryMetadata) -> R3CompiledExpression {
    let base = meta.base();
    let mut definition_map = DefinitionMap::new();
    definition_map.set("minVersion", Some(o::literal(MINIMUM_PARTIAL_LINKER_VERSION)));
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("ngImport", Some(o::import_expr(R3::core())));
    definition_map.set("type", Some(base.r#type.value.clone()));
    definition_map.set("deps", Some(compile_dependencies(&base.deps)));

    let target_name = match base.target {
        FactoryTarget::Directive => "Directive",
        FactoryTarget::Component => "Component",
        FactoryTarget::Injectable => "Injectable",
        FactoryTarget::Pipe => "Pipe",
        FactoryTarget::NgModule => "NgModule",
        FactoryTarget::Service => "Service",
    };
    definition_map.set(
        "target",
        Some(o::import_expr(R3::factory_target()).prop(target_name)),
    );

    R3CompiledExpression {
        expression: o::import_expr(R3::declare_factory())
            .call_fn(vec![definition_map.to_literal_map_expr()]),
        statements: Vec::new(),
        r#type: create_factory_type(meta),
    }
}
