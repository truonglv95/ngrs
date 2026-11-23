//! Port of `@angular/compiler/src/render3/r3_class_metadata_compiler.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_class_metadata_compiler.ts`

use indexmap::IndexMap;

use crate::output::output_ast::{
    ArrowFunctionExpr, DYNAMIC_TYPE, DynamicImportExpr, Expression, FnParam, LiteralMapEntry,
    LiteralMapExpr, LiteralMapPropertyAssignment, LiteralValue, NULL_EXPR, import_expr, literal,
    literal_arr, variable,
};
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::{dev_only_guarded_expression, ts_ignore_comment};
use crate::render3::view::api::R3DeferPerComponentDependency;

/// Callback signature for compiling [`R3ClassMetadata`] into an output [`Expression`].
pub type CompileClassMetadataFn = fn(&R3ClassMetadata) -> Expression;

/// A single constructor parameter captured in the `ctorParameters` callback of `setClassMetadata`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3ClassMetadataCtorParameter {
    /// An expression referring to the parameter's type in a value position, or `None` if the type
    /// cannot be referenced at runtime (`None` is emitted as `undefined`).
    pub r#type: Option<Expression>,

    /// An expression representing the Angular decorators applied on the parameter, or `None` if it
    /// has no decorators (`None` omits the `decorators` key).
    pub decorators: Option<Expression>,

    /// Whether to guard `type` with a `@ts-ignore` comment.
    pub suppress_type_errors: bool,
}

/// Representation of `ctorParameters` on [`R3ClassMetadata`]: either structured parameters or a
/// pre-built callback expression.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum R3CtorParameters {
    Params(Vec<R3ClassMetadataCtorParameter>),
    Expr(Expression),
}

/// Metadata of a class capturing its original Angular decorators so `TestBed` APIs can recompile
/// the class with overrides applied.
#[derive(Debug, Clone, PartialEq)]
pub struct R3ClassMetadata {
    /// The class type for which metadata is captured.
    pub r#type: Expression,

    /// An expression representing the Angular decorators applied on the class.
    pub decorators: Expression,

    /// The Angular decorators applied to constructor parameters, or `None` if there is no
    /// constructor.
    pub ctor_parameters: Option<R3CtorParameters>,

    /// An expression representing the Angular decorators applied on the properties of the class, or
    /// `None` if no properties have decorators.
    pub prop_decorators: Option<Expression>,
}

/// Compiles a `(() => { (typeof ngDevMode === "undefined" || ngDevMode) && ɵsetClassMetadata(...); })()` IIFE.
pub fn compile_class_metadata(metadata: &R3ClassMetadata) -> Expression {
    let fn_call = internal_compile_class_metadata(metadata);
    Expression::ArrowFunction(ArrowFunctionExpr::new(
        Vec::new(),
        vec![dev_only_guarded_expression(fn_call).to_stmt()],
        Some(DYNAMIC_TYPE),
        None,
    ))
    .call_fn(Vec::new())
}

/// Compiles only the `ɵsetClassMetadata` call without any additional wrappers.
fn internal_compile_class_metadata(metadata: &R3ClassMetadata) -> Expression {
    import_expr(Identifiers::set_class_metadata()).call_fn(vec![
        metadata.r#type.clone(),
        metadata.decorators.clone(),
        compile_ctor_parameters(metadata.ctor_parameters.as_ref(), true),
        metadata.prop_decorators.clone().unwrap_or(NULL_EXPR),
    ])
}

/// Builds the `ctorParameters` callback passed to `ɵsetClassMetadata`.
pub fn compile_ctor_parameters(
    ctor_parameters: Option<&R3CtorParameters>,
    allow_suppressions: bool,
) -> Expression {
    let Some(ctor_parameters) = ctor_parameters else {
        return NULL_EXPR;
    };

    match ctor_parameters {
        R3CtorParameters::Expr(expr) => expr.clone(),
        R3CtorParameters::Params(ctor_params) => {
            let params: Vec<Expression> = ctor_params
                .iter()
                .map(|param| {
                    let type_val = param
                        .r#type
                        .clone()
                        .unwrap_or_else(|| literal(LiteralValue::Undefined));
                    let leading_comments =
                        if allow_suppressions && param.r#type.is_some() && param.suppress_type_errors
                        {
                            vec![ts_ignore_comment()]
                        } else {
                            Vec::new()
                        };
                    let type_prop = LiteralMapPropertyAssignment::with_comments(
                        "type",
                        type_val,
                        false,
                        leading_comments,
                    );
                    let mut entries = vec![LiteralMapEntry::Property(type_prop)];
                    if let Some(decorators) = &param.decorators {
                        entries.push(LiteralMapEntry::property(
                            "decorators",
                            decorators.clone(),
                            false,
                        ));
                    }
                    Expression::LiteralMap(LiteralMapExpr::new(entries, None, None))
                })
                .collect();

            Expression::ArrowFunction(ArrowFunctionExpr::new(
                Vec::new(),
                literal_arr(params),
                Some(DYNAMIC_TYPE),
                None,
            ))
        }
    }
}

/// Wraps `ɵsetClassMetadata` with `ɵsetClassMetadataAsync` when the component has deferred
/// dependencies from `@defer` blocks, or falls back to [`compile_class_metadata`] when none exist.
pub fn compile_component_class_metadata(
    metadata: &R3ClassMetadata,
    dependencies: Option<&[R3DeferPerComponentDependency]>,
) -> Expression {
    let Some(dependencies) = dependencies.filter(|deps| !deps.is_empty()) else {
        return compile_class_metadata(metadata);
    };

    let mut unique_deps: IndexMap<String, R3DeferPerComponentDependency> = IndexMap::new();
    for dep in dependencies {
        unique_deps.insert(dep.symbol_name.clone(), dep.clone());
    }
    let deduped_dependencies: Vec<R3DeferPerComponentDependency> =
        unique_deps.into_values().collect();

    let wrapper_params: Vec<FnParam> = deduped_dependencies
        .iter()
        .map(|dep| FnParam::new(&dep.symbol_name, Some(DYNAMIC_TYPE)))
        .collect();
    let resolver = Expression::ArrowFunction(compile_component_metadata_async_resolver(
        &deduped_dependencies,
    ));

    internal_compile_set_class_metadata_async(metadata, wrapper_params, resolver)
}

/// Compiles `ɵsetClassMetadataAsync` when deferred dependencies are loaded via an opaque resolver
/// expression.
pub fn compile_opaque_async_class_metadata(
    metadata: &R3ClassMetadata,
    defer_resolver: Expression,
    deferred_dependency_names: &[String],
) -> Expression {
    let wrapper_params: Vec<FnParam> = deferred_dependency_names
        .iter()
        .map(|name| FnParam::new(name, Some(DYNAMIC_TYPE)))
        .collect();
    internal_compile_set_class_metadata_async(metadata, wrapper_params, defer_resolver)
}

fn internal_compile_set_class_metadata_async(
    metadata: &R3ClassMetadata,
    wrapper_params: Vec<FnParam>,
    dependency_resolver_fn: Expression,
) -> Expression {
    let set_class_metadata_call = internal_compile_class_metadata(metadata);
    let set_class_meta_wrapper = Expression::ArrowFunction(ArrowFunctionExpr::new(
        wrapper_params,
        vec![set_class_metadata_call.to_stmt()],
        Some(DYNAMIC_TYPE),
        None,
    ));
    let set_class_meta_async = import_expr(Identifiers::set_class_metadata_async()).call_fn(vec![
        metadata.r#type.clone(),
        dependency_resolver_fn,
        set_class_meta_wrapper,
    ]);

    Expression::ArrowFunction(ArrowFunctionExpr::new(
        Vec::new(),
        vec![dev_only_guarded_expression(set_class_meta_async).to_stmt()],
        Some(DYNAMIC_TYPE),
        None,
    ))
    .call_fn(Vec::new())
}

/// Compiles the dynamic-import resolver arrow function for `ɵsetClassMetadataAsync`.
pub fn compile_component_metadata_async_resolver(
    dependencies: &[R3DeferPerComponentDependency],
) -> ArrowFunctionExpr {
    let dynamic_imports: Vec<Expression> = dependencies
        .iter()
        .map(|dep| {
            let prop_name = if dep.is_default_import {
                "default"
            } else {
                dep.symbol_name.as_str()
            };
            let inner_fn = Expression::ArrowFunction(ArrowFunctionExpr::new(
                vec![FnParam::new("m", Some(DYNAMIC_TYPE))],
                variable("m").prop(prop_name),
                Some(DYNAMIC_TYPE),
                None,
            ));
            Expression::DynamicImport(DynamicImportExpr::new(dep.import_path.as_str(), None, None))
                .prop("then")
                .call_fn_with_options(vec![inner_fn], None, false, vec![ts_ignore_comment()])
        })
        .collect();

    ArrowFunctionExpr::new(
        Vec::new(),
        literal_arr(dynamic_imports),
        Some(DYNAMIC_TYPE),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;
    use crate::output::output_ast::literal_map;

    #[test]
    fn compiles_basic_class_metadata_with_ctor_params_and_suppression() {
        let meta = R3ClassMetadata {
            r#type: variable("MyService"),
            decorators: literal_arr(vec![literal_map(vec![(
                "type".to_string(),
                variable("Injectable"),
                false,
            )])]),
            ctor_parameters: Some(R3CtorParameters::Params(vec![
                R3ClassMetadataCtorParameter {
                    r#type: Some(variable("DepA")),
                    decorators: None,
                    suppress_type_errors: true,
                },
                R3ClassMetadataCtorParameter {
                    r#type: None,
                    decorators: Some(literal_arr(vec![variable("Optional")])),
                    suppress_type_errors: true,
                },
            ])),
            prop_decorators: None,
        };

        let expr = compile_class_metadata(&meta);
        let js = JsEmitter::new().emit_statements(&[expr.to_stmt()]);
        assert_eq!(
            js,
            "import * as i0 from '@angular/core';\n(() => {\n  (((typeof ngDevMode === 'undefined') || ngDevMode) && i0.ɵsetClassMetadata(MyService,[{type: Injectable}],() => [{\n  /* @ts-ignore */\n  type: DepA}, {type: undefined, decorators: [Optional]}],null));\n})();"
        );
    }

    #[test]
    fn compiles_component_async_class_metadata_with_deduped_defer_deps() {
        let meta = R3ClassMetadata {
            r#type: variable("AppCmp"),
            decorators: literal_arr(vec![variable("Component")]),
            ctor_parameters: None,
            prop_decorators: None,
        };
        let deps = vec![
            R3DeferPerComponentDependency {
                symbol_name: "LazyA".to_string(),
                import_path: "./lazy-a".to_string(),
                is_default_import: false,
            },
            R3DeferPerComponentDependency {
                symbol_name: "LazyB".to_string(),
                import_path: "./lazy-b".to_string(),
                is_default_import: true,
            },
            R3DeferPerComponentDependency {
                symbol_name: "LazyA".to_string(),
                import_path: "./lazy-a-v2".to_string(),
                is_default_import: false,
            },
        ];

        let expr = compile_component_class_metadata(&meta, Some(&deps));
        let js = JsEmitter::new().emit_statements(&[expr.to_stmt()]);
        assert_eq!(
            js,
            "import * as i0 from '@angular/core';\n(() => {\n  (((typeof ngDevMode === 'undefined') || ngDevMode) && i0.ɵsetClassMetadataAsync(AppCmp,() => [/* @ts-ignore */\n  import('./lazy-a-v2').then((m) => m.LazyA), /* @ts-ignore */\n  import('./lazy-b').then((m) => m.default)],(LazyA, LazyB) => {\n    i0.ɵsetClassMetadata(AppCmp,[Component],null,null);\n  }));\n})();"
        );
    }
}
