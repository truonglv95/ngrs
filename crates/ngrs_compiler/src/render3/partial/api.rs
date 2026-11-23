//! Partial compilation metadata declarations (`ɵɵngDeclare*` shapes consumed by the Angular linker).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/api.ts`

use indexmap::IndexMap;

use crate::core::{ChangeDetectionStrategy, ViewEncapsulation};
use crate::output::output_ast as o;
use crate::render3::r3_factory::FactoryTarget;

/// Common fields present on every `ɵɵngDeclare*` partial declaration object.
#[derive(Debug, Clone, PartialEq)]
pub struct R3PartialDeclaration {
    /// Minimum version of the Angular linker that can process this partial declaration.
    pub min_version: String,
    /// Version number of the Angular compiler used to compile this declaration.
    pub version: String,
    /// Reference to the `@angular/core` ES module.
    pub ng_import: o::Expression,
    /// Reference to the decorated class.
    pub r#type: o::Expression,
}

/// Legacy pre-v18 input mapping in partial directive declarations.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum LegacyInputPartialMapping {
    PublicName(String),
    Aliased {
        binding_property_name: String,
        class_property_name: String,
        transform_function: Option<o::Expression>,
    },
}

/// Structured v17.1+ input metadata entry in partial directive declarations.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareInputMetadata {
    pub class_property_name: String,
    pub public_name: String,
    pub is_signal: bool,
    pub is_required: bool,
    pub transform_function: Option<o::Expression>,
}

/// Input entry value in [`R3DeclareDirectiveMetadata::inputs`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum R3DeclareInputEntry {
    Structured(R3DeclareInputMetadata),
    Legacy(LegacyInputPartialMapping),
}

/// Host binding metadata shape in [`R3DeclareDirectiveMetadata::host`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct R3DeclareHostMetadata {
    pub attributes: Option<IndexMap<String, o::Expression>>,
    pub listeners: IndexMap<String, String>,
    pub properties: Option<IndexMap<String, String>>,
    pub class_attribute: Option<String>,
    pub style_attribute: Option<String>,
}

/// `controlCreate` metadata shape in [`R3DeclareDirectiveMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct R3DeclareControlCreateMetadata {
    pub pass_through_input: Option<String>,
}

/// Shape of the object passed to `ɵɵngDeclareDirective()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareDirectiveMetadata {
    pub base: R3PartialDeclaration,
    pub selector: Option<String>,
    pub inputs: Option<IndexMap<String, R3DeclareInputEntry>>,
    pub outputs: Option<IndexMap<String, String>>,
    pub host: Option<R3DeclareHostMetadata>,
    pub queries: Option<Vec<R3DeclareQueryMetadata>>,
    pub view_queries: Option<Vec<R3DeclareQueryMetadata>>,
    pub providers: Option<o::Expression>,
    pub export_as: Option<Vec<String>>,
    pub uses_inheritance: Option<bool>,
    pub uses_on_changes: Option<bool>,
    pub control_create: Option<R3DeclareControlCreateMetadata>,
    pub is_standalone: Option<bool>,
    pub host_directives: Option<Vec<R3DeclareHostDirectiveMetadata>>,
}

/// Shape of the object passed to `ɵɵngDeclareComponent()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareComponentMetadata {
    pub directive: R3DeclareDirectiveMetadata,
    pub template: o::Expression,
    pub is_inline: Option<bool>,
    pub styles: Option<Vec<String>>,
    pub components: Option<Vec<R3DeclareDirectiveDependencyMetadata>>,
    pub directives: Option<Vec<R3DeclareDirectiveDependencyMetadata>>,
    pub dependencies: Option<Vec<R3DeclareTemplateDependencyMetadata>>,
    pub defer_block_dependencies: Option<Vec<o::Expression>>,
    pub pipes: Option<IndexMap<String, o::Expression>>,
    pub view_providers: Option<o::Expression>,
    pub animations: Option<o::Expression>,
    pub change_detection: Option<ChangeDetectionStrategy>,
    pub encapsulation: Option<ViewEncapsulation>,
    pub preserve_whitespaces: Option<bool>,
}

/// Kind of directive dependency (`'directive'` vs `'component'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum R3DeclareDirectiveDependencyKind {
    Directive,
    Component,
}

/// Directive or component dependency entry in `ɵɵngDeclareComponent({ dependencies })`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareDirectiveDependencyMetadata {
    pub kind: R3DeclareDirectiveDependencyKind,
    pub selector: String,
    pub r#type: o::Expression,
    pub inputs: Option<Vec<String>>,
    pub outputs: Option<Vec<String>>,
    pub export_as: Option<Vec<String>>,
}

/// Pipe dependency entry in `ɵɵngDeclareComponent({ dependencies })`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclarePipeDependencyMetadata {
    pub name: String,
    pub r#type: o::Expression,
}

/// `NgModule` dependency entry in `ɵɵngDeclareComponent({ dependencies })`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareNgModuleDependencyMetadata {
    pub r#type: o::Expression,
}

/// Union of template dependency declarations in [`R3DeclareComponentMetadata::dependencies`].
#[derive(Debug, Clone, PartialEq)]
pub enum R3DeclareTemplateDependencyMetadata {
    Directive(R3DeclareDirectiveDependencyMetadata),
    Pipe(R3DeclarePipeDependencyMetadata),
    NgModule(R3DeclareNgModuleDependencyMetadata),
}

/// Predicate in [`R3DeclareQueryMetadata`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum R3DeclareQueryPredicate {
    Expression(o::Expression),
    Selectors(Vec<String>),
}

/// Query declaration shape in `queries` and `viewQueries`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareQueryMetadata {
    pub property_name: String,
    pub first: Option<bool>,
    pub predicate: R3DeclareQueryPredicate,
    pub descendants: Option<bool>,
    pub emit_distinct_changes_only: Option<bool>,
    pub read: Option<o::Expression>,
    pub r#static: Option<bool>,
    pub is_signal: bool,
}

/// Shape of the object passed to `ɵɵngDeclareNgModule()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareNgModuleMetadata {
    pub base: R3PartialDeclaration,
    pub bootstrap: Option<Vec<o::Expression>>,
    pub declarations: Option<Vec<o::Expression>>,
    pub imports: Option<Vec<o::Expression>>,
    pub exports: Option<Vec<o::Expression>>,
    pub schemas: Option<Vec<o::Expression>>,
    pub id: Option<o::Expression>,
}

/// Shape of the object passed to `ɵɵngDeclareInjector()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareInjectorMetadata {
    pub base: R3PartialDeclaration,
    pub providers: Option<o::Expression>,
    pub imports: Option<Vec<o::Expression>>,
}

/// Shape of the object passed to `ɵɵngDeclarePipe()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclarePipeMetadata {
    pub base: R3PartialDeclaration,
    pub name: String,
    pub pure: Option<bool>,
    pub is_standalone: Option<bool>,
}

/// Constructor dependency list in [`R3DeclareFactoryMetadata`].
#[derive(Debug, Clone, PartialEq)]
pub enum R3DeclareFactoryDeps {
    Valid(Vec<R3DeclareDependencyMetadata>),
    Invalid,
    None,
}

/// Shape of the object passed to `ɵɵngDeclareFactory()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareFactoryMetadata {
    pub base: R3PartialDeclaration,
    pub deps: R3DeclareFactoryDeps,
    pub target: FactoryTarget,
}

/// Shape of the object passed to `ɵɵngDeclareInjectable()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareInjectableMetadata {
    pub base: R3PartialDeclaration,
    pub provided_in: Option<o::Expression>,
    pub use_class: Option<o::Expression>,
    pub use_factory: Option<o::Expression>,
    pub use_existing: Option<o::Expression>,
    pub use_value: Option<o::Expression>,
    pub deps: Option<Vec<R3DeclareDependencyMetadata>>,
}

/// Dependency entry in `ɵɵngDeclareFactory` and `ɵɵngDeclareInjectable`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareDependencyMetadata {
    pub token: Option<o::Expression>,
    pub attribute: Option<bool>,
    pub host: Option<bool>,
    pub optional: Option<bool>,
    pub self_: Option<bool>,
    pub skip_self: Option<bool>,
}

/// Shape of the object passed to `ɵɵngDeclareClassMetadata()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareClassMetadata {
    pub base: R3PartialDeclaration,
    pub decorators: o::Expression,
    pub ctor_parameters: Option<o::Expression>,
    pub prop_decorators: Option<o::Expression>,
}

/// Shape of the object passed to `ɵɵngDeclareClassMetadataAsync()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareClassMetadataAsync {
    pub base: R3PartialDeclaration,
    pub resolve_deferred_deps: o::Expression,
    pub resolve_metadata: o::Expression,
}

/// Host directive entry in [`R3DeclareDirectiveMetadata::host_directives`].
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareHostDirectiveMetadata {
    pub directive: o::Expression,
    pub inputs: Option<Vec<String>>,
    pub outputs: Option<Vec<String>>,
}

/// Shape of the object passed to `ɵɵngDeclareService()`.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeclareServiceMetadata {
    pub base: R3PartialDeclaration,
    pub auto_provided: Option<bool>,
    pub factory: Option<o::Expression>,
}
