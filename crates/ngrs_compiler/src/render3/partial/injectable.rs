//! Partial injectable declaration compiler (`ɵɵngDeclareInjectable`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/injectable.ts`

use crate::injectable_compiler_2::{R3InjectableMetadata, create_injectable_type};
use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::util::{R3CompiledExpression, convert_from_maybe_forward_ref_expression};
use crate::render3::view::util::DefinitionMap;

use super::util::compile_dependency;

const MINIMUM_PARTIAL_LINKER_VERSION: &str = "12.0.0";

/// Compiles `ɵɵngDeclareInjectable({...})` from [`R3InjectableMetadata`].
pub fn compile_declare_injectable_from_metadata(
    meta: &R3InjectableMetadata,
) -> R3CompiledExpression {
    let definition_map = create_injectable_definition_map(meta);

    let expression = o::import_expr(R3::declare_injectable())
        .call_fn(vec![definition_map.to_literal_map_expr()]);
    let r#type = create_injectable_type(&meta.r#type.r#type, meta.type_argument_count);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

fn create_injectable_definition_map(meta: &R3InjectableMetadata) -> DefinitionMap {
    let mut definition_map = DefinitionMap::new();

    definition_map.set("minVersion", Some(o::literal(MINIMUM_PARTIAL_LINKER_VERSION)));
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("ngImport", Some(o::import_expr(R3::core())));
    definition_map.set("type", Some(meta.r#type.value.clone()));

    let provided_in = convert_from_maybe_forward_ref_expression(&meta.provided_in);
    if !o::is_null(&provided_in) {
        definition_map.set("providedIn", Some(provided_in));
    }

    if let Some(use_class) = &meta.use_class {
        definition_map.set(
            "useClass",
            Some(convert_from_maybe_forward_ref_expression(use_class)),
        );
    }
    if let Some(use_existing) = &meta.use_existing {
        definition_map.set(
            "useExisting",
            Some(convert_from_maybe_forward_ref_expression(use_existing)),
        );
    }
    if let Some(use_value) = &meta.use_value {
        definition_map.set(
            "useValue",
            Some(convert_from_maybe_forward_ref_expression(use_value)),
        );
    }
    if let Some(use_factory) = &meta.use_factory {
        definition_map.set("useFactory", Some(use_factory.clone()));
    }
    if let Some(deps) = &meta.deps {
        definition_map.set(
            "deps",
            Some(o::literal_arr(
                deps.iter()
                    .map(|d| o::Expression::LiteralMap(compile_dependency(d)))
                    .collect(),
            )),
        );
    }

    definition_map
}
