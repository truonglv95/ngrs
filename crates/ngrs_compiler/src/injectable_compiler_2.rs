//! Port of `@angular/compiler/src/injectable_compiler_2.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/injectable_compiler_2.ts`

use crate::output::output_ast::{
    ArrowFunctionExpr, DYNAMIC_TYPE, Expression, FnParam, Statement, Type, TypeModifier,
    expression_type, import_expr, import_expr_with_params, is_null, variable,
};
use crate::render3::r3_factory::{
    FactoryTarget, R3ConstructorFactoryMetadata, R3DelegatedFnOrClassMetadata,
    R3DependencyMetadata, R3ExpressionFactoryMetadata, R3FactoryDelegateType, R3FactoryDeps,
    R3FactoryMetadata, compile_factory_function,
};
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::{
    MaybeForwardRefExpression, R3CompiledExpression, R3Reference,
    convert_from_maybe_forward_ref_expression,
};
use crate::render3::view::util::DefinitionMap;

/// Metadata required to compile an `@Injectable` definition (`ɵprov`).
#[derive(Debug, Clone, PartialEq)]
pub struct R3InjectableMetadata {
    pub name: String,
    pub r#type: R3Reference,
    pub type_argument_count: usize,
    pub provided_in: MaybeForwardRefExpression,
    pub use_class: Option<MaybeForwardRefExpression>,
    pub use_factory: Option<Expression>,
    pub use_existing: Option<MaybeForwardRefExpression>,
    pub use_value: Option<MaybeForwardRefExpression>,
    pub deps: Option<Vec<R3DependencyMetadata>>,
}

/// Compiles a `ɵɵdefineInjectable({...})` expression from [`R3InjectableMetadata`].
pub fn compile_injectable(
    meta: &R3InjectableMetadata,
    resolve_forward_refs: bool,
) -> R3CompiledExpression {
    let factory_meta = R3ConstructorFactoryMetadata {
        name: meta.name.clone(),
        r#type: meta.r#type.clone(),
        type_argument_count: meta.type_argument_count,
        deps: R3FactoryDeps::Valid(Vec::new()),
        target: FactoryTarget::Injectable,
    };

    let (result_expr, result_stmts): (Expression, Vec<Statement>) =
        if let Some(use_class) = &meta.use_class {
            let use_class_on_self = use_class.expression.is_equivalent(&meta.r#type.value);
            if let Some(deps) = &meta.deps {
                let compiled = compile_factory_function(&R3FactoryMetadata::Delegated(
                    R3DelegatedFnOrClassMetadata {
                        base: factory_meta,
                        delegate: use_class.expression.clone(),
                        delegate_deps: deps.clone(),
                        delegate_type: R3FactoryDelegateType::Class,
                    },
                ));
                (compiled.expression, compiled.statements)
            } else if use_class_on_self {
                let compiled =
                    compile_factory_function(&R3FactoryMetadata::Constructor(factory_meta));
                (compiled.expression, compiled.statements)
            } else {
                (
                    delegate_to_factory(
                        &meta.r#type.value,
                        &use_class.expression,
                        resolve_forward_refs,
                    ),
                    Vec::new(),
                )
            }
        } else if let Some(use_factory) = &meta.use_factory {
            if let Some(deps) = &meta.deps {
                let compiled = compile_factory_function(&R3FactoryMetadata::Delegated(
                    R3DelegatedFnOrClassMetadata {
                        base: factory_meta,
                        delegate: use_factory.clone(),
                        delegate_deps: deps.clone(),
                        delegate_type: R3FactoryDelegateType::Function,
                    },
                ));
                (compiled.expression, compiled.statements)
            } else {
                (
                    Expression::ArrowFunction(ArrowFunctionExpr::new(
                        Vec::new(),
                        use_factory.clone().call_fn(Vec::new()),
                        Some(DYNAMIC_TYPE),
                        None,
                    )),
                    Vec::new(),
                )
            }
        } else if let Some(use_value) = &meta.use_value {
            let compiled = compile_factory_function(&R3FactoryMetadata::Expression(
                R3ExpressionFactoryMetadata {
                    base: factory_meta,
                    expression: use_value.expression.clone(),
                },
            ));
            (compiled.expression, compiled.statements)
        } else if let Some(use_existing) = &meta.use_existing {
            let compiled = compile_factory_function(&R3FactoryMetadata::Expression(
                R3ExpressionFactoryMetadata {
                    base: factory_meta,
                    expression: import_expr(Identifiers::inject())
                        .call_fn(vec![use_existing.expression.clone()]),
                },
            ));
            (compiled.expression, compiled.statements)
        } else {
            (
                delegate_to_factory(
                    &meta.r#type.value,
                    &meta.r#type.value,
                    resolve_forward_refs,
                ),
                Vec::new(),
            )
        };

    let mut injectable_props = DefinitionMap::new();
    injectable_props.set("token", Some(meta.r#type.value.clone()));
    injectable_props.set("factory", Some(result_expr));

    // Only generate `providedIn` property if it has a non-null value.
    if !is_null(&meta.provided_in.expression) {
        injectable_props.set(
            "providedIn",
            Some(convert_from_maybe_forward_ref_expression(&meta.provided_in)),
        );
    }

    let expression = import_expr(Identifiers::define_injectable()).call_fn_with_options(
        vec![injectable_props.to_literal_map_expr()],
        None,
        true,
        Vec::new(),
    );

    R3CompiledExpression {
        expression,
        r#type: create_injectable_type(&meta.r#type.r#type, meta.type_argument_count),
        statements: result_stmts,
    }
}

/// Creates the `ɵɵInjectableDeclaration<any>` output [`Type`].
pub fn create_injectable_type(_type: &Expression, _type_argument_count: usize) -> Type {
    expression_type(
        import_expr_with_params(
            Identifiers::injectable_declaration(),
            Some(vec![DYNAMIC_TYPE]),
            None,
        ),
        TypeModifier::None,
        None,
    )
}

/// Builds a factory delegation expression (`useType.ɵfac` or `(__ngFactoryType__) => ...`).
pub fn delegate_to_factory(
    r#type: &Expression,
    use_type: &Expression,
    unwrap_forward_refs: bool,
) -> Expression {
    if r#type.is_equivalent(use_type) {
        // The types are the same, so we can simply delegate directly to the type's factory.
        return use_type.clone().prop("ɵfac");
    }

    if !unwrap_forward_refs {
        return create_factory_function(use_type.clone());
    }

    let unwrapped_type =
        import_expr(Identifiers::resolve_forward_ref()).call_fn(vec![use_type.clone()]);
    create_factory_function(unwrapped_type)
}

fn create_factory_function(r#type: Expression) -> Expression {
    let param_name = "__ngFactoryType__";
    let t = FnParam::new(param_name, Some(DYNAMIC_TYPE));
    Expression::ArrowFunction(ArrowFunctionExpr::new(
        vec![t],
        r#type.prop("ɵfac").call_fn(vec![variable(param_name)]),
        Some(DYNAMIC_TYPE),
        None,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;
    use crate::output::output_ast::{NULL_EXPR, literal};
    use crate::render3::util::{ForwardRefHandling, create_may_be_forward_ref_expression};

    fn make_ref(name: &str) -> R3Reference {
        R3Reference {
            value: variable(name),
            r#type: variable(name),
        }
    }

    fn base_meta(name: &str, provided_in: MaybeForwardRefExpression) -> R3InjectableMetadata {
        R3InjectableMetadata {
            name: name.to_string(),
            r#type: make_ref(name),
            type_argument_count: 0,
            provided_in,
            use_class: None,
            use_factory: None,
            use_existing: None,
            use_value: None,
            deps: None,
        }
    }

    #[test]
    fn compiles_default_injectable_and_provided_in_forward_ref() {
        let emitter = JsEmitter::new();

        let simple = base_meta(
            "MyService",
            create_may_be_forward_ref_expression(NULL_EXPR, ForwardRefHandling::None),
        );
        let res = compile_injectable(&simple, false);
        assert_eq!(
            emitter.emit_expression(&res.expression),
            "i0.ɵɵdefineInjectable({token: MyService, factory: MyService.ɵfac})"
        );

        let fwd = base_meta(
            "ScopedService",
            create_may_be_forward_ref_expression(variable("LazyMod"), ForwardRefHandling::Unwrapped),
        );
        let res_fwd = compile_injectable(&fwd, false);
        assert_eq!(
            emitter.emit_expression(&res_fwd.expression),
            "i0.ɵɵdefineInjectable({token: ScopedService, factory: ScopedService.ɵfac, providedIn: i0.forwardRef(() => LazyMod)})"
        );
    }

    #[test]
    fn compiles_use_class_use_factory_use_value_and_use_existing() {
        let emitter = JsEmitter::new();
        let root = create_may_be_forward_ref_expression(literal("root"), ForwardRefHandling::None);

        // useClass without deps, different class, resolveForwardRefs = true
        let mut use_class_meta = base_meta("MyService", root.clone());
        use_class_meta.use_class = Some(create_may_be_forward_ref_expression(
            variable("AltService"),
            ForwardRefHandling::Wrapped,
        ));
        assert_eq!(
            emitter.emit_expression(&compile_injectable(&use_class_meta, true).expression),
            "i0.ɵɵdefineInjectable({token: MyService, factory: (__ngFactoryType__) => i0.resolveForwardRef(AltService).ɵfac(__ngFactoryType__), providedIn: 'root'})"
        );

        // useFactory without deps
        let mut use_factory_meta = base_meta("MyService", root.clone());
        use_factory_meta.use_factory = Some(variable("createService"));
        assert_eq!(
            emitter.emit_expression(&compile_injectable(&use_factory_meta, false).expression),
            "i0.ɵɵdefineInjectable({token: MyService, factory: () => createService(), providedIn: 'root'})"
        );

        // useValue
        let mut use_value_meta = base_meta("MyToken", root.clone());
        use_value_meta.use_value = Some(create_may_be_forward_ref_expression(
            literal(42),
            ForwardRefHandling::None,
        ));
        assert_eq!(
            emitter.emit_expression(&compile_injectable(&use_value_meta, false).expression),
            "i0.ɵɵdefineInjectable({token: MyToken, factory: function MyToken_Factory(__ngFactoryType__) {\n  let __ngConditionalFactory__ = null;\n  if (__ngFactoryType__) {\n    (__ngConditionalFactory__ = new (__ngFactoryType__ || MyToken)());\n  } else {\n    /* @ts-ignore */\n    (__ngConditionalFactory__ = 42);\n  }\n  return __ngConditionalFactory__;\n}, providedIn: 'root'})"
        );

        // useExisting
        let mut use_existing_meta = base_meta("AliasService", root);
        use_existing_meta.use_existing = Some(create_may_be_forward_ref_expression(
            variable("ExistingService"),
            ForwardRefHandling::None,
        ));
        assert_eq!(
            emitter.emit_expression(&compile_injectable(&use_existing_meta, false).expression),
            "i0.ɵɵdefineInjectable({token: AliasService, factory: function AliasService_Factory(__ngFactoryType__) {\n  let __ngConditionalFactory__ = null;\n  if (__ngFactoryType__) {\n    (__ngConditionalFactory__ = new (__ngFactoryType__ || AliasService)());\n  } else {\n    /* @ts-ignore */\n    (__ngConditionalFactory__ = i0.ɵɵinject(ExistingService));\n  }\n  return __ngConditionalFactory__;\n}, providedIn: 'root'})"
        );
    }
}
