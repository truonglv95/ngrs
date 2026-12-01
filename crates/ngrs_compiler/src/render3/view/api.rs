//! Port of `@angular/compiler/src/render3/view/api.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/api.ts`

use indexmap::IndexMap;

use crate::core::{ChangeDetectionStrategy, ViewEncapsulation};
use crate::output::output_ast::Expression;
use crate::render3::r3_ast::{DeferredBlock, Node};
use crate::render3::util::{MaybeForwardRefExpression, R3Reference};
use crate::util::ParseSourceSpan;

/// Constructor dependency metadata for a directive or component parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DependencyMetadata {
    pub token: Option<Expression>,
    pub attribute_name_type: Option<Expression>,
    pub host: bool,
    pub optional: bool,
    pub self_: bool,
    pub skip_self: bool,
}

/// Constructor dependencies (`R3DependencyMetadata[] | 'invalid' | null` in TypeScript).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum R3DirectiveDeps {
    Valid(Vec<R3DependencyMetadata>),
    Invalid,
    #[default]
    None,
}

/// Lifecycle metadata on [`R3DirectiveMetadata`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct R3LifecycleMetadata {
    pub uses_on_changes: bool,
}

/// Metadata for the private `ɵngControlCreate` hook.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct R3ControlCreateMetadata {
    pub pass_through_input: Option<String>,
}

/// Information needed to compile a directive for the Render3 runtime.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DirectiveMetadata {
    pub name: String,
    pub r#type: R3Reference,
    pub type_argument_count: usize,
    pub type_source_span: ParseSourceSpan,
    pub deps: R3DirectiveDeps,
    pub selector: Option<String>,
    pub queries: Vec<R3QueryMetadata>,
    pub view_queries: Vec<R3QueryMetadata>,
    pub host: R3HostMetadata,
    pub lifecycle: R3LifecycleMetadata,
    pub inputs: IndexMap<String, R3InputMetadata>,
    pub outputs: IndexMap<String, String>,
    pub uses_inheritance: bool,
    pub control_create: Option<R3ControlCreateMetadata>,
    pub export_as: Option<Vec<String>>,
    pub providers: Option<Expression>,
    pub is_standalone: bool,
    pub host_directives: Option<Vec<R3HostDirectiveMetadata>>,
    pub legacy_optional_chaining: bool,
    pub enable_css_var_namespacing: bool,
}

/// Defines how dynamic imports for deferred dependencies should be emitted in generated output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DeferBlockDepsEmitMode {
    /// Dynamic imports are grouped on a per-block basis (full compilation mode).
    #[default]
    PerBlock,
    /// Dynamic imports are grouped on a per-component basis (local compilation mode).
    PerComponent,
}

/// Specifies how a list of declaration type references should be emitted into generated code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DeclarationListEmitMode {
    #[default]
    Direct,
    Closure,
    ClosureResolved,
    RuntimeResolved,
}

/// Parsed template information on [`R3ComponentMetadata`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct R3ComponentTemplateMetadata {
    pub nodes: std::sync::Arc<[Node]>,
    pub ng_content_selectors: Vec<String>,
    pub preserve_whitespaces: Option<bool>,
}

/// Change detection setting on [`R3ComponentMetadata`] (`ChangeDetectionStrategy | o.Expression | null`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum R3ChangeDetectionMetadata {
    Strategy(ChangeDetectionStrategy),
    Expression(Expression),
}

/// Information needed to compile a component for the Render3 runtime.
#[derive(Debug, Clone, PartialEq)]
pub struct R3ComponentMetadata<DeclarationT = R3TemplateDependencyMetadata> {
    pub directive: R3DirectiveMetadata,
    pub template: R3ComponentTemplateMetadata,
    pub declarations: Vec<DeclarationT>,
    pub defer: R3ComponentDeferMetadata,
    pub declaration_list_emit_mode: DeclarationListEmitMode,
    pub styles: Vec<String>,
    pub external_styles: Option<Vec<String>>,
    pub encapsulation: ViewEncapsulation,
    pub animations: Option<Expression>,
    pub view_providers: Option<Expression>,
    pub relative_context_file_path: String,
    pub i18n_use_external_ids: bool,
    pub change_detection: Option<R3ChangeDetectionMetadata>,
    pub relative_template_path: Option<String>,
    pub has_directive_dependencies: bool,
    pub raw_imports: Option<Expression>,
    pub foreign_imports: Option<Vec<R3ForeignComponentMetadata>>,
    pub enable_template_source_locations: Option<bool>,
}

/// Information about the deferred blocks in a component's template.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum R3ComponentDeferMetadata {
    PerBlock {
        blocks: Vec<(DeferredBlock, Option<Expression>)>,
    },
    PerComponent {
        dependencies_fn: Option<Expression>,
    },
}

impl R3ComponentDeferMetadata {
    pub const fn mode(&self) -> DeferBlockDepsEmitMode {
        match self {
            Self::PerBlock { .. } => DeferBlockDepsEmitMode::PerBlock,
            Self::PerComponent { .. } => DeferBlockDepsEmitMode::PerComponent,
        }
    }
}

/// Metadata for an individual input on a directive.
#[derive(Debug, Clone, PartialEq)]
pub struct R3InputMetadata {
    pub class_property_name: String,
    pub binding_property_name: String,
    pub required: bool,
    pub is_signal: bool,
    pub transform_function: Option<Expression>,
}

/// Kind of dependency used within a component template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum R3TemplateDependencyKind {
    Directive = 0,
    Pipe = 1,
    NgModule = 2,
}

/// Trait implemented by template dependencies (`R3TemplateDependency` in TypeScript).
pub trait R3TemplateDependency {
    fn kind(&self) -> R3TemplateDependencyKind;
    fn r#type(&self) -> &Expression;
}

/// Directive dependency metadata used in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DirectiveDependencyMetadata {
    pub r#type: Expression,
    pub selector: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub export_as: Option<Vec<String>>,
    pub is_component: bool,
}

/// Pipe dependency metadata used in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct R3PipeDependencyMetadata {
    pub r#type: Expression,
    pub name: String,
}

/// `NgModule` dependency metadata used in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct R3NgModuleDependencyMetadata {
    pub r#type: Expression,
}

/// Union of template dependency metadata (`R3TemplateDependencyMetadata` in TypeScript).
#[derive(Debug, Clone, PartialEq)]
pub enum R3TemplateDependencyMetadata {
    Directive(R3DirectiveDependencyMetadata),
    Pipe(R3PipeDependencyMetadata),
    NgModule(R3NgModuleDependencyMetadata),
}

impl R3TemplateDependency for R3TemplateDependencyMetadata {
    fn kind(&self) -> R3TemplateDependencyKind {
        match self {
            Self::Directive(_) => R3TemplateDependencyKind::Directive,
            Self::Pipe(_) => R3TemplateDependencyKind::Pipe,
            Self::NgModule(_) => R3TemplateDependencyKind::NgModule,
        }
    }

    fn r#type(&self) -> &Expression {
        match self {
            Self::Directive(d) => &d.r#type,
            Self::Pipe(p) => &p.r#type,
            Self::NgModule(m) => &m.r#type,
        }
    }
}

/// Information about a foreign component used in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct R3ForeignComponentMetadata {
    pub name: String,
    pub component: Expression,
}

/// Predicate for a view or content query (`MaybeForwardRefExpression | string[]` in TypeScript).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum R3QueryPredicate {
    Selectors(Vec<String>),
    Expression(MaybeForwardRefExpression),
}

/// Information needed to compile a query (view or content).
#[derive(Debug, Clone, PartialEq)]
pub struct R3QueryMetadata {
    pub property_name: String,
    pub first: bool,
    pub predicate: R3QueryPredicate,
    pub descendants: bool,
    pub emit_distinct_changes_only: bool,
    pub read: Option<Expression>,
    pub r#static: bool,
    pub is_signal: bool,
}

/// Special host attributes (`style` and `class`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct R3HostSpecialAttributes {
    pub style_attr: Option<String>,
    pub class_attr: Option<String>,
}

/// Mappings indicating how a directive/component interacts with its host element.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct R3HostMetadata {
    pub attributes: IndexMap<String, Expression>,
    pub listeners: IndexMap<String, String>,
    pub properties: IndexMap<String, String>,
    pub special_attributes: R3HostSpecialAttributes,
}

/// Information needed to compile a host directive for the Render3 runtime.
#[derive(Debug, Clone, PartialEq)]
pub struct R3HostDirectiveMetadata {
    pub directive: R3Reference,
    pub is_forward_reference: bool,
    pub inputs: Option<IndexMap<String, String>>,
    pub outputs: Option<IndexMap<String, String>>,
}

/// Information needed to compile the defer block resolver function.
#[derive(Debug, Clone, PartialEq)]
pub enum R3DeferResolverFunctionMetadata {
    PerBlock {
        dependencies: Vec<R3DeferPerBlockDependency>,
    },
    PerComponent {
        dependencies: Vec<R3DeferPerComponentDependency>,
    },
}

/// Information about a single dependency of a defer block in `PerBlock` mode.
#[derive(Debug, Clone, PartialEq)]
pub struct R3DeferPerBlockDependency {
    pub type_reference: Expression,
    pub symbol_name: String,
    pub is_deferrable: bool,
    pub import_path: Option<String>,
    pub is_default_import: bool,
}

/// Information about a single dependency of a defer block in `PerComponent` mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R3DeferPerComponentDependency {
    pub symbol_name: String,
    pub import_path: String,
    pub is_default_import: bool,
}
