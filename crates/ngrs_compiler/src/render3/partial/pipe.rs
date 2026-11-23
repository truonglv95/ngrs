//! Partial pipe declaration compiler (`ɵɵngDeclarePipe`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/pipe.ts`

use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::r3_pipe_compiler::{R3PipeMetadata, create_pipe_type};
use crate::render3::util::R3CompiledExpression;
use crate::render3::view::util::DefinitionMap;

const MINIMUM_PARTIAL_LINKER_VERSION: &str = "14.0.0";

/// Compiles `ɵɵngDeclarePipe({...})` from [`R3PipeMetadata`].
pub fn compile_declare_pipe_from_metadata(meta: &R3PipeMetadata) -> R3CompiledExpression {
    let definition_map = create_pipe_definition_map(meta);

    let expression =
        o::import_expr(R3::declare_pipe()).call_fn(vec![definition_map.to_literal_map_expr()]);
    let r#type = create_pipe_type(meta);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

fn create_pipe_definition_map(meta: &R3PipeMetadata) -> DefinitionMap {
    let mut definition_map = DefinitionMap::new();

    definition_map.set("minVersion", Some(o::literal(MINIMUM_PARTIAL_LINKER_VERSION)));
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("ngImport", Some(o::import_expr(R3::core())));
    definition_map.set("type", Some(meta.r#type.value.clone()));
    definition_map.set("isStandalone", Some(o::literal(meta.is_standalone)));
    definition_map.set(
        "name",
        Some(o::literal(meta.pipe_name.as_deref().unwrap_or(&meta.name))),
    );

    if !meta.pure {
        definition_map.set("pure", Some(o::literal(false)));
    }

    definition_map
}
