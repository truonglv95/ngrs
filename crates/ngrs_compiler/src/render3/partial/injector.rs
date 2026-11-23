//! Partial injector declaration compiler (`ɵɵngDeclareInjector`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/injector.ts`

use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::r3_injector_compiler::{R3InjectorMetadata, create_injector_type};
use crate::render3::util::R3CompiledExpression;
use crate::render3::view::util::DefinitionMap;

const MINIMUM_PARTIAL_LINKER_VERSION: &str = "12.0.0";

/// Compiles `ɵɵngDeclareInjector({...})` from [`R3InjectorMetadata`].
pub fn compile_declare_injector_from_metadata(meta: &R3InjectorMetadata) -> R3CompiledExpression {
    let definition_map = create_injector_definition_map(meta);

    let expression =
        o::import_expr(R3::declare_injector()).call_fn(vec![definition_map.to_literal_map_expr()]);
    let r#type = create_injector_type(meta);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

fn create_injector_definition_map(meta: &R3InjectorMetadata) -> DefinitionMap {
    let mut definition_map = DefinitionMap::new();

    definition_map.set("minVersion", Some(o::literal(MINIMUM_PARTIAL_LINKER_VERSION)));
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("ngImport", Some(o::import_expr(R3::core())));
    definition_map.set("type", Some(meta.r#type.value.clone()));
    definition_map.set("providers", meta.providers.clone());
    if !meta.imports.is_empty() {
        definition_map.set("imports", Some(o::literal_arr(meta.imports.clone())));
    }

    definition_map
}
