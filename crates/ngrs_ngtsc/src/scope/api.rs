//! Core component & `NgModule` scope types and `ComponentScopeReader` trait.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/scope/src/api.ts`.

use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexSet;
use ngrs_compiler::core::SchemaMetadata;

use crate::imports::{Reexport, Reference};
use crate::metadata::{DirectiveMeta, MetaKind, NgModuleMeta, PipeMeta};
use crate::reflection::ClassDeclaration;

/// A directive or pipe dependency inside a [`ScopeData`] or `deferred_dependencies` list.
///
/// Metadata payloads are reference-counted via [`Arc`] so large `NgModule`-based projects with
/// hundreds of modules re-exporting shared UI libraries share a single allocation per directive or
/// pipe instead of deep-cloning `DirectiveMeta` across `O(Modules × Directives)` scopes.
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeDependency {
    Directive(Arc<DirectiveMeta>),
    Pipe(Arc<PipeMeta>),
}

impl ScopeDependency {
    /// Returns the [`MetaKind`] of this dependency.
    #[inline]
    pub const fn kind(&self) -> MetaKind {
        match self {
            Self::Directive(_) => MetaKind::Directive,
            Self::Pipe(_) => MetaKind::Pipe,
        }
    }

    /// Returns the [`Reference<ClassDeclaration>`] of this dependency.
    #[inline]
    pub fn ref_(&self) -> &Reference<ClassDeclaration> {
        match self {
            Self::Directive(d) => &d.r#ref,
            Self::Pipe(p) => &p.r#ref,
        }
    }

    /// Returns a copy of `self` with its [`Reference<ClassDeclaration>`] replaced by `ref_`.
    #[must_use]
    pub fn with_ref(self, ref_: Reference<ClassDeclaration>) -> Self {
        match self {
            Self::Directive(mut d) => {
                if d.r#ref != ref_ {
                    Arc::make_mut(&mut d).r#ref = ref_;
                }
                Self::Directive(d)
            }
            Self::Pipe(mut p) => {
                if p.r#ref != ref_ {
                    Arc::make_mut(&mut p).r#ref = ref_;
                }
                Self::Pipe(p)
            }
        }
    }

    /// Returns a copy of `self` marked as explicitly deferred when `is_explicitly_deferred` is `true`.
    #[must_use]
    pub fn with_deferred_info(
        self,
        is_explicitly_deferred: bool,
        deferred_blocks: Option<IndexSet<String>>,
    ) -> Self {
        if !is_explicitly_deferred {
            return self;
        }
        match self {
            Self::Directive(mut d) => {
                let inner = Arc::make_mut(&mut d);
                inner.is_explicitly_deferred = true;
                inner.deferred_blocks = deferred_blocks;
                Self::Directive(d)
            }
            Self::Pipe(mut p) => {
                let inner = Arc::make_mut(&mut p);
                inner.is_explicitly_deferred = true;
                inner.deferred_blocks = deferred_blocks;
                Self::Pipe(p)
            }
        }
    }

    /// Returns the [`DirectiveMeta`] if this is [`ScopeDependency::Directive`].
    #[inline]
    pub fn as_directive(&self) -> Option<&DirectiveMeta> {
        match self {
            Self::Directive(d) => Some(d.as_ref()),
            Self::Pipe(_) => None,
        }
    }

    /// Returns the [`PipeMeta`] if this is [`ScopeDependency::Pipe`].
    #[inline]
    pub fn as_pipe(&self) -> Option<&PipeMeta> {
        match self {
            Self::Pipe(p) => Some(p.as_ref()),
            Self::Directive(_) => None,
        }
    }
}

impl From<DirectiveMeta> for ScopeDependency {
    fn from(value: DirectiveMeta) -> Self {
        Self::Directive(Arc::new(value))
    }
}

impl From<Arc<DirectiveMeta>> for ScopeDependency {
    fn from(value: Arc<DirectiveMeta>) -> Self {
        Self::Directive(value)
    }
}

impl From<PipeMeta> for ScopeDependency {
    fn from(value: PipeMeta) -> Self {
        Self::Pipe(Arc::new(value))
    }
}

impl From<Arc<PipeMeta>> for ScopeDependency {
    fn from(value: Arc<PipeMeta>) -> Self {
        Self::Pipe(value)
    }
}

/// Dependency entry inside a [`StandaloneScope`] (`DirectiveMeta | PipeMeta | NgModuleMeta`).
#[derive(Debug, Clone, PartialEq)]
pub enum StandaloneScopeDependency {
    Directive(Arc<DirectiveMeta>),
    Pipe(Arc<PipeMeta>),
    NgModule(Arc<NgModuleMeta>),
}

impl StandaloneScopeDependency {
    /// Returns the [`MetaKind`] of this dependency.
    #[inline]
    pub const fn kind(&self) -> MetaKind {
        match self {
            Self::Directive(_) => MetaKind::Directive,
            Self::Pipe(_) => MetaKind::Pipe,
            Self::NgModule(_) => MetaKind::NgModule,
        }
    }

    /// Returns the [`Reference<ClassDeclaration>`] of this dependency.
    #[inline]
    pub fn ref_(&self) -> &Reference<ClassDeclaration> {
        match self {
            Self::Directive(d) => &d.r#ref,
            Self::Pipe(p) => &p.r#ref,
            Self::NgModule(m) => &m.r#ref,
        }
    }

    #[inline]
    pub fn as_directive(&self) -> Option<&DirectiveMeta> {
        match self {
            Self::Directive(d) => Some(d.as_ref()),
            Self::Pipe(_) | Self::NgModule(_) => None,
        }
    }

    #[inline]
    pub fn as_pipe(&self) -> Option<&PipeMeta> {
        match self {
            Self::Pipe(p) => Some(p.as_ref()),
            Self::Directive(_) | Self::NgModule(_) => None,
        }
    }

    #[inline]
    pub fn as_ng_module(&self) -> Option<&NgModuleMeta> {
        match self {
            Self::NgModule(m) => Some(m.as_ref()),
            Self::Directive(_) | Self::Pipe(_) => None,
        }
    }
}

impl From<ScopeDependency> for StandaloneScopeDependency {
    fn from(value: ScopeDependency) -> Self {
        match value {
            ScopeDependency::Directive(d) => Self::Directive(d),
            ScopeDependency::Pipe(p) => Self::Pipe(p),
        }
    }
}

impl From<DirectiveMeta> for StandaloneScopeDependency {
    fn from(value: DirectiveMeta) -> Self {
        Self::Directive(Arc::new(value))
    }
}

impl From<Arc<DirectiveMeta>> for StandaloneScopeDependency {
    fn from(value: Arc<DirectiveMeta>) -> Self {
        Self::Directive(value)
    }
}

impl From<PipeMeta> for StandaloneScopeDependency {
    fn from(value: PipeMeta) -> Self {
        Self::Pipe(Arc::new(value))
    }
}

impl From<Arc<PipeMeta>> for StandaloneScopeDependency {
    fn from(value: Arc<PipeMeta>) -> Self {
        Self::Pipe(value)
    }
}

impl From<NgModuleMeta> for StandaloneScopeDependency {
    fn from(value: NgModuleMeta) -> Self {
        Self::NgModule(Arc::new(value))
    }
}

impl From<Arc<NgModuleMeta>> for StandaloneScopeDependency {
    fn from(value: Arc<NgModuleMeta>) -> Self {
        Self::NgModule(value)
    }
}

/// Data for one of an `NgModule`'s scopes (either compilation scope or export scope).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScopeData {
    pub dependencies: Vec<ScopeDependency>,
    /// Whether some module or component in this scope contains errors and is semantically unreliable.
    pub is_poisoned: bool,
}

/// Export scope of an `NgModule`, containing directives and pipes contributed to importing modules.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExportScope {
    pub exported: ScopeData,
}

/// Resolved scope for a component that cannot be set locally on its component definition (e.g. due
/// to import cycles) and must be patched via remote scoping in the declaring `NgModule`'s file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RemoteScope {
    pub directives: Vec<Reference>,
    pub pipes: Vec<Reference>,
}

/// Discriminant for [`ComponentScope`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComponentScopeKind {
    NgModule,
    Standalone,
}

/// Compilation and export scope computed for a local `NgModule`.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalModuleScope {
    pub kind: ComponentScopeKind,
    pub ng_module: ClassDeclaration,
    pub compilation: ScopeData,
    pub exported: ScopeData,
    pub reexports: Option<Vec<Reexport>>,
    pub schemas: Vec<SchemaMetadata>,
}

impl LocalModuleScope {
    /// Projects this [`LocalModuleScope`] into an [`ExportScope`].
    pub fn to_export_scope(&self) -> ExportScope {
        ExportScope {
            exported: self.exported.clone(),
        }
    }
}

/// Compilation scope computed for a standalone component.
#[derive(Debug, Clone, PartialEq)]
pub struct StandaloneScope {
    pub kind: ComponentScopeKind,
    pub dependencies: Vec<StandaloneScopeDependency>,
    pub deferred_dependencies: Vec<ScopeDependency>,
    pub component: ClassDeclaration,
    pub schemas: Vec<SchemaMetadata>,
    pub is_poisoned: bool,
}

/// Compilation scope of a component (`NgModule` or `Standalone`).
#[derive(Debug, Clone, PartialEq)]
pub enum ComponentScope {
    NgModule(Arc<LocalModuleScope>),
    Standalone(Arc<StandaloneScope>),
}

impl ComponentScope {
    /// Returns the [`ComponentScopeKind`] discriminant.
    #[inline]
    pub const fn kind(&self) -> ComponentScopeKind {
        match self {
            Self::NgModule(_) => ComponentScopeKind::NgModule,
            Self::Standalone(_) => ComponentScopeKind::Standalone,
        }
    }

    /// Returns the active [`SchemaMetadata`] slice for this scope.
    #[inline]
    pub fn schemas(&self) -> &[SchemaMetadata] {
        match self {
            Self::NgModule(s) => &s.schemas,
            Self::Standalone(s) => &s.schemas,
        }
    }

    /// Returns whether this scope is poisoned.
    #[inline]
    pub fn is_poisoned(&self) -> bool {
        match self {
            Self::NgModule(s) => s.compilation.is_poisoned || s.exported.is_poisoned,
            Self::Standalone(s) => s.is_poisoned,
        }
    }

    /// Returns the underlying [`LocalModuleScope`] if `NgModule`.
    #[inline]
    pub fn as_ng_module(&self) -> Option<&LocalModuleScope> {
        match self {
            Self::NgModule(s) => Some(s.as_ref()),
            Self::Standalone(_) => None,
        }
    }

    /// Returns the underlying [`StandaloneScope`] if `Standalone`.
    #[inline]
    pub fn as_standalone(&self) -> Option<&StandaloneScope> {
        match self {
            Self::Standalone(s) => Some(s.as_ref()),
            Self::NgModule(_) => None,
        }
    }
}

impl From<LocalModuleScope> for ComponentScope {
    fn from(value: LocalModuleScope) -> Self {
        Self::NgModule(Arc::new(value))
    }
}

impl From<Arc<LocalModuleScope>> for ComponentScope {
    fn from(value: Arc<LocalModuleScope>) -> Self {
        Self::NgModule(value)
    }
}

impl From<StandaloneScope> for ComponentScope {
    fn from(value: StandaloneScope) -> Self {
        Self::Standalone(Arc::new(value))
    }
}

impl From<Arc<StandaloneScope>> for ComponentScope {
    fn from(value: Arc<StandaloneScope>) -> Self {
        Self::Standalone(value)
    }
}

/// Reads compilation scope and remote scoping metadata for components.
pub trait ComponentScopeReader {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope>;
    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<RemoteScope>;
}

impl<T: ComponentScopeReader + ?Sized> ComponentScopeReader for &T {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        (**self).get_scope_for_component(clazz)
    }

    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<RemoteScope> {
        (**self).get_remote_scope(clazz)
    }
}

impl<T: ComponentScopeReader + ?Sized> ComponentScopeReader for Box<T> {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        (**self).get_scope_for_component(clazz)
    }

    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<RemoteScope> {
        (**self).get_remote_scope(clazz)
    }
}

impl<T: ComponentScopeReader + ?Sized> ComponentScopeReader for Rc<T> {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        (**self).get_scope_for_component(clazz)
    }

    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<RemoteScope> {
        (**self).get_remote_scope(clazz)
    }
}

impl<T: ComponentScopeReader + ?Sized> ComponentScopeReader for Arc<T> {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        (**self).get_scope_for_component(clazz)
    }

    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<RemoteScope> {
        (**self).get_remote_scope(clazz)
    }
}
