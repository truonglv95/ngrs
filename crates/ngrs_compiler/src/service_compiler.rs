//! Port of `@angular/compiler/src/service_compiler.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/service_compiler.ts`

use crate::injectable_compiler_2::{create_injectable_type, delegate_to_factory};
use crate::output::output_ast::{
    ArrowFunctionExpr, DYNAMIC_TYPE, Expression, import_expr, literal,
};
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::{R3CompiledExpression, R3Reference};
use crate::render3::view::util::DefinitionMap;

/// Metadata required to compile a `ɵɵdefineService({...})` declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct R3ServiceMetadata {
    pub name: String,
    pub r#type: R3Reference,
    pub type_argument_count: usize,
    pub auto_provided: Option<bool>,
    pub factory: Option<Expression>,
}

/// Compiles a `ɵɵdefineService({...})` expression from [`R3ServiceMetadata`].
pub fn compile_service(
    meta: &R3ServiceMetadata,
    resolve_forward_refs: bool,
) -> R3CompiledExpression {
    let mut def = DefinitionMap::new();
    def.set("token", Some(meta.r#type.value.clone()));

    let factory_expr = match &meta.factory {
        None => delegate_to_factory(
            &meta.r#type.value,
            &meta.r#type.value,
            resolve_forward_refs,
        ),
        Some(factory) => Expression::ArrowFunction(ArrowFunctionExpr::new(
            Vec::new(),
            factory.clone().call_fn(Vec::new()),
            Some(DYNAMIC_TYPE),
            None,
        )),
    };
    def.set("factory", Some(factory_expr));

    // Only generate `autoProvided` property if it's different from the default (`true`).
    if meta.auto_provided == Some(false) {
        def.set("autoProvided", Some(literal(false)));
    }

    let expression = import_expr(Identifiers::define_service()).call_fn_with_options(
        vec![def.to_literal_map_expr()],
        None,
        true,
        Vec::new(),
    );

    R3CompiledExpression {
        expression,
        r#type: create_injectable_type(&meta.r#type.r#type, meta.type_argument_count),
        statements: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;
    use crate::output::output_ast::variable;

    fn make_ref(name: &str) -> R3Reference {
        R3Reference {
            value: variable(name),
            r#type: variable(name),
        }
    }

    #[test]
    fn compiles_default_auto_provided_service() {
        let meta = R3ServiceMetadata {
            name: "AuthService".to_string(),
            r#type: make_ref("AuthService"),
            type_argument_count: 0,
            auto_provided: None,
            factory: None,
        };
        let compiled = compile_service(&meta, false);
        assert!(compiled.statements.is_empty());
        assert_eq!(
            JsEmitter::new().emit_expression(&compiled.expression),
            "i0.ɵɵdefineService({token: AuthService, factory: AuthService.ɵfac})"
        );
    }

    #[test]
    fn compiles_custom_factory_and_non_auto_provided_service() {
        let meta = R3ServiceMetadata {
            name: "ManualService".to_string(),
            r#type: make_ref("ManualService"),
            type_argument_count: 0,
            auto_provided: Some(false),
            factory: Some(variable("makeManualService")),
        };
        let compiled = compile_service(&meta, false);
        assert_eq!(
            JsEmitter::new().emit_expression(&compiled.expression),
            "i0.ɵɵdefineService({token: ManualService, factory: () => makeManualService(), autoProvided: false})"
        );
    }
}
