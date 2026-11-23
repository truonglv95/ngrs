//! Port of `@angular/compiler/src/render3/r3_factory.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_factory.ts`

use crate::core::InjectFlags;
use crate::output::output_ast::{
    ArrowFunctionExpr, DYNAMIC_TYPE, DeclareVarStmt, Expression, ExternalReference, FnParam,
    InstantiateExpr, LeadingComment, LiteralMapEntry, LiteralMapExpr, NONE_TYPE, NULL_EXPR,
    ReadVarExpr, ReturnStmt, Statement, StmtModifier, Type, TypeModifier, expression_type,
    fn_expr_full, if_stmt, import_expr, import_expr_with_params, literal, literal_arr,
};
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::{
    R3CompiledExpression, R3Reference, ts_ignore_comment, type_with_parameters,
};

/// Type of target being created by a factory (`FactoryTarget` from `compiler_facade_interface.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FactoryTarget {
    Directive = 0,
    Component = 1,
    Injectable = 2,
    Pipe = 3,
    NgModule = 4,
    Service = 5,
}

/// Kind of delegate invoked by a delegated factory (`useClass` vs `useFactory`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum R3FactoryDelegateType {
    Class = 0,
    Function = 1,
}

/// Constructor dependency list state for [`R3ConstructorFactoryMetadata`].
#[derive(Debug, Clone, PartialEq)]
pub enum R3FactoryDeps {
    /// Zero or more resolved constructor dependencies.
    Valid(Vec<R3DependencyMetadata>),
    /// One or more constructor parameters were unresolvable (`'invalid'` in TS).
    Invalid,
    /// No constructor exists on this class; inherit base class factory (`null` in TS).
    None,
}

/// Metadata required by the factory generator to generate a `factory` function for a type.
#[derive(Debug, Clone, PartialEq)]
pub struct R3ConstructorFactoryMetadata {
    /// String name of the type being generated (used to name the factory function).
    pub name: String,

    /// An expression representing the interface type being constructed.
    pub r#type: R3Reference,

    /// Number of generic type arguments for `r#type`.
    pub type_argument_count: usize,

    /// Constructor dependencies, `Invalid`, or `None` (inherited constructor).
    pub deps: R3FactoryDeps,

    /// Type of the target being created by the factory.
    pub target: FactoryTarget,
}

/// Metadata for a factory that delegates instantiation to another class or function.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DelegatedFnOrClassMetadata {
    pub base: R3ConstructorFactoryMetadata,
    pub delegate: Expression,
    pub delegate_type: R3FactoryDelegateType,
    pub delegate_deps: Vec<R3DependencyMetadata>,
}

/// Metadata for a factory backed by a value/expression (`useValue` / `useExisting`).
#[derive(Debug, Clone, PartialEq)]
pub struct R3ExpressionFactoryMetadata {
    pub base: R3ConstructorFactoryMetadata,
    pub expression: Expression,
}

/// Union of factory metadata variants accepted by [`compile_factory_function`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum R3FactoryMetadata {
    Constructor(R3ConstructorFactoryMetadata),
    Delegated(R3DelegatedFnOrClassMetadata),
    Expression(R3ExpressionFactoryMetadata),
}

impl R3FactoryMetadata {
    /// Returns the common [`R3ConstructorFactoryMetadata`] shared across all variants.
    pub const fn base(&self) -> &R3ConstructorFactoryMetadata {
        match self {
            Self::Constructor(base) => base,
            Self::Delegated(meta) => &meta.base,
            Self::Expression(meta) => &meta.base,
        }
    }
}

/// Metadata describing a single injected dependency parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DependencyMetadata {
    /// An expression representing the token or value to be injected, or `None` if unresolvable.
    pub token: Option<Expression>,

    /// If an `@Attribute` decorator is present, the literal type of the attribute name (or unknown
    /// type if non-literal). Otherwise `None`.
    pub attribute_name_type: Option<Expression>,

    /// Whether the dependency has an `@Host` qualifier.
    pub host: bool,

    /// Whether the dependency has an `@Optional` qualifier.
    pub optional: bool,

    /// Whether the dependency has an `@Self` qualifier.
    pub self_: bool,

    /// Whether the dependency has an `@SkipSelf` qualifier.
    pub skip_self: bool,
}

impl From<crate::render3::view::api::R3DependencyMetadata> for R3DependencyMetadata {
    fn from(dep: crate::render3::view::api::R3DependencyMetadata) -> Self {
        Self {
            token: dep.token,
            attribute_name_type: dep.attribute_name_type,
            host: dep.host,
            optional: dep.optional,
            self_: dep.self_,
            skip_self: dep.skip_self,
        }
    }
}

impl From<R3DependencyMetadata> for crate::render3::view::api::R3DependencyMetadata {
    fn from(dep: R3DependencyMetadata) -> Self {
        Self {
            token: dep.token,
            attribute_name_type: dep.attribute_name_type,
            host: dep.host,
            optional: dep.optional,
            self_: dep.self_,
            skip_self: dep.skip_self,
        }
    }
}

/// Returns `true` if `meta` is [`R3FactoryMetadata::Delegated`].
pub const fn is_delegated_factory_metadata(meta: &R3FactoryMetadata) -> bool {
    matches!(meta, R3FactoryMetadata::Delegated(_))
}

/// Returns `true` if `meta` is [`R3FactoryMetadata::Expression`].
pub const fn is_expression_factory_metadata(meta: &R3FactoryMetadata) -> bool {
    matches!(meta, R3FactoryMetadata::Expression(_))
}

/// Constructs a factory function expression for the given [`R3FactoryMetadata`].
pub fn compile_factory_function(meta: &R3FactoryMetadata) -> R3CompiledExpression {
    let base = meta.base();
    let t = ReadVarExpr::new("__ngFactoryType__");
    let t_expr = Expression::ReadVar(t.clone());
    let mut base_factory_var: Option<ReadVarExpr> = None;

    // The type to instantiate via constructor invocation. If there is no delegated factory, meaning
    // this type is always created by constructor invocation, then this is the type-to-create
    // parameter provided by the user (t) if specified, or the current type if not. If there is a
    // delegated factory (which is used to create the current type) then this is only the type-to-
    // create parameter (t).
    let type_for_ctor = if is_delegated_factory_metadata(meta) {
        t_expr.clone()
    } else {
        t_expr.clone().or(base.r#type.value.clone())
    };

    let factory_comments: Vec<LeadingComment> = match &base.deps {
        R3FactoryDeps::Valid(deps) if !deps.is_empty() => vec![ts_ignore_comment()],
        _ => Vec::new(),
    };

    let ctor_expr: Option<Expression> = match &base.deps {
        R3FactoryDeps::Valid(deps) => Some(Expression::Instantiate(InstantiateExpr::new(
            type_for_ctor.clone(),
            inject_dependencies(deps, base.target),
            None,
            None,
        ))),
        R3FactoryDeps::Invalid => None,
        R3FactoryDeps::None => {
            let bfv = ReadVarExpr::new(format!("ɵ{}_BaseFactory", base.name));
            let call = Expression::ReadVar(bfv.clone()).call_fn(vec![type_for_ctor.clone()]);
            base_factory_var = Some(bfv);
            Some(call)
        }
    };

    let mut body: Vec<Statement> = Vec::new();

    let mut make_conditional_factory = |non_ctor_expr: Expression| -> Expression {
        let r = ReadVarExpr::new("__ngConditionalFactory__");
        body.push(Statement::DeclareVar(DeclareVarStmt::new(
            &r.name,
            Some(NULL_EXPR),
            Some(DYNAMIC_TYPE),
            StmtModifier::None,
            None,
            Vec::new(),
        )));
        let ctor_stmt = if let Some(ctor) = &ctor_expr {
            Expression::BinaryOperator(r.set(ctor.clone()))
                .to_stmt_with_comments(factory_comments.clone())
        } else {
            import_expr(Identifiers::invalid_factory())
                .call_fn(Vec::new())
                .to_stmt()
        };
        let else_stmt = Expression::BinaryOperator(r.set(non_ctor_expr))
            .to_stmt_with_comments(vec![ts_ignore_comment()]);
        body.push(if_stmt(t_expr.clone(), vec![ctor_stmt], vec![else_stmt]));
        Expression::ReadVar(r)
    };

    let ret_expr: Option<Expression> = match meta {
        R3FactoryMetadata::Delegated(delegated) => {
            let delegate_args = inject_dependencies(&delegated.delegate_deps, base.target);
            let factory_expr = match delegated.delegate_type {
                R3FactoryDelegateType::Class => Expression::Instantiate(InstantiateExpr::new(
                    delegated.delegate.clone(),
                    delegate_args,
                    None,
                    None,
                )),
                R3FactoryDelegateType::Function => {
                    delegated.delegate.clone().call_fn(delegate_args)
                }
            };
            Some(make_conditional_factory(factory_expr))
        }
        R3FactoryMetadata::Expression(expr_meta) => {
            Some(make_conditional_factory(expr_meta.expression.clone()))
        }
        R3FactoryMetadata::Constructor(_) => ctor_expr,
    };

    if ret_expr.is_none() {
        // The expression cannot be formed so render an `ɵɵinvalidFactory()` call.
        body.push(
            import_expr(Identifiers::invalid_factory())
                .call_fn(Vec::new())
                .to_stmt(),
        );
    } else if let Some(bfv) = &base_factory_var {
        // This factory uses a base factory, so call `ɵɵgetInheritedFactory()` to compute it.
        let get_inherited_factory_call = import_expr(Identifiers::get_inherited_factory())
            .call_fn(vec![base.r#type.value.clone()]);
        // Memoize the base factoryFn: `baseFactory || (baseFactory = ɵɵgetInheritedFactory(...))`
        let base_factory = Expression::ReadVar(bfv.clone())
            .or(Expression::BinaryOperator(bfv.set(get_inherited_factory_call)));
        body.push(Statement::Return(ReturnStmt::new(
            base_factory.call_fn(vec![type_for_ctor]),
            None,
            Vec::new(),
        )));
    } else if let Some(ret) = ret_expr {
        // Straightforward factory, just return it.
        body.push(Statement::Return(ReturnStmt::new(
            ret,
            None,
            factory_comments,
        )));
    }

    let mut factory_fn = fn_expr_full(
        vec![FnParam::new(t.name, Some(DYNAMIC_TYPE))],
        body,
        Some(DYNAMIC_TYPE),
        None,
        Some(format!("{}_Factory", base.name)),
    );

    if let Some(bfv) = base_factory_var {
        // Wrap base factory variable declaration along with the factory function into an IIFE.
        factory_fn = Expression::ArrowFunction(ArrowFunctionExpr::new(
            Vec::new(),
            vec![
                Statement::DeclareVar(DeclareVarStmt::new(
                    bfv.name,
                    None,
                    Some(DYNAMIC_TYPE),
                    StmtModifier::None,
                    None,
                    Vec::new(),
                )),
                Statement::Return(ReturnStmt::new(factory_fn, None, Vec::new())),
            ],
            Some(DYNAMIC_TYPE),
            None,
        ))
        .call_fn_with_options(Vec::new(), None, true, Vec::new());
    }

    R3CompiledExpression {
        expression: factory_fn,
        statements: Vec::new(),
        r#type: create_factory_type(meta),
    }
}

/// Builds the `ɵɵFactoryDeclaration<...>` output [`Type`] for `meta`.
pub fn create_factory_type(meta: &R3FactoryMetadata) -> Type {
    let base = meta.base();
    let ctor_deps_type = match &base.deps {
        R3FactoryDeps::Valid(deps) => create_ctor_deps_type(deps),
        R3FactoryDeps::Invalid | R3FactoryDeps::None => NONE_TYPE,
    };
    expression_type(
        import_expr_with_params(
            Identifiers::factory_declaration(),
            Some(vec![
                type_with_parameters(base.r#type.r#type.clone(), base.type_argument_count),
                ctor_deps_type,
            ]),
            None,
        ),
        TypeModifier::None,
        None,
    )
}

fn inject_dependencies(deps: &[R3DependencyMetadata], target: FactoryTarget) -> Vec<Expression> {
    deps.iter()
        .enumerate()
        .map(|(index, dep)| compile_inject_dependency(dep, target, index))
        .collect()
}

fn compile_inject_dependency(
    dep: &R3DependencyMetadata,
    target: FactoryTarget,
    index: usize,
) -> Expression {
    let Some(token) = &dep.token else {
        return import_expr(Identifiers::invalid_factory_dep()).call_fn(vec![literal(index)]);
    };

    if dep.attribute_name_type.is_none() {
        let mut flags = InjectFlags::Default.bits();
        if dep.self_ {
            flags |= InjectFlags::Self_.bits();
        }
        if dep.skip_self {
            flags |= InjectFlags::SkipSelf.bits();
        }
        if dep.host {
            flags |= InjectFlags::Host.bits();
        }
        if dep.optional {
            flags |= InjectFlags::Optional.bits();
        }
        if target == FactoryTarget::Pipe {
            flags |= InjectFlags::ForPipe.bits();
        }

        let mut inject_args = vec![token.clone()];
        if flags != InjectFlags::Default.bits() || dep.optional {
            inject_args.push(literal(i32::from(flags)));
        }
        let inject_fn = get_inject_fn(target);
        import_expr(inject_fn).call_fn(inject_args)
    } else {
        import_expr(Identifiers::inject_attribute()).call_fn(vec![token.clone()])
    }
}

fn create_ctor_deps_type(deps: &[R3DependencyMetadata]) -> Type {
    let mut has_types = false;
    let attribute_types: Vec<Expression> = deps
        .iter()
        .map(|dep| match create_ctor_dep_type(dep) {
            Some(map_expr) => {
                has_types = true;
                Expression::LiteralMap(map_expr)
            }
            None => NULL_EXPR,
        })
        .collect();

    if has_types {
        expression_type(literal_arr(attribute_types), TypeModifier::None, None)
    } else {
        NONE_TYPE
    }
}

fn create_ctor_dep_type(dep: &R3DependencyMetadata) -> Option<LiteralMapExpr> {
    let mut entries: Vec<LiteralMapEntry> = Vec::new();

    if let Some(attribute_name_type) = &dep.attribute_name_type {
        entries.push(LiteralMapEntry::property(
            "attribute",
            attribute_name_type.clone(),
            false,
        ));
    }
    if dep.optional {
        entries.push(LiteralMapEntry::property("optional", literal(true), false));
    }
    if dep.host {
        entries.push(LiteralMapEntry::property("host", literal(true), false));
    }
    if dep.self_ {
        entries.push(LiteralMapEntry::property("self", literal(true), false));
    }
    if dep.skip_self {
        entries.push(LiteralMapEntry::property("skipSelf", literal(true), false));
    }

    if entries.is_empty() {
        None
    } else {
        Some(LiteralMapExpr::new(entries, None, None))
    }
}

fn get_inject_fn(target: FactoryTarget) -> ExternalReference {
    match target {
        FactoryTarget::Component | FactoryTarget::Directive | FactoryTarget::Pipe => {
            Identifiers::directive_inject()
        }
        FactoryTarget::NgModule | FactoryTarget::Injectable | FactoryTarget::Service => {
            Identifiers::inject()
        }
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

    fn simple_dep(token: Option<Expression>) -> R3DependencyMetadata {
        R3DependencyMetadata {
            token,
            attribute_name_type: None,
            host: false,
            optional: false,
            self_: false,
            skip_self: false,
        }
    }

    #[test]
    fn compiles_empty_constructor_factory() {
        let meta = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
            name: "MyService".to_string(),
            r#type: make_ref("MyService"),
            type_argument_count: 0,
            deps: R3FactoryDeps::Valid(Vec::new()),
            target: FactoryTarget::Injectable,
        });
        let res = compile_factory_function(&meta);
        let js = JsEmitter::new().emit_expression(&res.expression);
        assert_eq!(
            js,
            "function MyService_Factory(__ngFactoryType__) {\n  return new (__ngFactoryType__ || MyService)();\n}"
        );
    }

    #[test]
    fn compiles_constructor_with_dependencies_and_flags() {
        let mut opt_skip_dep = simple_dep(Some(variable("OtherService")));
        opt_skip_dep.optional = true;
        opt_skip_dep.skip_self = true;

        let attr_dep = R3DependencyMetadata {
            token: Some(literal("title")),
            attribute_name_type: Some(literal("title")),
            host: false,
            optional: false,
            self_: false,
            skip_self: false,
        };

        let meta = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
            name: "MyComp".to_string(),
            r#type: make_ref("MyComp"),
            type_argument_count: 1,
            deps: R3FactoryDeps::Valid(vec![
                simple_dep(Some(variable("DepA"))),
                opt_skip_dep,
                attr_dep,
                simple_dep(None),
            ]),
            target: FactoryTarget::Component,
        });

        let res = compile_factory_function(&meta);
        let js = JsEmitter::new().emit_expression(&res.expression);
        assert_eq!(
            js,
            "function MyComp_Factory(__ngFactoryType__) {\n  /* @ts-ignore */\n  return new (__ngFactoryType__ || MyComp)(i0.ɵɵdirectiveInject(DepA),i0.ɵɵdirectiveInject(OtherService,12),i0.ɵɵinjectAttribute('title'),i0.ɵɵinvalidFactoryDep(3));\n}"
        );
    }

    #[test]
    fn compiles_pipe_factory_with_for_pipe_flag() {
        let meta = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
            name: "MyPipe".to_string(),
            r#type: make_ref("MyPipe"),
            type_argument_count: 0,
            deps: R3FactoryDeps::Valid(vec![simple_dep(Some(variable("ChangeDetectorRef")))]),
            target: FactoryTarget::Pipe,
        });
        let res = compile_factory_function(&meta);
        let js = JsEmitter::new().emit_expression(&res.expression);
        assert_eq!(
            js,
            "function MyPipe_Factory(__ngFactoryType__) {\n  /* @ts-ignore */\n  return new (__ngFactoryType__ || MyPipe)(i0.ɵɵdirectiveInject(ChangeDetectorRef,16));\n}"
        );
    }

    #[test]
    fn compiles_inherited_base_factory() {
        let meta = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
            name: "DerivedService".to_string(),
            r#type: make_ref("DerivedService"),
            type_argument_count: 0,
            deps: R3FactoryDeps::None,
            target: FactoryTarget::Injectable,
        });
        let res = compile_factory_function(&meta);
        let js = JsEmitter::new().emit_expression(&res.expression);
        assert_eq!(
            js,
            "(() => {\n  let ɵDerivedService_BaseFactory;\n  return function DerivedService_Factory(__ngFactoryType__) {\n    return (ɵDerivedService_BaseFactory || (ɵDerivedService_BaseFactory = i0.ɵɵgetInheritedFactory(DerivedService)))((__ngFactoryType__ || DerivedService));\n  };\n})()"
        );
    }

    #[test]
    fn compiles_invalid_factory_and_delegated_factories() {
        let invalid_meta = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
            name: "Broken".to_string(),
            r#type: make_ref("Broken"),
            type_argument_count: 0,
            deps: R3FactoryDeps::Invalid,
            target: FactoryTarget::Injectable,
        });
        let invalid_res = compile_factory_function(&invalid_meta);
        assert_eq!(
            JsEmitter::new().emit_expression(&invalid_res.expression),
            "function Broken_Factory(__ngFactoryType__) {\n  i0.ɵɵinvalidFactory();\n}"
        );

        let delegated_meta = R3FactoryMetadata::Delegated(R3DelegatedFnOrClassMetadata {
            base: R3ConstructorFactoryMetadata {
                name: "MyService".to_string(),
                r#type: make_ref("MyService"),
                type_argument_count: 0,
                deps: R3FactoryDeps::Valid(Vec::new()),
                target: FactoryTarget::Injectable,
            },
            delegate: variable("ImplService"),
            delegate_type: R3FactoryDelegateType::Class,
            delegate_deps: vec![simple_dep(Some(variable("Dep")))],
        });
        let delegated_res = compile_factory_function(&delegated_meta);
        assert_eq!(
            JsEmitter::new().emit_expression(&delegated_res.expression),
            "function MyService_Factory(__ngFactoryType__) {\n  let __ngConditionalFactory__ = null;\n  if (__ngFactoryType__) {\n    (__ngConditionalFactory__ = new __ngFactoryType__());\n  } else {\n    /* @ts-ignore */\n    (__ngConditionalFactory__ = new ImplService(i0.ɵɵinject(Dep)));\n  }\n  return __ngConditionalFactory__;\n}"
        );
    }
}
