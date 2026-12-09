//! `ModuleWithProviders<T>` foreign function resolution for `@NgModule` and `@Component` imports.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/ng_module/src/module_with_providers.ts`.

use std::cell::RefCell;

use tsrs_ast::{
    Kind, Node, is_class_declaration, is_identifier, is_intersection_type_node,
    is_method_declaration, is_qualified_name, is_type_literal_node, is_type_query_node,
    is_type_reference_node, is_variable_declaration,
};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError};
use crate::imports::Reference;
use crate::partial_evaluator::{
    DynamicValue, ForeignFunctionResolver, ResolvedValue, SyntheticValue, unwrap_expression,
};
use crate::reflection::{
    ClassDeclaration, ReflectionHost, entity_name_to_value, type_node_to_value_expr,
};

/// Synthetic payload produced when a function or static method returning `ModuleWithProviders<T>`
/// (or an intersection containing `{ ngModule: T }`) is statically resolved.
///
/// Mirrors `ResolvedModuleWithProviders` in
/// `@angular/compiler-cli/src/ngtsc/annotations/ng_module/src/module_with_providers.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedModuleWithProviders {
    pub ng_module: Reference<ClassDeclaration>,
    pub mwp_call: P<Node>,
}

/// Returns `true` if `sv` wraps a [`ResolvedModuleWithProviders`].
///
/// Mirrors `isResolvedModuleWithProviders` in `module_with_providers.ts`.
#[inline]
pub fn is_resolved_module_with_providers(sv: &SyntheticValue) -> bool {
    sv.is::<ResolvedModuleWithProviders>()
}

/// Attempts to downcast `sv` to [`ResolvedModuleWithProviders`].
#[inline]
pub fn as_resolved_module_with_providers(
    sv: &SyntheticValue,
) -> Option<&ResolvedModuleWithProviders> {
    sv.downcast_ref::<ResolvedModuleWithProviders>()
}

/// [`ForeignFunctionResolver`] recognizing functions and static methods whose return type
/// annotation is `ModuleWithProviders<T>` or an intersection containing `{ ngModule: T }`.
///
/// If a `ModuleWithProviders` return type is missing its generic type argument (`NG6005`), the
/// fatal error is recorded and can be retrieved via [`Self::take_fatal_error`].
pub struct ModuleWithProvidersResolver<'a, H: ReflectionHost + ?Sized = dyn ReflectionHost> {
    reflector: &'a H,
    is_core: bool,
    fatal_error: RefCell<Option<FatalDiagnosticError>>,
}

impl<'a, H: ReflectionHost + ?Sized> ModuleWithProvidersResolver<'a, H> {
    /// Creates a new [`ModuleWithProvidersResolver`].
    pub fn new(reflector: &'a H, is_core: bool) -> Self {
        Self {
            reflector,
            is_core,
            fatal_error: RefCell::new(None),
        }
    }

    /// Takes any [`FatalDiagnosticError`] encountered during `ModuleWithProviders` resolution
    /// (such as [`ErrorCode::NgModuleModuleWithProvidersMissingGeneric`]).
    pub fn take_fatal_error(&self) -> Option<FatalDiagnosticError> {
        self.fatal_error.borrow_mut().take()
    }

    fn reflect_module_from_type_param(
        &self,
        type_node: P<Node>,
        fn_node: P<Node>,
    ) -> Option<P<Node>> {
        if !is_type_reference_node(type_node) {
            return None;
        }

        let raw_type_name = type_node.as_type_reference_node().type_name();
        let type_name = if is_identifier(raw_type_name) {
            Some(raw_type_name)
        } else if is_qualified_name(raw_type_name) {
            Some(raw_type_name.as_qualified_name().right())
        } else {
            None
        }?;

        let imp = self.reflector.get_import_of_identifier(type_name)?;
        if imp.name != "ModuleWithProviders" {
            return None;
        }
        if !self.is_core && imp.from != "@angular/core" {
            return None;
        }

        let type_args = type_node.type_arguments();
        if type_args.len() != 1 {
            let symbol_name = format_mwp_function_name(fn_node);
            let err = FatalDiagnosticError::new(
                ErrorCode::NgModuleModuleWithProvidersMissingGeneric,
                type_node,
                format!(
                    "{symbol_name} returns a ModuleWithProviders type without a generic type argument. \
                     Please add a generic type argument to the ModuleWithProviders type. If this \
                     occurrence is in library code you don't control, please contact the library authors."
                ),
            );
            let mut slot = self.fatal_error.borrow_mut();
            if slot.is_none() {
                *slot = Some(err);
            }
            return None;
        }

        type_node_to_value_expr(type_args[0])
    }

    fn reflect_module_from_literal_type(&self, type_node: P<Node>) -> Option<P<Node>> {
        if !is_intersection_type_node(type_node) {
            return None;
        }

        for &branch in type_node.as_intersection_type_node().types().nodes() {
            if !is_type_literal_node(branch) {
                continue;
            }
            for &member in branch.as_type_literal_node().members().nodes() {
                if member.kind() != Kind::PropertySignature {
                    continue;
                }
                let Some(name_node) = member.name() else {
                    continue;
                };
                if !is_identifier(name_node) || name_node.text() != "ngModule" {
                    continue;
                }
                let Some(ng_module_type) = member.type_node() else {
                    continue;
                };

                let expr = if is_type_query_node(ng_module_type) {
                    entity_name_to_value(ng_module_type.as_type_query_node().expr_name())
                } else {
                    type_node_to_value_expr(ng_module_type)
                };
                if expr.is_some() {
                    return expr;
                }
            }
        }

        None
    }
}

impl<H: ReflectionHost + ?Sized> ForeignFunctionResolver for ModuleWithProvidersResolver<'_, H> {
    fn resolve(
        &self,
        fn_ref: &Reference,
        call_expr: P<Node>,
        resolve_expr: &mut dyn FnMut(P<Node>) -> ResolvedValue,
        unresolvable: DynamicValue,
    ) -> ResolvedValue {
        let Some((fn_decl, raw_type)) = extract_function_return_type(fn_ref.node) else {
            return ResolvedValue::Dynamic(Box::new(unresolvable));
        };

        let Some(value_expr) = self
            .reflect_module_from_type_param(raw_type, fn_decl)
            .or_else(|| self.reflect_module_from_literal_type(raw_type))
        else {
            return ResolvedValue::Dynamic(Box::new(unresolvable));
        };

        let resolved = resolve_expr(value_expr);
        let ResolvedValue::Reference(raw_mod_ref) = resolved else {
            return ResolvedValue::Dynamic(Box::new(unresolvable));
        };

        let Some(cls) = ClassDeclaration::try_from_node(raw_mod_ref.node) else {
            return ResolvedValue::Dynamic(Box::new(unresolvable));
        };

        let ng_module = promote_to_class_reference(&raw_mod_ref, cls, true);
        ResolvedValue::Synthetic(SyntheticValue::new(ResolvedModuleWithProviders {
            ng_module,
            mwp_call: call_expr,
        }))
    }
}

/// Creates a [`ModuleWithProvidersResolver`] for `reflector` and `is_core`.
///
/// Mirrors `createModuleWithProvidersResolver` in `module_with_providers.ts`.
#[inline]
pub fn create_module_with_providers_resolver<H: ReflectionHost + ?Sized>(
    reflector: &H,
    is_core: bool,
) -> ModuleWithProvidersResolver<'_, H> {
    ModuleWithProvidersResolver::new(reflector, is_core)
}

pub(crate) fn promote_to_class_reference(
    raw: &Reference,
    cls: ClassDeclaration,
    mark_synthetic: bool,
) -> Reference<ClassDeclaration> {
    let mut typed = if raw.is_ambient {
        Reference::ambient(cls)
    } else {
        Reference::with_owning_module(cls, raw.best_guess_owning_module.clone())
    };
    for &id in raw.identifiers() {
        if !typed.identifiers().contains(&id) {
            typed.add_identifier(id);
        }
    }
    for &expr in raw.expressions() {
        if !typed.expressions().contains(&expr) {
            typed.add_expression(expr);
        }
    }
    typed.alias.clone_from(&raw.alias);
    typed.synthetic = raw.synthetic || mark_synthetic;
    typed
}

fn extract_function_return_type(node: P<Node>) -> Option<(P<Node>, P<Node>)> {
    if let Some(ret) = node.type_node()
        && !is_variable_declaration(node)
    {
        return Some((node, ret));
    }

    if is_variable_declaration(node)
        && let Some(init) = node.as_variable_declaration().initializer()
    {
        let unwrapped = unwrap_expression(init);
        if let Some(ret) = unwrapped.type_node() {
            return Some((node, ret));
        }
    }

    None
}

fn format_mwp_function_name(fn_node: P<Node>) -> String {
    let parent_prefix = if is_method_declaration(fn_node)
        && let Some(parent) = fn_node.parent()
        && is_class_declaration(parent)
        && let Some(cls_name) = parent.name().filter(|&n| is_identifier(n))
    {
        format!("{}.", cls_name.text())
    } else {
        String::new()
    };

    let fn_name = fn_node
        .name()
        .filter(|&n| is_identifier(n))
        .map_or("anonymous", |n| n.text());

    format!("{parent_prefix}{fn_name}")
}
