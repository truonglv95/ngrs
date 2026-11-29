//! Component analysis and resolution metadata structures (`ComponentAnalysisData`,
//! `ComponentResolutionData`, `DeferredComponentDependency`, `HostBindingNodes`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/src/metadata.ts`.

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput};
use ngrs_compiler::render3::r3_ast::DeferredBlock;
use ngrs_compiler::render3::r3_class_debug_info_compiler::R3ClassDebugInfo;
use ngrs_compiler::render3::r3_class_metadata_compiler::R3ClassMetadata;
use ngrs_compiler::render3::view::api::{
    DeclarationListEmitMode, DeferBlockDepsEmitMode, R3ComponentMetadata,
    R3DeferPerBlockDependency, R3DeferPerComponentDependency, R3TemplateDependencyMetadata,
};
use ngrs_compiler::render3::view::t2_api::LegacyAnimationTriggerNames;
use ngrs_compiler::typecheck::host_bindings::{
    HostBindingDecorator, HostListenerDecorator, HostObjectLiteralBinding,
};
use tsrs_ast::Node;
use tsrs_core::P;

use super::resources::{ParsedTemplateWithSource, StyleUrlMeta};
use crate::imports::Reference;
use crate::metadata::{
    BaseClass, DirectiveResources, DirectiveTypeCheckMeta, HostDirectiveMeta, InputMapping,
};
pub use crate::metadata::ForeignComponentMeta;
use crate::reflection::{ClassDeclaration, Import};

/// Raw AST and source-span nodes representing host bindings on a directive or component.
///
/// Mirrors `HostBindingNodes` in `@angular/compiler-cli/src/ngtsc/annotations/directive/src/shared.ts`.
#[derive(Debug, Clone, Default)]
pub struct HostBindingNodes {
    pub host_object_literal_bindings: Vec<HostObjectLiteralBinding>,
    pub host_binding_decorators: Vec<HostBindingDecorator>,
    pub host_listener_decorators: Vec<HostListenerDecorator>,
    pub raw_nodes: Vec<P<Node>>,
}

/// Analysis output produced during [`super::ComponentDecoratorHandler::analyze`].
///
/// `meta` contains the `R3ComponentMetadata` fields computed at analysis time; `declarations`,
/// `declaration_list_emit_mode`, `defer`, and `has_directive_dependencies` are finalized in
/// [`super::ComponentDecoratorHandler::resolve`].
///
/// Mirrors `ComponentAnalysisData` in
/// `@angular/compiler-cli/src/ngtsc/annotations/component/src/metadata.ts`.
#[derive(Debug, Clone)]
pub struct ComponentAnalysisData {
    pub meta: R3ComponentMetadata<R3TemplateDependencyMetadata>,
    pub base_class: Option<BaseClass>,
    pub type_check_meta: DirectiveTypeCheckMeta,
    pub template: ParsedTemplateWithSource,
    pub class_metadata: Option<R3ClassMetadata>,
    pub class_debug_info: Option<R3ClassDebugInfo>,
    pub inputs: ClassPropertyMapping<InputMapping>,
    pub input_field_names_from_metadata_array: IndexSet<String>,
    pub outputs: ClassPropertyMapping<InputOrOutput>,
    pub providers_requiring_factory: Option<Vec<Reference<ClassDeclaration>>>,
    pub view_providers_requiring_factory: Option<Vec<Reference<ClassDeclaration>>>,
    pub resources: DirectiveResources,
    pub style_urls: Option<Vec<StyleUrlMeta>>,
    pub inline_styles: Option<Vec<String>>,
    pub is_poisoned: bool,
    pub legacy_animation_trigger_names: Option<LegacyAnimationTriggerNames>,
    pub raw_imports: Option<P<Node>>,
    pub resolved_imports: Option<Vec<Reference<ClassDeclaration>>>,
    pub foreign_imports: Option<Vec<ForeignComponentMeta>>,
    pub raw_deferred_imports: Option<P<Node>>,
    pub resolved_deferred_imports: Option<Vec<Reference<ClassDeclaration>>>,
    pub resolved_deferred_imports_by_block:
        Option<IndexMap<String, Vec<Reference<ClassDeclaration>>>>,
    pub explicitly_deferred_types: Option<Vec<R3DeferPerComponentDependency>>,
    pub explicitly_deferred_types_by_block:
        Option<IndexMap<String, Vec<R3DeferPerComponentDependency>>>,
    pub schemas: Option<Vec<SchemaMetadata>>,
    pub decorator: Option<P<Node>>,
    pub decorator_fields: IndexMap<String, P<Node>>,
    pub host_directives: Option<Vec<HostDirectiveMeta>>,
    pub raw_host_directives: Option<P<Node>>,
    pub host_binding_nodes: HostBindingNodes,
}

/// Dependency used within a `@defer` block (`R3DeferPerBlockDependency` + optional resolved
/// class [`Reference`]).
///
/// Mirrors `DeferredComponentDependency` in `metadata.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct DeferredComponentDependency {
    pub dep: R3DeferPerBlockDependency,
    pub declaration: Option<Reference<ClassDeclaration>>,
}

/// Resolution output produced during [`super::ComponentDecoratorHandler::resolve`].
///
/// Mirrors `ComponentResolutionData` in `metadata.ts`.
#[derive(Debug, Clone)]
pub struct ComponentResolutionData {
    pub declarations: Vec<R3TemplateDependencyMetadata>,
    pub declaration_list_emit_mode: DeclarationListEmitMode,
    pub deferrable_decl_to_import_decl: IndexMap<ClassDeclaration, Import>,
    pub defer_per_block_dependencies: Vec<(DeferredBlock, Vec<DeferredComponentDependency>)>,
    pub defer_block_deps_emit_mode: DeferBlockDepsEmitMode,
    pub defer_per_component_dependencies: Vec<R3DeferPerComponentDependency>,
    pub has_directive_dependencies: bool,
    pub used_directive_decls: rustc_hash::FxHashSet<ClassDeclaration>,
    pub used_pipe_names: Vec<String>,
}

impl Default for ComponentResolutionData {
    fn default() -> Self {
        Self {
            declarations: Vec::new(),
            declaration_list_emit_mode: DeclarationListEmitMode::Direct,
            deferrable_decl_to_import_decl: IndexMap::new(),
            defer_per_block_dependencies: Vec::new(),
            defer_block_deps_emit_mode: DeferBlockDepsEmitMode::PerBlock,
            defer_per_component_dependencies: Vec::new(),
            has_directive_dependencies: true,
            used_directive_decls: rustc_hash::FxHashSet::default(),
            used_pipe_names: Vec::new(),
        }
    }
}
