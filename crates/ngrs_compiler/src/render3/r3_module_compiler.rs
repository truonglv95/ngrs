//! Port of `@angular/compiler/src/render3/r3_module_compiler.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_module_compiler.ts`

use crate::output::output_ast::{
    DYNAMIC_TYPE, Expression, ExpressionType, NONE_TYPE, Statement, Type, TypeModifier,
    WrappedNode, WrappedNodeExpr, expression_type, fn_expr_full, import_expr,
    import_expr_with_params, literal_arr, typeof_expr,
};
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::{
    R3CompiledExpression, R3Reference, jit_only_guarded_expression, refs_to_array,
};
use crate::render3::view::util::DefinitionMap;

/// How the selector scope of an `NgModule` (its declarations, imports, and exports) should be
/// emitted as part of the `NgModule` definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum R3SelectorScopeMode {
    /// Emit the declarations inline into the module definition.
    Inline,
    /// Emit the declarations using a side-effectful `ɵɵsetNgModuleScope` call guarded by
    /// `ngJitMode`.
    SideEffect,
    /// Don't generate selector scopes at all.
    Omit,
}

/// Compilation mode kind of [`R3NgModuleMetadata`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum R3NgModuleMetadataKind {
    Global,
    Local,
    Isolated,
}

/// Common fields shared across all [`R3NgModuleMetadata`] compilation modes.
#[derive(Debug, Clone, PartialEq)]
pub struct R3NgModuleMetadataCommon {
    /// An expression representing the module type being compiled.
    pub r#type: R3Reference,

    /// How to emit the selector scope values (`declarations`, `imports`, `exports`).
    pub selector_scope_mode: R3SelectorScopeMode,

    /// The set of schemas that declare elements to be allowed in the `NgModule`.
    pub schemas: Option<Vec<R3Reference>>,

    /// Unique ID or expression representing the unique ID of an `NgModule`.
    pub id: Option<Expression>,
}

/// Metadata required by the module compiler in full/partial (`Global`) mode to generate a module
/// definition (`ɵmod`) for a type.
#[derive(Debug, Clone, PartialEq)]
pub struct R3NgModuleMetadataGlobal {
    pub common: R3NgModuleMetadataCommon,
    pub bootstrap: Vec<R3Reference>,
    pub declarations: Vec<R3Reference>,
    pub public_declaration_types: Option<Vec<Expression>>,
    pub imports: Vec<R3Reference>,
    pub include_import_types: bool,
    pub exports: Vec<R3Reference>,
    pub contains_forward_decls: bool,
}

/// Metadata required by the module compiler in `Local` compilation mode to generate `ɵmod`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3NgModuleMetadataLocal {
    pub common: R3NgModuleMetadataCommon,
    pub bootstrap_expression: Option<Expression>,
    pub declarations_expression: Option<Expression>,
    pub imports_expression: Option<Expression>,
    pub exports_expression: Option<Expression>,
}

/// Metadata required by the module compiler in `Isolated` compilation mode to generate `ɵmod`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3NgModuleMetadataIsolated {
    pub common: R3NgModuleMetadataCommon,
    pub imports_expression: Option<Expression>,
    pub exports_expression: Option<Expression>,
}

/// Union of `NgModule` metadata variants (`Global`, `Local`, `Isolated`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum R3NgModuleMetadata {
    Global(R3NgModuleMetadataGlobal),
    Local(R3NgModuleMetadataLocal),
    Isolated(R3NgModuleMetadataIsolated),
}

impl R3NgModuleMetadata {
    /// Returns the [`R3NgModuleMetadataKind`] of this metadata.
    pub const fn kind(&self) -> R3NgModuleMetadataKind {
        match self {
            Self::Global(_) => R3NgModuleMetadataKind::Global,
            Self::Local(_) => R3NgModuleMetadataKind::Local,
            Self::Isolated(_) => R3NgModuleMetadataKind::Isolated,
        }
    }

    /// Returns the shared [`R3NgModuleMetadataCommon`] fields.
    pub const fn common(&self) -> &R3NgModuleMetadataCommon {
        match self {
            Self::Global(m) => &m.common,
            Self::Local(m) => &m.common,
            Self::Isolated(m) => &m.common,
        }
    }
}

/// JIT partial-declaration facade payload for `ɵɵngDeclareNgModule()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R3DeclareNgModuleFacade {
    pub r#type: WrappedNode,
    pub bootstrap: Option<WrappedNode>,
    pub declarations: Option<WrappedNode>,
    pub imports: Option<WrappedNode>,
    pub exports: Option<WrappedNode>,
    pub schemas: Option<WrappedNode>,
    pub id: Option<WrappedNode>,
}

/// Constructs an `R3NgModuleDef` (`ɵɵdefineNgModule`) for the given [`R3NgModuleMetadata`].
pub fn compile_ng_module(meta: &R3NgModuleMetadata) -> R3CompiledExpression {
    let common = meta.common();
    let mut statements: Vec<Statement> = Vec::new();
    let mut definition_map = DefinitionMap::new();
    definition_map.set("type", Some(common.r#type.value.clone()));

    // Assign bootstrap definition in Global mode; in Local mode bootstrap is set via
    // `ɵɵsetNgModuleScope`.
    if let R3NgModuleMetadata::Global(global) = meta
        && !global.bootstrap.is_empty()
    {
        definition_map.set(
            "bootstrap",
            Some(refs_to_array(&global.bootstrap, global.contains_forward_decls)),
        );
    }

    match common.selector_scope_mode {
        R3SelectorScopeMode::Inline => {
            if let R3NgModuleMetadata::Global(global) = meta {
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
            }
        }
        R3SelectorScopeMode::SideEffect => {
            if let Some(set_ng_module_scope_call) = generate_set_ng_module_scope_call(meta) {
                statements.push(set_ng_module_scope_call);
            }
        }
        R3SelectorScopeMode::Omit => {}
    }

    if let Some(schemas) = &common.schemas
        && !schemas.is_empty()
    {
        definition_map.set(
            "schemas",
            Some(literal_arr(
                schemas.iter().map(|r| r.value.clone()).collect(),
            )),
        );
    }

    if let Some(id) = &common.id {
        definition_map.set("id", Some(id.clone()));
        statements.push(
            import_expr(Identifiers::register_ng_module_type())
                .call_fn(vec![common.r#type.value.clone(), id.clone()])
                .to_stmt(),
        );
    }

    let expression = import_expr(Identifiers::define_ng_module()).call_fn_with_options(
        vec![definition_map.to_literal_map_expr()],
        None,
        true,
        Vec::new(),
    );
    let r#type = Type::Expression(create_ng_module_type(meta));

    R3CompiledExpression {
        expression,
        r#type,
        statements,
    }
}

/// Generates a `ɵɵdefineNgModule()` call from a partial `ɵɵngDeclareNgModule()` facade in JIT mode.
pub fn compile_ng_module_declaration_expression(meta: &R3DeclareNgModuleFacade) -> Expression {
    let wrap = |node: &WrappedNode| {
        Expression::WrappedNode(WrappedNodeExpr::from_wrapped(
            node.clone(),
            None,
            None,
            Vec::new(),
        ))
    };

    let mut definition_map = DefinitionMap::new();
    definition_map.set("type", Some(wrap(&meta.r#type)));
    if let Some(bootstrap) = &meta.bootstrap {
        definition_map.set("bootstrap", Some(wrap(bootstrap)));
    }
    if let Some(declarations) = &meta.declarations {
        definition_map.set("declarations", Some(wrap(declarations)));
    }
    if let Some(imports) = &meta.imports {
        definition_map.set("imports", Some(wrap(imports)));
    }
    if let Some(exports) = &meta.exports {
        definition_map.set("exports", Some(wrap(exports)));
    }
    if let Some(schemas) = &meta.schemas {
        definition_map.set("schemas", Some(wrap(schemas)));
    }
    if let Some(id) = &meta.id {
        definition_map.set("id", Some(wrap(id)));
    }
    import_expr(Identifiers::define_ng_module()).call_fn(vec![definition_map.to_literal_map_expr()])
}

/// Creates the `ɵɵNgModuleDeclaration<...>` [`ExpressionType`] for `meta`.
pub fn create_ng_module_type(meta: &R3NgModuleMetadata) -> ExpressionType {
    match meta {
        R3NgModuleMetadata::Local(local) => {
            ExpressionType::new(local.common.r#type.value.clone(), TypeModifier::None, None)
        }
        R3NgModuleMetadata::Isolated(isolated) => ExpressionType::new(
            import_expr_with_params(
                Identifiers::ng_module_declaration(),
                Some(vec![
                    expression_type(
                        isolated.common.r#type.r#type.clone(),
                        TypeModifier::None,
                        None,
                    ),
                    NONE_TYPE,
                    isolated.imports_expression.as_ref().map_or(NONE_TYPE, |e| {
                        expression_type(e.clone(), TypeModifier::None, None)
                    }),
                    isolated.exports_expression.as_ref().map_or(NONE_TYPE, |e| {
                        expression_type(e.clone(), TypeModifier::None, None)
                    }),
                ]),
                None,
            ),
            TypeModifier::None,
            None,
        ),
        R3NgModuleMetadata::Global(global) => {
            let declarations_type = match &global.public_declaration_types {
                None => tuple_type_of(&global.declarations),
                Some(public_types) => tuple_of_types(public_types),
            };
            let imports_type = if global.include_import_types {
                tuple_type_of(&global.imports)
            } else {
                NONE_TYPE
            };
            let exports_type = tuple_type_of(&global.exports);

            ExpressionType::new(
                import_expr_with_params(
                    Identifiers::ng_module_declaration(),
                    Some(vec![
                        expression_type(
                            global.common.r#type.r#type.clone(),
                            TypeModifier::None,
                            None,
                        ),
                        declarations_type,
                        imports_type,
                        exports_type,
                    ]),
                    None,
                ),
                TypeModifier::None,
                None,
            )
        }
    }
}

fn generate_set_ng_module_scope_call(meta: &R3NgModuleMetadata) -> Option<Statement> {
    let mut scope_map = DefinitionMap::new();

    match meta {
        R3NgModuleMetadata::Global(global) => {
            if !global.declarations.is_empty() {
                scope_map.set(
                    "declarations",
                    Some(refs_to_array(
                        &global.declarations,
                        global.contains_forward_decls,
                    )),
                );
            }
            if !global.imports.is_empty() {
                scope_map.set(
                    "imports",
                    Some(refs_to_array(&global.imports, global.contains_forward_decls)),
                );
            }
            if !global.exports.is_empty() {
                scope_map.set(
                    "exports",
                    Some(refs_to_array(&global.exports, global.contains_forward_decls)),
                );
            }
        }
        R3NgModuleMetadata::Local(local) => {
            if let Some(decls) = &local.declarations_expression {
                scope_map.set("declarations", Some(decls.clone()));
            }
            if let Some(imports) = &local.imports_expression {
                scope_map.set("imports", Some(imports.clone()));
            }
            if let Some(exports) = &local.exports_expression {
                scope_map.set("exports", Some(exports.clone()));
            }
            if let Some(bootstrap) = &local.bootstrap_expression {
                scope_map.set("bootstrap", Some(bootstrap.clone()));
            }
        }
        R3NgModuleMetadata::Isolated(_) => {}
    }

    if scope_map.values.is_empty() {
        return None;
    }

    let fn_call = import_expr(Identifiers::set_ng_module_scope()).call_fn(vec![
        meta.common().r#type.value.clone(),
        scope_map.to_literal_map_expr(),
    ]);
    let guarded_call = jit_only_guarded_expression(fn_call);
    let iife = fn_expr_full(
        Vec::new(),
        vec![guarded_call.to_stmt()],
        Some(DYNAMIC_TYPE),
        None,
        None,
    );
    Some(iife.call_fn(Vec::new()).to_stmt())
}

fn tuple_type_of(exp: &[R3Reference]) -> Type {
    if exp.is_empty() {
        NONE_TYPE
    } else {
        let types: Vec<Expression> = exp.iter().map(|r| typeof_expr(r.r#type.clone())).collect();
        expression_type(literal_arr(types), TypeModifier::None, None)
    }
}

fn tuple_of_types(types: &[Expression]) -> Type {
    if types.is_empty() {
        NONE_TYPE
    } else {
        let typeof_types: Vec<Expression> = types.iter().cloned().map(typeof_expr).collect();
        expression_type(literal_arr(typeof_types), TypeModifier::None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;
    use crate::output::output_ast::{literal, variable};

    fn make_ref(name: &str) -> R3Reference {
        R3Reference {
            value: variable(name),
            r#type: variable(name),
        }
    }

    #[test]
    fn compiles_global_module_inline_scope_with_id_and_schemas() {
        let meta = R3NgModuleMetadata::Global(R3NgModuleMetadataGlobal {
            common: R3NgModuleMetadataCommon {
                r#type: make_ref("AppModule"),
                selector_scope_mode: R3SelectorScopeMode::Inline,
                schemas: Some(vec![make_ref("CUSTOM_ELEMENTS_SCHEMA")]),
                id: Some(literal("app-mod")),
            },
            bootstrap: vec![make_ref("AppComponent")],
            declarations: vec![make_ref("AppComponent"), make_ref("MyDir")],
            public_declaration_types: None,
            imports: vec![make_ref("BrowserModule")],
            include_import_types: true,
            exports: vec![make_ref("MyDir")],
            contains_forward_decls: false,
        });

        let res = compile_ng_module(&meta);
        let emitter = JsEmitter::new();
        assert_eq!(
            emitter.emit_expression(&res.expression),
            "i0.ɵɵdefineNgModule({type: AppModule, bootstrap: [AppComponent], declarations: [AppComponent, MyDir], imports: [BrowserModule], exports: [MyDir], schemas: [CUSTOM_ELEMENTS_SCHEMA], id: 'app-mod'})"
        );
        assert_eq!(
            emitter.emit_statements(&res.statements),
            "import * as i0 from '@angular/core';\ni0.ɵɵregisterNgModuleType(AppModule,'app-mod');"
        );
    }

    #[test]
    fn compiles_global_module_side_effect_scope_and_forward_decls() {
        let meta = R3NgModuleMetadata::Global(R3NgModuleMetadataGlobal {
            common: R3NgModuleMetadataCommon {
                r#type: make_ref("FeatureModule"),
                selector_scope_mode: R3SelectorScopeMode::SideEffect,
                schemas: None,
                id: None,
            },
            bootstrap: Vec::new(),
            declarations: vec![make_ref("FeatComp")],
            public_declaration_types: None,
            imports: vec![make_ref("CommonModule")],
            include_import_types: false,
            exports: Vec::new(),
            contains_forward_decls: true,
        });

        let res = compile_ng_module(&meta);
        let emitter = JsEmitter::new();
        assert_eq!(
            emitter.emit_expression(&res.expression),
            "i0.ɵɵdefineNgModule({type: FeatureModule})"
        );
        assert_eq!(
            emitter.emit_statements(&res.statements),
            "import * as i0 from '@angular/core';\n(function() {\n  (((typeof ngJitMode === 'undefined') || ngJitMode) && i0.ɵɵsetNgModuleScope(FeatureModule,{declarations: () => [FeatComp], imports: () => [CommonModule]}));\n})();"
        );
    }

    #[test]
    fn compiles_local_and_isolated_modules() {
        let local_meta = R3NgModuleMetadata::Local(R3NgModuleMetadataLocal {
            common: R3NgModuleMetadataCommon {
                r#type: make_ref("LocalMod"),
                selector_scope_mode: R3SelectorScopeMode::SideEffect,
                schemas: None,
                id: None,
            },
            bootstrap_expression: Some(literal_arr(vec![variable("BootComp")])),
            declarations_expression: Some(literal_arr(vec![variable("LocalComp")])),
            imports_expression: None,
            exports_expression: None,
        });

        let local_res = compile_ng_module(&local_meta);
        let emitter = JsEmitter::new();
        assert_eq!(
            emitter.emit_expression(&local_res.expression),
            "i0.ɵɵdefineNgModule({type: LocalMod})"
        );
        assert_eq!(
            emitter.emit_statements(&local_res.statements),
            "import * as i0 from '@angular/core';\n(function() {\n  (((typeof ngJitMode === 'undefined') || ngJitMode) && i0.ɵɵsetNgModuleScope(LocalMod,{declarations: [LocalComp], bootstrap: [BootComp]}));\n})();"
        );

        let isolated_meta = R3NgModuleMetadata::Isolated(R3NgModuleMetadataIsolated {
            common: R3NgModuleMetadataCommon {
                r#type: make_ref("IsoMod"),
                selector_scope_mode: R3SelectorScopeMode::Omit,
                schemas: None,
                id: None,
            },
            imports_expression: Some(literal_arr(vec![variable("CommonModule")])),
            exports_expression: None,
        });
        let isolated_res = compile_ng_module(&isolated_meta);
        assert!(isolated_res.statements.is_empty());
        assert_eq!(
            emitter.emit_expression(&isolated_res.expression),
            "i0.ɵɵdefineNgModule({type: IsoMod})"
        );
    }
}
