//! Generation of `.d.ts` coercion fields (`static ngAcceptInputType_<prop>: ...`) for `@Input`s
//! with `transform` functions (`compile_input_transform_fields`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/input_transforms.ts`.

use ngrs_compiler::output::output_ast::{
    Expression, TypeModifier, WrappedNodeExpr, expression_type, transplanted_type,
};
use ngrs_compiler::property_mapping::ClassPropertyMapping;

use crate::metadata::InputMapping;
use crate::transform::CompileResult;

/// Generates type-only static fields (`ngAcceptInputType_<classPropertyName>`) to add to `.d.ts`
/// class declarations for decorator `@Input`s configured with a `transform` function.
///
/// Mirrors `compileInputTransformFields` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/input_transforms.ts`.
pub fn compile_input_transform_fields(
    inputs: &ClassPropertyMapping<InputMapping>,
) -> Vec<CompileResult> {
    let mut extra_fields = Vec::new();

    for input in inputs {
        if let Some(transform) = &input.transform {
            let field_type = if transform.r#type.synthetic {
                expression_type(
                    Expression::WrappedNode(WrappedNodeExpr::new(transform.r#type.node)),
                    TypeModifier::None,
                    None,
                )
            } else {
                transplanted_type(transform.r#type.clone(), TypeModifier::None)
            };

            extra_fields.push(CompileResult::type_only(
                format!("ngAcceptInputType_{}", input.class_property_name),
                field_type,
            ));
        }
    }

    extra_fields
}
