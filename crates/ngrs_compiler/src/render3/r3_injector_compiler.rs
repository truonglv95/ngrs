//! Port of `@angular/compiler/src/render3/r3_injector_compiler.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_injector_compiler.ts`

use crate::output::output_ast::{
    Expression, Type, TypeModifier, expression_type, import_expr, import_expr_with_params,
    literal_arr,
};
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::{R3CompiledExpression, R3Reference};
use crate::render3::view::util::DefinitionMap;

/// Metadata required to compile an injector definition (`ɵinj`).
#[derive(Debug, Clone, PartialEq)]
pub struct R3InjectorMetadata {
    pub name: String,
    pub r#type: R3Reference,
    pub providers: Option<Expression>,
    pub imports: Vec<Expression>,
}

/// Compiles a `ɵɵdefineInjector({...})` expression from [`R3InjectorMetadata`].
pub fn compile_injector(meta: &R3InjectorMetadata) -> R3CompiledExpression {
    let mut definition_map = DefinitionMap::new();

    if let Some(providers) = &meta.providers {
        definition_map.set("providers", Some(providers.clone()));
    }

    if !meta.imports.is_empty() {
        definition_map.set("imports", Some(literal_arr(meta.imports.clone())));
    }

    let expression = import_expr(Identifiers::define_injector()).call_fn_with_options(
        vec![definition_map.to_literal_map_expr()],
        None,
        true,
        Vec::new(),
    );
    let r#type = create_injector_type(meta);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

/// Creates the `ɵɵInjectorDeclaration<...>` output [`Type`] for [`R3InjectorMetadata`].
pub fn create_injector_type(meta: &R3InjectorMetadata) -> Type {
    expression_type(
        import_expr_with_params(
            Identifiers::injector_declaration(),
            Some(vec![expression_type(
                meta.r#type.r#type.clone(),
                TypeModifier::None,
                None,
            )]),
            None,
        ),
        TypeModifier::None,
        None,
    )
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
    fn compiles_empty_injector() {
        let meta = R3InjectorMetadata {
            name: "AppModule".to_string(),
            r#type: make_ref("AppModule"),
            providers: None,
            imports: Vec::new(),
        };
        let compiled = compile_injector(&meta);
        assert!(compiled.statements.is_empty());
        assert_eq!(
            JsEmitter::new().emit_expression(&compiled.expression),
            "i0.ɵɵdefineInjector({})"
        );
    }

    #[test]
    fn compiles_injector_with_providers_and_imports() {
        let meta = R3InjectorMetadata {
            name: "AppModule".to_string(),
            r#type: make_ref("AppModule"),
            providers: Some(literal_arr(vec![variable("MyService")])),
            imports: vec![variable("CommonModule"), variable("RouterModule")],
        };
        let compiled = compile_injector(&meta);
        assert_eq!(
            JsEmitter::new().emit_expression(&compiled.expression),
            "i0.ɵɵdefineInjector({providers: [MyService], imports: [CommonModule, RouterModule]})"
        );
    }
}
