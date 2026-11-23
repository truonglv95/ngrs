//! Partial service declaration compiler (`ɵɵngDeclareService`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/service.ts`

use crate::injectable_compiler_2::create_injectable_type;
use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::util::R3CompiledExpression;
use crate::render3::view::util::DefinitionMap;
use crate::service_compiler::R3ServiceMetadata;

const MINIMUM_PARTIAL_LINKER_VERSION: &str = "22.0.0";

/// Compiles `ɵɵngDeclareService({...})` from [`R3ServiceMetadata`].
pub fn compile_declare_service_from_metadata(meta: &R3ServiceMetadata) -> R3CompiledExpression {
    let definition_map = create_service_definition_map(meta);

    let expression =
        o::import_expr(R3::declare_service()).call_fn(vec![definition_map.to_literal_map_expr()]);
    let r#type = create_injectable_type(&meta.r#type.r#type, meta.type_argument_count);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

fn create_service_definition_map(meta: &R3ServiceMetadata) -> DefinitionMap {
    let mut definition_map = DefinitionMap::new();

    definition_map.set("minVersion", Some(o::literal(MINIMUM_PARTIAL_LINKER_VERSION)));
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("ngImport", Some(o::import_expr(R3::core())));
    definition_map.set("type", Some(meta.r#type.value.clone()));

    if meta.auto_provided == Some(false) {
        definition_map.set("autoProvided", Some(o::literal(false)));
    }

    if let Some(factory) = &meta.factory {
        definition_map.set("factory", Some(factory.clone()));
    }

    definition_map
}
