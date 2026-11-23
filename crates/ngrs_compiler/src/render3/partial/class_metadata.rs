//! Partial class metadata declaration compiler (`ɵɵngDeclareClassMetadata`, `ɵɵngDeclareClassMetadataAsync`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/class_metadata.ts`

use crate::output::output_ast as o;
use crate::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, compile_component_metadata_async_resolver, compile_ctor_parameters,
};
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::view::api::R3DeferPerComponentDependency;
use crate::render3::view::util::DefinitionMap;

const MINIMUM_PARTIAL_LINKER_VERSION: &str = "12.0.0";
const MINIMUM_PARTIAL_LINKER_DEFER_SUPPORT_VERSION: &str = "18.0.0";

/// Compiles `ɵɵngDeclareClassMetadata({...})` from [`R3ClassMetadata`].
pub fn compile_declare_class_metadata(metadata: &R3ClassMetadata) -> o::Expression {
    let mut definition_map = DefinitionMap::new();
    definition_map.set("minVersion", Some(o::literal(MINIMUM_PARTIAL_LINKER_VERSION)));
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("ngImport", Some(o::import_expr(R3::core())));
    definition_map.set("type", Some(metadata.r#type.clone()));
    definition_map.set("decorators", Some(metadata.decorators.clone()));
    // Omit `ctorParameters` completely when `None` (rather than emitting `null`).
    let ctor_params = metadata
        .ctor_parameters
        .as_ref()
        .map(|cp| compile_ctor_parameters(Some(cp), false));
    definition_map.set("ctorParameters", ctor_params);
    definition_map.set("propDecorators", metadata.prop_decorators.clone());

    o::import_expr(R3::declare_class_metadata()).call_fn(vec![definition_map.to_literal_map_expr()])
}

/// Compiles `ɵɵngDeclareClassMetadataAsync({...})` when deferred dependencies are present,
/// falling back to [`compile_declare_class_metadata`] otherwise.
pub fn compile_component_declare_class_metadata(
    metadata: &R3ClassMetadata,
    dependencies: Option<&[R3DeferPerComponentDependency]>,
) -> o::Expression {
    let Some(dependencies) = dependencies.filter(|deps| !deps.is_empty()) else {
        return compile_declare_class_metadata(metadata);
    };

    let mut definition_map = DefinitionMap::new();
    let mut callback_return_map = DefinitionMap::new();
    callback_return_map.set("decorators", Some(metadata.decorators.clone()));
    callback_return_map.set(
        "ctorParameters",
        Some(compile_ctor_parameters(
            metadata.ctor_parameters.as_ref(),
            false,
        )),
    );
    callback_return_map.set(
        "propDecorators",
        Some(
            metadata
                .prop_decorators
                .clone()
                .unwrap_or(o::NULL_EXPR),
        ),
    );

    definition_map.set(
        "minVersion",
        Some(o::literal(MINIMUM_PARTIAL_LINKER_DEFER_SUPPORT_VERSION)),
    );
    definition_map.set("version", Some(o::literal("0.0.0-PLACEHOLDER")));
    definition_map.set("ngImport", Some(o::import_expr(R3::core())));
    definition_map.set("type", Some(metadata.r#type.clone()));
    definition_map.set(
        "resolveDeferredDeps",
        Some(o::Expression::ArrowFunction(
            compile_component_metadata_async_resolver(dependencies),
        )),
    );
    let params: Vec<o::FnParam> = dependencies
        .iter()
        .map(|dep| o::FnParam::new(&dep.symbol_name, Some(o::DYNAMIC_TYPE)))
        .collect();
    definition_map.set(
        "resolveMetadata",
        Some(o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
            params,
            callback_return_map.to_literal_map_expr(),
            Some(o::DYNAMIC_TYPE),
            None,
        ))),
    );

    o::import_expr(R3::declare_class_metadata_async())
        .call_fn(vec![definition_map.to_literal_map_expr()])
}
