//! Component and directive resource tracking (`ResourceRegistry`, `Resource`, `ExternalResource`,
//! and `DirectiveResources`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/resource_registry.ts`.

use std::cell::RefCell;

use indexmap::{IndexMap, IndexSet};
use tsrs_ast::Node;
use tsrs_core::P;

use crate::file_system::AbsoluteFsPath;
use crate::reflection::ClassDeclaration;

/// Represents an inline (`path == None`) or external (`path == Some(...)`) resource associated
/// with a component or directive, anchored at `node`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Resource {
    pub path: Option<AbsoluteFsPath>,
    pub node: P<Node>,
}

impl Resource {
    /// Creates an inline [`Resource`] (`path = None`).
    pub fn inline(node: P<Node>) -> Self {
        Self { path: None, node }
    }

    /// Creates an external [`Resource`] resolved to `path`.
    pub fn external(path: AbsoluteFsPath, node: P<Node>) -> Self {
        Self {
            path: Some(path),
            node,
        }
    }

    /// Converts this [`Resource`] into an [`ExternalResource`] if `path` is `Some`.
    pub fn as_external(&self) -> Option<ExternalResource> {
        self.path.as_ref().map(|path| ExternalResource {
            path: path.clone(),
            node: self.node,
        })
    }
}

/// An external [`Resource`] guaranteed to have a resolved [`AbsoluteFsPath`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExternalResource {
    pub path: AbsoluteFsPath,
    pub node: P<Node>,
}

/// Returns `true` if `resource` references an external file (`resource.path.is_some()`).
#[inline]
pub fn is_external_resource(resource: &Resource) -> bool {
    resource.path.is_some()
}

/// Inline and external resources of a directive or component.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DirectiveResources {
    pub template: Option<Resource>,
    pub styles: Option<IndexSet<Resource>>,
    pub host_bindings: Option<IndexSet<Resource>>,
}

#[derive(Default)]
struct ResourceRegistryState {
    external_template_to_components: IndexMap<AbsoluteFsPath, IndexSet<ClassDeclaration>>,
    component_to_template: IndexMap<ClassDeclaration, Resource>,
    component_to_styles: IndexMap<ClassDeclaration, IndexSet<Resource>>,
    external_style_to_components: IndexMap<AbsoluteFsPath, IndexSet<ClassDeclaration>>,
    directive_to_host_bindings: IndexMap<ClassDeclaration, IndexSet<Resource>>,
}

/// Tracks bidirectional mappings between external/inline resources (templates, stylesheets, host
/// bindings) and the directives/components that use them.
///
/// Mirrors `ResourceRegistry` in
/// `@angular/compiler-cli/src/ngtsc/metadata/src/resource_registry.ts`.
#[derive(Default)]
pub struct ResourceRegistry {
    state: RefCell<ResourceRegistryState>,
}

impl ResourceRegistry {
    /// Creates an empty [`ResourceRegistry`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `resources` for `directive`.
    pub fn register_resources(&self, resources: DirectiveResources, directive: ClassDeclaration) {
        let mut state = self.state.borrow_mut();
        if let Some(template) = resources.template {
            Self::register_template(&mut state, template, &directive);
        }
        if let Some(styles) = resources.styles {
            for style in styles {
                Self::register_style(&mut state, style, &directive);
            }
        }
        if let Some(host_bindings) = resources.host_bindings {
            state
                .directive_to_host_bindings
                .insert(directive, host_bindings);
        }
    }

    fn register_template(
        state: &mut ResourceRegistryState,
        template_resource: Resource,
        component: &ClassDeclaration,
    ) {
        if let Some(path) = &template_resource.path {
            state
                .external_template_to_components
                .entry(path.clone())
                .or_default()
                .insert(component.clone());
        }
        state
            .component_to_template
            .insert(component.clone(), template_resource);
    }

    fn register_style(
        state: &mut ResourceRegistryState,
        style_resource: Resource,
        component: &ClassDeclaration,
    ) {
        if let Some(path) = &style_resource.path {
            state
                .external_style_to_components
                .entry(path.clone())
                .or_default()
                .insert(component.clone());
        }
        state
            .component_to_styles
            .entry(component.clone())
            .or_default()
            .insert(style_resource);
    }

    /// Returns all components referencing the external template at `template`.
    pub fn get_components_with_template(
        &self,
        template: &AbsoluteFsPath,
    ) -> IndexSet<ClassDeclaration> {
        self.state
            .borrow()
            .external_template_to_components
            .get(template)
            .cloned()
            .unwrap_or_default()
    }

    /// Returns the template [`Resource`] registered for `component`, if any.
    pub fn get_template(&self, component: &ClassDeclaration) -> Option<Resource> {
        self.state
            .borrow()
            .component_to_template
            .get(component)
            .cloned()
    }

    /// Returns all style [`Resource`]s registered for `component`.
    pub fn get_styles(&self, component: &ClassDeclaration) -> IndexSet<Resource> {
        self.state
            .borrow()
            .component_to_styles
            .get(component)
            .cloned()
            .unwrap_or_default()
    }

    /// Returns all components referencing the external stylesheet at `style_url`.
    pub fn get_components_with_style(
        &self,
        style_url: &AbsoluteFsPath,
    ) -> IndexSet<ClassDeclaration> {
        self.state
            .borrow()
            .external_style_to_components
            .get(style_url)
            .cloned()
            .unwrap_or_default()
    }

    /// Returns the host-binding [`Resource`]s registered for `directive`, if any.
    pub fn get_host_bindings(&self, directive: &ClassDeclaration) -> Option<IndexSet<Resource>> {
        self.state
            .borrow()
            .directive_to_host_bindings
            .get(directive)
            .cloned()
    }
}
