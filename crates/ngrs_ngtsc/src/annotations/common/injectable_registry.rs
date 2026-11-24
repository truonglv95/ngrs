//! Registry of classes constructible via Angular dependency injection (`InjectableClassRegistry`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/injectable_registry.ts`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::render3::R3FactoryDeps;
use ngrs_compiler::render3::r3_factory::R3DependencyMetadata;
use ngrs_compiler::render3::view::api::{
    R3DependencyMetadata as R3ViewDependencyMetadata, R3DirectiveDeps,
};

use crate::metadata::has_injectable_fields;
use crate::reflection::{ClassDeclaration, ReflectionHost};

use super::di::{get_constructor_dependencies, unwrap_constructor_dependencies};

/// Dependency-injection constructor metadata recorded for an injectable class.
///
/// Mirrors `InjectableMeta` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/injectable_registry.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct InjectableMeta {
    pub ctor_deps: R3FactoryDeps,
}

impl Default for InjectableMeta {
    fn default() -> Self {
        Self {
            ctor_deps: R3FactoryDeps::None,
        }
    }
}

impl InjectableMeta {
    /// Creates a new [`InjectableMeta`].
    pub fn new(ctor_deps: R3FactoryDeps) -> Self {
        Self { ctor_deps }
    }

    /// Constructs an [`InjectableMeta`] from [`R3DirectiveDeps`].
    pub fn from_directive_deps(deps: &R3DirectiveDeps) -> Self {
        let ctor_deps = match deps {
            R3DirectiveDeps::Valid(list) => {
                R3FactoryDeps::Valid(list.iter().cloned().map(R3DependencyMetadata::from).collect())
            }
            R3DirectiveDeps::Invalid => R3FactoryDeps::Invalid,
            R3DirectiveDeps::None => R3FactoryDeps::None,
        };
        Self { ctor_deps }
    }

    /// Projects [`Self::ctor_deps`] into [`R3DirectiveDeps`].
    pub fn to_directive_deps(&self) -> R3DirectiveDeps {
        match &self.ctor_deps {
            R3FactoryDeps::Valid(list) => R3DirectiveDeps::Valid(
                list.iter()
                    .cloned()
                    .map(R3ViewDependencyMetadata::from)
                    .collect(),
            ),
            R3FactoryDeps::Invalid => R3DirectiveDeps::Invalid,
            R3FactoryDeps::None => R3DirectiveDeps::None,
        }
    }
}

/// Trait abstracting registration and lookup of DI-constructible classes (`@Injectable`,
/// `@Directive`, `@Component`, `@Pipe`, `@NgModule`).
pub trait InjectableRegistry {
    fn register_injectable(&self, declaration: ClassDeclaration, meta: InjectableMeta);
    fn get_injectable_meta(&self, declaration: &ClassDeclaration) -> Option<InjectableMeta>;
}

impl<T: InjectableRegistry + ?Sized> InjectableRegistry for &T {
    fn register_injectable(&self, declaration: ClassDeclaration, meta: InjectableMeta) {
        (**self).register_injectable(declaration, meta);
    }

    fn get_injectable_meta(&self, declaration: &ClassDeclaration) -> Option<InjectableMeta> {
        (**self).get_injectable_meta(declaration)
    }
}

impl<T: InjectableRegistry + ?Sized> InjectableRegistry for Box<T> {
    fn register_injectable(&self, declaration: ClassDeclaration, meta: InjectableMeta) {
        (**self).register_injectable(declaration, meta);
    }

    fn get_injectable_meta(&self, declaration: &ClassDeclaration) -> Option<InjectableMeta> {
        (**self).get_injectable_meta(declaration)
    }
}

impl<T: InjectableRegistry + ?Sized> InjectableRegistry for Rc<T> {
    fn register_injectable(&self, declaration: ClassDeclaration, meta: InjectableMeta) {
        (**self).register_injectable(declaration, meta);
    }

    fn get_injectable_meta(&self, declaration: &ClassDeclaration) -> Option<InjectableMeta> {
        (**self).get_injectable_meta(declaration)
    }
}

impl<T: InjectableRegistry + ?Sized> InjectableRegistry for Arc<T> {
    fn register_injectable(&self, declaration: ClassDeclaration, meta: InjectableMeta) {
        (**self).register_injectable(declaration, meta);
    }

    fn get_injectable_meta(&self, declaration: &ClassDeclaration) -> Option<InjectableMeta> {
        (**self).get_injectable_meta(declaration)
    }
}

/// Keeps track of classes that can be constructed via Angular dependency injection (injectables,
/// directives, components, pipes, modules), falling back to static `.d.ts` Ivy field inspection
/// (`ɵprov` / `ɵfac`) for external classes compiled in other compilation units.
///
/// Mirrors `InjectableClassRegistry` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/injectable_registry.ts`.
pub struct InjectableClassRegistry<'a, H: ReflectionHost + ?Sized = dyn ReflectionHost> {
    host: Option<&'a H>,
    is_core: bool,
    classes: RefCell<IndexMap<ClassDeclaration, InjectableMeta>>,
}

impl Default for InjectableClassRegistry<'_, dyn ReflectionHost> {
    fn default() -> Self {
        Self {
            host: None,
            is_core: false,
            classes: RefCell::new(IndexMap::new()),
        }
    }
}

impl InjectableClassRegistry<'_, dyn ReflectionHost> {
    /// Creates a standalone [`InjectableClassRegistry`] without `.d.ts` reflection fallback.
    pub fn standalone() -> Self {
        Self::default()
    }
}

impl<'a, H: ReflectionHost + ?Sized> InjectableClassRegistry<'a, H> {
    /// Creates a new [`InjectableClassRegistry`].
    pub fn new(host: &'a H, is_core: bool) -> Self {
        Self {
            host: Some(host),
            is_core,
            classes: RefCell::new(IndexMap::new()),
        }
    }

    /// Registers `declaration` as injectable with `meta`.
    pub fn register_injectable(&self, declaration: ClassDeclaration, meta: InjectableMeta) {
        self.classes.borrow_mut().insert(declaration, meta);
    }

    /// Retrieves [`InjectableMeta`] for `declaration` if registered or if `declaration` carries
    /// static Ivy injectable fields (`ɵprov` / `ɵfac`).
    pub fn get_injectable_meta(&self, declaration: &ClassDeclaration) -> Option<InjectableMeta> {
        InjectableRegistry::get_injectable_meta(self, declaration)
    }
}

impl InjectableClassRegistry<'_, dyn ReflectionHost> {
    /// Retrieves [`InjectableMeta`] on a trait-object-backed registry.
    pub fn get_injectable_meta_dyn(&self, declaration: &ClassDeclaration) -> Option<InjectableMeta> {
        InjectableRegistry::get_injectable_meta(self, declaration)
    }
}

impl<H: ReflectionHost + ?Sized> InjectableRegistry for InjectableClassRegistry<'_, H> {
    fn register_injectable(&self, declaration: ClassDeclaration, meta: InjectableMeta) {
        self.classes.borrow_mut().insert(declaration, meta);
    }

    fn get_injectable_meta(&self, declaration: &ClassDeclaration) -> Option<InjectableMeta> {
        if let Some(existing) = self.classes.borrow().get(declaration) {
            return Some(existing.clone());
        }

        let host = self.host?;
        // Convert `&H` (`Sized` or `dyn ReflectionHost`) to `&dyn ReflectionHost` via `ReflectionHost` method dispatch.
        let dyn_host = HostBridge(host);
        if !has_injectable_fields(declaration, &dyn_host) {
            return None;
        }

        let ctor_deps = match get_constructor_dependencies(declaration, &dyn_host, self.is_core) {
            Ok(deps) => unwrap_constructor_dependencies(deps),
            Err(_) => R3FactoryDeps::Invalid,
        };
        let meta = InjectableMeta { ctor_deps };
        self.classes
            .borrow_mut()
            .insert(declaration.clone(), meta.clone());
        Some(meta)
    }
}

struct HostBridge<'b, H: ReflectionHost + ?Sized>(&'b H);

impl<H: ReflectionHost + ?Sized> ReflectionHost for HostBridge<'_, H> {
    fn get_decorators_of_declaration(
        &self,
        declaration: crate::reflection::DeclarationNode,
    ) -> Option<Vec<crate::reflection::Decorator>> {
        self.0.get_decorators_of_declaration(declaration)
    }

    fn get_members_of_class(
        &self,
        clazz: &ClassDeclaration,
    ) -> Vec<crate::reflection::ClassMember> {
        self.0.get_members_of_class(clazz)
    }

    fn get_constructor_parameters(
        &self,
        clazz: &ClassDeclaration,
    ) -> Option<Vec<crate::reflection::CtorParameter>> {
        self.0.get_constructor_parameters(clazz)
    }

    fn get_definition_of_function(
        &self,
        node: tsrs_core::P<tsrs_ast::Node>,
    ) -> Option<crate::reflection::FunctionDefinition> {
        self.0.get_definition_of_function(node)
    }

    fn get_import_of_identifier(
        &self,
        id: tsrs_core::P<tsrs_ast::Node>,
    ) -> Option<crate::reflection::Import> {
        self.0.get_import_of_identifier(id)
    }

    fn get_exports_of_module(
        &self,
        module: tsrs_core::P<tsrs_ast::Node>,
    ) -> Option<IndexMap<String, crate::reflection::Declaration>> {
        self.0.get_exports_of_module(module)
    }

    fn is_class(&self, node: tsrs_core::P<tsrs_ast::Node>) -> bool {
        self.0.is_class(node)
    }

    fn has_base_class(&self, clazz: &ClassDeclaration) -> bool {
        self.0.has_base_class(clazz)
    }

    fn get_base_class_expression(
        &self,
        clazz: &ClassDeclaration,
    ) -> Option<tsrs_core::P<tsrs_ast::Node>> {
        self.0.get_base_class_expression(clazz)
    }

    fn get_generic_arity_of_class(&self, clazz: &ClassDeclaration) -> Option<usize> {
        self.0.get_generic_arity_of_class(clazz)
    }

    fn get_variable_value(
        &self,
        declaration: tsrs_core::P<tsrs_ast::Node>,
    ) -> Option<tsrs_core::P<tsrs_ast::Node>> {
        self.0.get_variable_value(declaration)
    }

    fn is_statically_exported(&self, decl: tsrs_core::P<tsrs_ast::Node>) -> bool {
        self.0.is_statically_exported(decl)
    }

    fn get_declaration_of_identifier(
        &self,
        id: tsrs_core::P<tsrs_ast::Node>,
    ) -> Option<crate::reflection::Declaration> {
        self.0.get_declaration_of_identifier(id)
    }

    fn get_adjacent_name_of_class(
        &self,
        clazz: &ClassDeclaration,
    ) -> tsrs_core::P<tsrs_ast::Node> {
        self.0.get_adjacent_name_of_class(clazz)
    }
}
