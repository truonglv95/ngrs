//! Partial `NgModule` declaration compiler (`ɵɵngDeclareNgModule`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/ng_module.ts`

use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::r3_module_compiler::{R3NgModuleMetadata, create_ng_module_type};
use crate::render3::util::{R3CompiledExpression, refs_to_array};
use crate::render3::view::util::DefinitionMap;

const MINIMUM_PARTIAL_LINKER_VERSION: &str = "14.0.0";

/// Compiles `ɵɵngDeclareNgModule({...})` from [`R3NgModuleMetadata`].
pub fn compile_declare_ng_module_from_metadata(meta: &R3NgModuleMetadata) -> R3CompiledExpression {
    let definition_map = create_ng_module_definition_map(meta);

    let expression =
        o::import_expr(R3::declare_ng_module()).call_fn(vec![definition_map.to_literal_map_expr()]);
    let r#type = o::Type::Expression(create_ng_module_type(meta));

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

fn create_ng_module_definition_map(meta: &R3NgModuleMetadata) -> DefinitionMap {
    let global = match meta {
        R3NgModuleMetadata::Global(g) => g,
        R3NgModuleMetadata::Local(_) => {
            panic!("Invalid path! Local compilation mode should not get into the partial compilation path");
        }
        R3NgModuleMetadata::Isolated(_) => {
            panic!(
                "Invalid path! Isolated compilation mode should not get into the partial compilation path"
            );
        }
    };

    let mut definition_map = DefinitionMap::new();
    definition_map.set("minVersion", Some(o::literal(MINIMUM_PARTIAL_LINKER_VERSION)));
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("ngImport", Some(o::import_expr(R3::core())));
    definition_map.set("type", Some(global.common.r#type.value.clone()));

    if !global.bootstrap.is_empty() {
        definition_map.set(
            "bootstrap",
            Some(refs_to_array(&global.bootstrap, global.contains_forward_decls)),
        );
    }

    if !global.declarations.is_empty() {
        definition_map.set(
            "declarations",
            Some(refs_to_array(
                &global.declarations,
                global.contains_forward_decls,
            )),
        );
    }

    if !global.imports.is_empty() {
        definition_map.set(
            "imports",
            Some(refs_to_array(&global.imports, global.contains_forward_decls)),
        );
    }

    if !global.exports.is_empty() {
        definition_map.set(
            "exports",
            Some(refs_to_array(&global.exports, global.contains_forward_decls)),
        );
    }

    if let Some(schemas) = global.common.schemas.as_deref().filter(|s| !s.is_empty()) {
        definition_map.set(
            "schemas",
            Some(o::literal_arr(
                schemas.iter().map(|r| r.value.clone()).collect(),
            )),
        );
    }

    if let Some(id) = &global.common.id {
        definition_map.set("id", Some(id.clone()));
    }

    definition_map
}
