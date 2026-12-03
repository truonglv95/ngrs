//! Public API types and traits for the Angular Template Type Checker (`TemplateTypeChecker`).
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/typecheck/api/api.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/api/checker.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/api/completion.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/api/context.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/api/scope.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/api/symbols.ts`

use std::ops::Deref;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::expression_parser::ast::{
    AST, ASTWithSource, AbsoluteSourceSpan, BindingPipe, LiteralPrimitive, PropertyRead,
    SafePropertyRead,
};
use ngrs_compiler::render3::r3_ast::{
    self, BoundAttribute, BoundEvent, Element, HostElement, LetDeclaration, Reference as TmplReference,
    Template, TextAttribute, Variable,
};
use ngrs_compiler::render3::view::t2_api::{
    BoundTarget, DirectiveOwner, ForeignComponentMeta as T2ForeignComponentMeta, MatchSource,
    TemplateEntity,
};
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
pub use ngrs_compiler::typecheck::api::{
    TcbDiagnosticBehavior, TypeCheckId, TypeCheckingConfig,
};
use ngrs_compiler::util::{ParseError, ParseSourceFile, ParseSourceSpan};
use tsrs_ast::{Diagnostic, Node, SourceFile, Symbol as TsSymbol};
use tsrs_checker::types::Type as TsType;
use tsrs_core::P;

use crate::annotations::component::resources::{
    SourceMapping as AnnotationSourceMapping, TemplateRelatedMessage as AnnotationRelatedMessage,
};
use crate::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageText, NgRelatedInformation,
};
use crate::file_system::AbsoluteFsPath;
use crate::imports::Reference;
use crate::metadata::{DirectiveMeta, NgModuleMeta, PipeMeta};
use crate::reflection::ClassDeclaration;

/// Unique identifier for a template type-check block (`tcb1`, `tcb2`, ...).
pub type TemplateId = TypeCheckId;

/// Directive metadata consumed during template binding and TCB generation.
///
/// [`crate::metadata::DirectiveMeta`] includes [`crate::metadata::DirectiveTypeCheckMeta`] fields,
/// [`crate::metadata::InputMapping`]s, `host_directives`, `is_standalone`, `is_explicitly_deferred`,
/// and implements [`ngrs_compiler::render3::view::t2_api::DirectiveMeta`].
pub type TypeCheckableDirectiveMeta = DirectiveMeta;

/// Configuration flags controlling Angular template type-checking strictness and behavior.
///
/// Mirrors `TypeCheckingConfig` in `@angular/compiler` and `@angular/compiler-cli/src/ngtsc/typecheck/api`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeCheckConfig {
    pub apply_template_context_guards: bool,
    pub check_queries: bool,
    pub check_template_bodies: bool,
    pub always_check_schema_in_template_bodies: bool,
    pub check_type_of_input_bindings: bool,
    pub honor_access_modifiers_for_input_bindings: bool,
    pub strict_null_input_bindings: bool,
    pub check_type_of_attributes: bool,
    pub check_type_of_dom_bindings: bool,
    pub check_type_of_output_events: bool,
    pub check_type_of_animation_events: bool,
    pub check_type_of_dom_events: bool,
    pub check_unclaimed_event_names: bool,
    pub check_type_of_dom_references: bool,
    pub check_type_of_non_dom_references: bool,
    pub check_type_of_pipes: bool,
    pub strict_safe_navigation_types: bool,
    pub use_inline_type_constructors: bool,
    pub suggestions_for_suboptimal_type_inference: bool,
    pub control_flow_prevent_content_projection: TcbDiagnosticBehavior,
    pub unused_standalone_imports: TcbDiagnosticBehavior,
    pub enable_template_type_checker: bool,
    pub use_context_generic_type: bool,
    pub strict_literal_types: bool,
    pub allow_signals_in_two_way_bindings: bool,
    pub allow_dom_event_assertion: bool,
    pub check_control_flow_bodies: bool,
    pub check_unknown_elements: bool,
    pub check_type_of_ng_template_bindings: bool,
}

impl Default for TypeCheckConfig {
    fn default() -> Self {
        Self::strict()
    }
}

impl TypeCheckConfig {
    /// Strict template type-checking configuration (`strictTemplates: true`).
    pub fn strict() -> Self {
        Self {
            apply_template_context_guards: true,
            check_queries: false,
            check_template_bodies: true,
            always_check_schema_in_template_bodies: true,
            check_type_of_input_bindings: true,
            honor_access_modifiers_for_input_bindings: true,
            strict_null_input_bindings: true,
            check_type_of_attributes: true,
            check_type_of_dom_bindings: false,
            check_type_of_output_events: true,
            check_type_of_animation_events: true,
            check_type_of_dom_events: true,
            check_unclaimed_event_names: false,
            check_type_of_dom_references: true,
            check_type_of_non_dom_references: true,
            check_type_of_pipes: true,
            strict_safe_navigation_types: true,
            use_inline_type_constructors: true,
            suggestions_for_suboptimal_type_inference: false,
            control_flow_prevent_content_projection: TcbDiagnosticBehavior::Warning,
            unused_standalone_imports: TcbDiagnosticBehavior::Warning,
            enable_template_type_checker: false,
            use_context_generic_type: true,
            strict_literal_types: true,
            allow_signals_in_two_way_bindings: true,
            allow_dom_event_assertion: true,
            check_control_flow_bodies: true,
            check_unknown_elements: true,
            check_type_of_ng_template_bindings: true,
        }
    }

    /// Basic (non-strict) template type-checking configuration (`strictTemplates: false`).
    pub fn basic() -> Self {
        Self {
            apply_template_context_guards: false,
            check_queries: false,
            check_template_bodies: false,
            always_check_schema_in_template_bodies: true,
            check_type_of_input_bindings: false,
            honor_access_modifiers_for_input_bindings: false,
            strict_null_input_bindings: false,
            check_type_of_attributes: false,
            check_type_of_dom_bindings: false,
            check_type_of_output_events: false,
            check_type_of_animation_events: false,
            check_type_of_dom_events: false,
            check_unclaimed_event_names: false,
            check_type_of_dom_references: false,
            check_type_of_non_dom_references: true,
            check_type_of_pipes: false,
            strict_safe_navigation_types: false,
            use_inline_type_constructors: true,
            suggestions_for_suboptimal_type_inference: true,
            control_flow_prevent_content_projection: TcbDiagnosticBehavior::Warning,
            unused_standalone_imports: TcbDiagnosticBehavior::Warning,
            enable_template_type_checker: false,
            use_context_generic_type: false,
            strict_literal_types: false,
            allow_signals_in_two_way_bindings: true,
            allow_dom_event_assertion: true,
            check_control_flow_bodies: false,
            check_unknown_elements: true,
            check_type_of_ng_template_bindings: false,
        }
    }

    /// Projects this configuration into `ngrs_compiler`'s [`TypeCheckingConfig`].
    pub fn to_compiler_config(&self) -> TypeCheckingConfig {
        TypeCheckingConfig {
            check_type_of_input_bindings: self.check_type_of_input_bindings,
            honor_access_modifiers_for_input_bindings: self
                .honor_access_modifiers_for_input_bindings,
            strict_null_input_bindings: self.strict_null_input_bindings,
            check_type_of_attributes: self.check_type_of_attributes,
            check_type_of_dom_bindings: self.check_type_of_dom_bindings,
            check_type_of_output_events: self.check_type_of_output_events,
            check_type_of_animation_events: self.check_type_of_animation_events,
            check_type_of_dom_events: self.check_type_of_dom_events,
            check_unclaimed_event_names: self.check_unclaimed_event_names,
            check_type_of_dom_references: self.check_type_of_dom_references,
            check_type_of_non_dom_references: self.check_type_of_non_dom_references,
            enable_template_type_checker: self.enable_template_type_checker,
            check_type_of_pipes: self.check_type_of_pipes,
            apply_template_context_guards: self.apply_template_context_guards,
            strict_safe_navigation_types: self.strict_safe_navigation_types,
            check_template_bodies: self.check_template_bodies,
            always_check_schema_in_template_bodies: self.always_check_schema_in_template_bodies,
            control_flow_preventing_content_projection: self
                .control_flow_prevent_content_projection,
            unused_standalone_imports: self.unused_standalone_imports,
            use_context_generic_type: self.use_context_generic_type,
            strict_literal_types: self.strict_literal_types,
            use_inline_type_constructors: self.use_inline_type_constructors,
            allow_signals_in_two_way_bindings: self.allow_signals_in_two_way_bindings,
            allow_dom_event_assertion: self.allow_dom_event_assertion,
            check_control_flow_bodies: self.check_control_flow_bodies,
            check_unknown_elements: self.check_unknown_elements,
            check_type_of_ng_template_bindings: self.check_type_of_ng_template_bindings,
        }
    }
}

impl From<TypeCheckingConfig> for TypeCheckConfig {
    fn from(cfg: TypeCheckingConfig) -> Self {
        let suggestions_for_suboptimal_type_inference = !cfg.apply_template_context_guards;
        Self {
            apply_template_context_guards: cfg.apply_template_context_guards,
            check_queries: false,
            check_template_bodies: cfg.check_template_bodies,
            always_check_schema_in_template_bodies: cfg.always_check_schema_in_template_bodies,
            check_type_of_input_bindings: cfg.check_type_of_input_bindings,
            honor_access_modifiers_for_input_bindings: cfg
                .honor_access_modifiers_for_input_bindings,
            strict_null_input_bindings: cfg.strict_null_input_bindings,
            check_type_of_attributes: cfg.check_type_of_attributes,
            check_type_of_dom_bindings: cfg.check_type_of_dom_bindings,
            check_type_of_output_events: cfg.check_type_of_output_events,
            check_type_of_animation_events: cfg.check_type_of_animation_events,
            check_type_of_dom_events: cfg.check_type_of_dom_events,
            check_unclaimed_event_names: cfg.check_unclaimed_event_names,
            check_type_of_dom_references: cfg.check_type_of_dom_references,
            check_type_of_non_dom_references: cfg.check_type_of_non_dom_references,
            check_type_of_pipes: cfg.check_type_of_pipes,
            strict_safe_navigation_types: cfg.strict_safe_navigation_types,
            use_inline_type_constructors: cfg.use_inline_type_constructors,
            suggestions_for_suboptimal_type_inference,
            control_flow_prevent_content_projection: cfg
                .control_flow_preventing_content_projection,
            unused_standalone_imports: cfg.unused_standalone_imports,
            enable_template_type_checker: cfg.enable_template_type_checker,
            use_context_generic_type: cfg.use_context_generic_type,
            strict_literal_types: cfg.strict_literal_types,
            allow_signals_in_two_way_bindings: cfg.allow_signals_in_two_way_bindings,
            allow_dom_event_assertion: cfg.allow_dom_event_assertion,
            check_control_flow_bodies: cfg.check_control_flow_bodies,
            check_unknown_elements: cfg.check_unknown_elements,
            check_type_of_ng_template_bindings: cfg.check_type_of_ng_template_bindings,
        }
    }
}

impl From<&TypeCheckConfig> for TypeCheckingConfig {
    fn from(cfg: &TypeCheckConfig) -> Self {
        cfg.to_compiler_config()
    }
}

impl From<TypeCheckConfig> for TypeCheckingConfig {
    fn from(cfg: TypeCheckConfig) -> Self {
        cfg.to_compiler_config()
    }
}

/// Source mapping linking a parsed template or host binding back to its TypeScript expression or
/// external HTML file.
///
/// Mirrors `SourceMapping` in `@angular/compiler-cli/src/ngtsc/typecheck/api/api.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateSourceMapping {
    /// Direct mapping to an inline string literal in the same TypeScript `SourceFile`, where
    /// `ParseSourceSpan` byte offsets map directly into that `SourceFile`.
    Direct { node: P<Node> },
    /// Indirect mapping to an inline expression (e.g. concatenated/computed template string) whose
    /// `ParseSourceSpan` offsets are relative to `template` rather than `component_class`'s file.
    Indirect {
        component_class: ClassDeclaration,
        node: P<Node>,
        template: Arc<str>,
    },
    /// Mapping to an external HTML file referenced via `templateUrl`, where `ParseSourceSpan`
    /// offsets are byte offsets into `template` (`template_url`).
    External {
        component_class: ClassDeclaration,
        node: P<Node>,
        template: Arc<str>,
        template_url: String,
    },
}

/// Alias matching Angular's `SourceMapping` name.
pub type SourceMapping = TemplateSourceMapping;

impl TemplateSourceMapping {
    /// Returns the TypeScript AST expression node associated with this mapping (`template`,
    /// `templateUrl`, or host binding expression).
    pub const fn node(&self) -> P<Node> {
        match self {
            Self::Direct { node } | Self::Indirect { node, .. } | Self::External { node, .. } => {
                *node
            }
        }
    }
}

impl From<AnnotationSourceMapping> for TemplateSourceMapping {
    fn from(value: AnnotationSourceMapping) -> Self {
        match value {
            AnnotationSourceMapping::Direct { node } => Self::Direct { node },
            AnnotationSourceMapping::Indirect {
                component_class,
                node,
                template,
            } => Self::Indirect {
                component_class,
                node,
                template,
            },
            AnnotationSourceMapping::External {
                component_class,
                node,
                template,
                template_url,
            } => Self::External {
                component_class,
                node,
                template,
                template_url,
            },
        }
    }
}

impl From<TemplateSourceMapping> for AnnotationSourceMapping {
    fn from(value: TemplateSourceMapping) -> Self {
        match value {
            TemplateSourceMapping::Direct { node } => Self::Direct { node },
            TemplateSourceMapping::Indirect {
                component_class,
                node,
                template,
            } => Self::Indirect {
                component_class,
                node,
                template,
            },
            TemplateSourceMapping::External {
                component_class,
                node,
                template,
                template_url,
            } => Self::External {
                component_class,
                node,
                template,
                template_url,
            },
        }
    }
}

/// Mapping of a TCB [`TemplateId`] to an [`AbsoluteSourceSpan`] in the template or host bindings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceLocation {
    pub id: TemplateId,
    pub span: AbsoluteSourceSpan,
}

impl SourceLocation {
    pub fn new(id: impl Into<TemplateId>, span: AbsoluteSourceSpan) -> Self {
        Self {
            id: id.into(),
            span,
        }
    }
}

/// Full mapping from a TCB node back to its [`SourceLocation`], [`TemplateSourceMapping`], and
/// resolved [`ParseSourceSpan`] (with file, byte offsets, lines, and columns).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullTemplateMapping {
    pub source_location: SourceLocation,
    pub source_mapping: TemplateSourceMapping,
    pub span: ParseSourceSpan,
}

/// Alias matching Angular's `FullSourceMapping` name.
pub type FullSourceMapping = FullTemplateMapping;

/// Secondary location/message attached to `make_template_diagnostic`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateRelatedMessage {
    pub text: String,
    pub start: u32,
    pub end: u32,
    pub source_file: Option<P<SourceFile>>,
}

impl TemplateRelatedMessage {
    pub fn new(
        text: impl Into<String>,
        start: u32,
        end: u32,
        source_file: Option<P<SourceFile>>,
    ) -> Self {
        Self {
            text: text.into(),
            start,
            end,
            source_file,
        }
    }
}

impl From<AnnotationRelatedMessage> for TemplateRelatedMessage {
    fn from(rm: AnnotationRelatedMessage) -> Self {
        Self {
            text: rm.text,
            start: rm.start,
            end: rm.end,
            source_file: rm.source_file,
        }
    }
}

/// Additional deprecation metadata preserved when translating deprecated TCB diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeprecatedDiagnosticInfo {
    pub reports_deprecated: bool,
    pub related_messages: Vec<NgRelatedInformation>,
}

/// Diagnostic produced during template or host-binding type-checking, carrying the underlying
/// [`NgDiagnostic`], the owning component's TypeScript [`SourceFile`], the [`TemplateId`], and the
/// resolved [`ParseSourceSpan`] (with exact file, byte offset, line, column, and snippet access).
///
/// Mirrors `TemplateDiagnostic` and `NgTemplateDiagnostic` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/api/api.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateDiagnostic {
    /// Underlying Angular/TypeScript diagnostic (`file` points at the `.html` or inline `.ts` file).
    pub diagnostic: NgDiagnostic,
    /// The TypeScript [`SourceFile`] declaring the component or directive whose template produced
    /// this diagnostic.
    pub source_file: Option<P<SourceFile>>,
    /// The [`TemplateId`] (`TypeCheckId`) of the component or directive.
    pub type_check_id: TemplateId,
    /// Exact [`ParseSourceSpan`] (file, byte offset, line, column) in the template or host file.
    pub span: Option<ParseSourceSpan>,
    /// Optional strongly-typed [`ErrorCode`] when created via `make_template_diagnostic`.
    pub error_code: Option<ErrorCode>,
}

/// Alias matching Angular's `NgTemplateDiagnostic`.
pub type NgTemplateDiagnostic = TemplateDiagnostic;

impl TemplateDiagnostic {
    /// Returns the source text snippet highlighted by this diagnostic, if available.
    pub fn snippet(&self) -> Option<&str> {
        if let Some(span) = &self.span {
            let content = &span.start.file.content;
            let start = span.start.offset.min(content.len());
            let end = span.end.offset.min(content.len());
            if start <= end
                && content.is_char_boundary(start)
                && content.is_char_boundary(end)
            {
                return Some(&content[start..end]);
            }
        }
        let sf = self.diagnostic.file?;
        let text = sf.text();
        let start = (self.diagnostic.start? as usize).min(text.len());
        let end = start
            .saturating_add(self.diagnostic.length.unwrap_or(0) as usize)
            .min(text.len());
        if start <= end && text.is_char_boundary(start) && text.is_char_boundary(end) {
            Some(&text[start..end])
        } else {
            None
        }
    }

    /// Returns `(line, column)` (0-based) of the diagnostic start location, if available.
    pub fn line_and_column(&self) -> Option<(usize, usize)> {
        if let Some(span) = &self.span {
            return Some((span.start.line as usize, span.start.col as usize));
        }
        let sf = self.diagnostic.file?;
        let start = self.diagnostic.start?;
        let (line, col) = crate::util::line_and_character_of_position(&sf, start);
        Some((line, col as usize))
    }

    /// Converts this [`TemplateDiagnostic`] into an [`NgDiagnostic`].
    pub fn into_ng_diagnostic(self) -> NgDiagnostic {
        self.diagnostic
    }

    /// Converts this [`TemplateDiagnostic`] into a `tsrs_ast` [`P<Diagnostic>`].
    pub fn to_ts_diagnostic(&self) -> P<Diagnostic> {
        self.diagnostic.to_ts_diagnostic()
    }
}

impl Deref for TemplateDiagnostic {
    type Target = NgDiagnostic;

    fn deref(&self) -> &Self::Target {
        &self.diagnostic
    }
}

impl From<TemplateDiagnostic> for NgDiagnostic {
    fn from(value: TemplateDiagnostic) -> Self {
        value.diagnostic
    }
}

impl From<&TemplateDiagnostic> for P<Diagnostic> {
    fn from(value: &TemplateDiagnostic) -> Self {
        value.diagnostic.to_ts_diagnostic()
    }
}

/// Metadata required in addition to a component class in order to generate a Type Check Block (TCB).
///
/// Mirrors `TypeCheckBlockMetadata` in `@angular/compiler-cli/src/ngtsc/typecheck/api/api.ts`.
#[derive(Clone)]
pub struct TypeCheckBlockMetadata {
    pub id: TemplateId,
    pub bound_target: Arc<dyn BoundTarget<TypeCheckableDirectiveMeta> + Send + Sync>,
    pub pipes: Option<Arc<IndexMap<String, PipeMeta>>>,
    pub schemas: Vec<SchemaMetadata>,
    pub is_standalone: bool,
    pub preserve_whitespaces: bool,
}

impl std::fmt::Debug for TypeCheckBlockMetadata {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TypeCheckBlockMetadata")
            .field("id", &self.id)
            .field("pipes", &self.pipes)
            .field("schemas", &self.schemas)
            .field("is_standalone", &self.is_standalone)
            .field("preserve_whitespaces", &self.preserve_whitespaces)
            .finish_non_exhaustive()
    }
}

/// Options for querying potential Angular directives/elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GetPotentialAngularMetaOptions {
    pub include_external_module: bool,
}

// ============================================================================
// Scope & Potential Import / Directive / Pipe Types (`api/scope.ts`)
// ============================================================================

/// Kind of Angular trait targeted by a [`PotentialImport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PotentialImportKind {
    NgModule,
    Standalone,
}

/// Possible import suggestion for bringing a directive or pipe into a component's scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PotentialImport {
    pub kind: PotentialImportKind,
    /// Module specifier to import from, or `None` if `symbol_name` is already in scope locally.
    pub module_specifier: Option<String>,
    pub symbol_name: String,
    pub is_forward_reference: bool,
}

/// Mode controlling how [`TemplateTypeChecker::get_potential_imports_for`] resolves standalone vs
/// `NgModule` imports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PotentialImportMode {
    #[default]
    Normal,
    ForceDirect,
}

/// Completion entry metadata for a re-exported or module-exported Angular symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsCompletionEntryInfo {
    pub ts_completion_entry_symbol_file_name: String,
    pub ts_completion_entry_symbol_name: String,
}

/// Lightweight reference to a symbol in a TypeScript source file without retaining AST nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SymbolReference {
    pub file_path: String,
    pub position: u32,
    pub name: String,
    pub module_specifier: Option<String>,
}

/// Metadata on a directive available (or potentially importable) in a component template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PotentialDirective {
    pub r#ref: SymbolReference,
    pub ng_module: Option<ClassDeclaration>,
    pub selector: Option<String>,
    pub is_component: bool,
    pub is_structural: bool,
    pub is_in_scope: bool,
    pub ts_completion_entry_infos: Option<Vec<TsCompletionEntryInfo>>,
}

/// Metadata on a pipe available (or potentially importable) in a component template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PotentialPipe {
    pub r#ref: SymbolReference,
    pub name: Option<String>,
    pub is_in_scope: bool,
    pub ts_completion_entry_infos: Option<Vec<TsCompletionEntryInfo>>,
}

/// Resolved module export specifier and export name for a potential directive import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectiveModuleExportDetails {
    pub module_specifier: String,
    pub export_name: String,
}

/// Resolver customizing module specifiers for [`TemplateTypeChecker::get_potential_imports_for`].
pub trait PotentialDirectiveModuleSpecifierResolver {
    fn resolve(
        &self,
        to_import: &Reference<ClassDeclaration>,
        import_on: Option<P<Node>>,
    ) -> Option<DirectiveModuleExportDetails>;
}

/// Attribute-to-property mapping entry returned by [`TemplateTypeChecker::get_potential_dom_bindings`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PotentialDomBinding {
    pub attribute: String,
    pub property: String,
}

// ============================================================================
// Template Symbols (`api/symbols.ts`)
// ============================================================================

/// Location of a TypeScript AST node inside a `.ngtypecheck.ts` shim or inline TCB source file.
#[derive(Debug, Clone)]
pub struct TcbLocation {
    /// Fully qualified path of the file containing the generated TypeScript TCB code.
    pub tcb_path: AbsoluteFsPath,
    /// `true` if `tcb_path` is a `.ngtypecheck.ts` shim file; `false` if inline in a user `.ts` file.
    pub is_shim_file: bool,
    /// 0-based byte offset in `tcb_path` where the target node begins.
    pub position_in_file: u32,
    /// Optional 0-based end byte offset in `tcb_path` used to disambiguate enclosing expressions.
    pub end_in_file: Option<u32>,
    /// Optional pre-resolved TypeScript AST node inside `tcb_path`, avoiding repeated
    /// `get_token_at_position` AST searches when querying types/symbols.
    pub resolved_node: Option<P<Node>>,
}

impl PartialEq for TcbLocation {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.position_in_file == other.position_in_file
            && self.end_in_file == other.end_in_file
            && self.is_shim_file == other.is_shim_file
            && self.tcb_path == other.tcb_path
    }
}

impl Eq for TcbLocation {}

impl std::hash::Hash for TcbLocation {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.tcb_path.hash(state);
        self.is_shim_file.hash(state);
        self.position_in_file.hash(state);
        self.end_in_file.hash(state);
    }
}

impl TcbLocation {
    pub fn new(tcb_path: AbsoluteFsPath, is_shim_file: bool, position_in_file: u32) -> Self {
        Self {
            tcb_path,
            is_shim_file,
            position_in_file,
            end_in_file: None,
            resolved_node: None,
        }
    }

    pub fn new_with_node(
        tcb_path: AbsoluteFsPath,
        is_shim_file: bool,
        position_in_file: u32,
        node: P<Node>,
    ) -> Self {
        Self {
            tcb_path,
            is_shim_file,
            position_in_file,
            end_in_file: None,
            resolved_node: Some(node),
        }
    }

    pub fn with_end(
        tcb_path: AbsoluteFsPath,
        is_shim_file: bool,
        position_in_file: u32,
        end_in_file: u32,
    ) -> Self {
        Self {
            tcb_path,
            is_shim_file,
            position_in_file,
            end_in_file: Some(end_in_file),
            resolved_node: None,
        }
    }

    pub fn with_end_and_node(
        tcb_path: AbsoluteFsPath,
        is_shim_file: bool,
        position_in_file: u32,
        end_in_file: u32,
        node: P<Node>,
    ) -> Self {
        Self {
            tcb_path,
            is_shim_file,
            position_in_file,
            end_in_file: Some(end_in_file),
            resolved_node: Some(node),
        }
    }
}

/// Discriminant identifying the kind of a template [`Symbol`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    Input,
    Output,
    Binding,
    Reference,
    Variable,
    Directive,
    Element,
    Template,
    Expression,
    DomBinding,
    Pipe,
    SelectorlessComponent,
    SelectorlessDirective,
    LetDeclaration,
}

/// Semantic representation of an entity in an Angular component template.
///
/// Mirrors `Symbol` in `@angular/compiler-cli/src/ngtsc/typecheck/api/symbols.ts`.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Symbol {
    InputBinding(InputBindingSymbol),
    OutputBinding(OutputBindingSymbol),
    Element(ElementSymbol),
    Template(TemplateSymbol),
    Directive(DirectiveSymbol),
    Reference(ReferenceSymbol),
    Variable(VariableSymbol),
    Expression(ExpressionSymbol),
    Pipe(PipeSymbol),
    DomBinding(DomBindingSymbol),
    SelectorlessComponent(SelectorlessComponentSymbol),
    SelectorlessDirective(SelectorlessDirectiveSymbol),
    LetDeclaration(LetDeclarationSymbol),
}

impl Symbol {
    /// Returns the [`SymbolKind`] discriminant of this [`Symbol`].
    pub const fn kind(&self) -> SymbolKind {
        match self {
            Self::InputBinding(_) => SymbolKind::Input,
            Self::OutputBinding(_) => SymbolKind::Output,
            Self::Element(_) => SymbolKind::Element,
            Self::Template(_) => SymbolKind::Template,
            Self::Directive(_) => SymbolKind::Directive,
            Self::Reference(_) => SymbolKind::Reference,
            Self::Variable(_) => SymbolKind::Variable,
            Self::Expression(_) => SymbolKind::Expression,
            Self::Pipe(_) => SymbolKind::Pipe,
            Self::DomBinding(_) => SymbolKind::DomBinding,
            Self::SelectorlessComponent(_) => SymbolKind::SelectorlessComponent,
            Self::SelectorlessDirective(_) => SymbolKind::SelectorlessDirective,
            Self::LetDeclaration(_) => SymbolKind::LetDeclaration,
        }
    }

    /// Returns the primary [`TcbLocation`] used for symbol lookup (`getTsSymbolOfSymbol`).
    pub fn primary_tcb_location(&self) -> Option<&TcbLocation> {
        match self {
            Self::Element(s) => Some(&s.tcb_location),
            Self::Directive(s) => Some(&s.tcb_location),
            Self::Expression(s) => Some(&s.tcb_location),
            Self::Pipe(s) => Some(&s.tcb_location),
            Self::SelectorlessComponent(s) => Some(&s.tcb_location),
            Self::SelectorlessDirective(s) => Some(&s.tcb_location),
            Self::Reference(s) => Some(&s.target_location),
            Self::Variable(s) => Some(&s.initializer_location),
            Self::LetDeclaration(s) => Some(&s.initializer_location),
            Self::InputBinding(s) => s.bindings.first().map(|b| &b.tcb_location),
            Self::OutputBinding(s) => s.bindings.first().map(|b| &b.tcb_location),
            Self::Template(_) | Self::DomBinding(_) => None,
        }
    }

    /// Returns the [`TcbLocation`] used for type resolution (`getTypeOfSymbol`).
    pub fn type_tcb_location(&self) -> Option<&TcbLocation> {
        match self {
            Self::Expression(s) => Some(s.tcb_type_location.as_ref().unwrap_or(&s.tcb_location)),
            Self::Variable(s) => Some(&s.local_var_location),
            Self::LetDeclaration(s) => Some(&s.local_var_location),
            Self::InputBinding(s) => s
                .bindings
                .first()
                .map(|b| b.tcb_type_location.as_ref().unwrap_or(&b.tcb_location)),
            Self::OutputBinding(s) => s
                .bindings
                .first()
                .map(|b| b.tcb_type_location.as_ref().unwrap_or(&b.tcb_location)),
            other => other.primary_tcb_location(),
        }
    }
}

/// Representation of an expression in a component template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionSymbol {
    pub tcb_location: TcbLocation,
    pub tcb_type_location: Option<TcbLocation>,
}

/// Target of a [`BindingSymbol`] (`DirectiveSymbol | ElementSymbol | TemplateSymbol`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum BindingTargetSymbol {
    Directive(DirectiveSymbol),
    Element(ElementSymbol),
    Template(TemplateSymbol),
}

/// Single resolved input or output binding on a directive, element, or template.
#[derive(Debug, Clone, PartialEq)]
pub struct BindingSymbol {
    pub target: BindingTargetSymbol,
    pub tcb_location: TcbLocation,
    pub tcb_type_location: Option<TcbLocation>,
}

/// Representation of an input binding in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct InputBindingSymbol {
    pub bindings: Vec<BindingSymbol>,
}

/// Representation of an output binding in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputBindingSymbol {
    pub bindings: Vec<BindingSymbol>,
}

/// Target of a template `#ref` [`ReferenceSymbol`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum ReferenceSymbolTarget {
    Element(Element),
    Template(Template),
    Directive(SymbolReference),
}

/// Representation of a local `#ref` reference in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceSymbol {
    pub target: ReferenceSymbolTarget,
    pub declaration: TmplReference,
    pub target_location: TcbLocation,
    pub reference_var_location: TcbLocation,
}

/// Representation of a `let-` or control-flow context variable in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct VariableSymbol {
    pub declaration: Variable,
    pub local_var_location: TcbLocation,
    pub initializer_location: TcbLocation,
}

/// Representation of an `@let` declaration in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct LetDeclarationSymbol {
    pub declaration: LetDeclaration,
    pub local_var_location: TcbLocation,
    pub initializer_location: TcbLocation,
}

/// Representation of an HTML/custom element in a component template.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementSymbol {
    pub directives: Vec<DirectiveSymbol>,
    pub tcb_location: TcbLocation,
    pub template_node: Element,
}

/// Representation of an `<ng-template>` or structural microsyntax template node.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateSymbol {
    pub directives: Vec<DirectiveSymbol>,
    pub template_node: Template,
}

/// Representation of a directive or component matched on a template node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectiveSymbol {
    pub tcb_location: TcbLocation,
    pub r#ref: SymbolReference,
    pub ng_module: Option<ClassDeclaration>,
    pub selector: Option<String>,
    pub is_component: bool,
    pub is_structural: bool,
    pub is_in_scope: bool,
    pub ts_completion_entry_infos: Option<Vec<TsCompletionEntryInfo>>,
    pub match_source: MatchSource,
    pub exposed_inputs: Option<IndexMap<String, String>>,
    pub exposed_outputs: Option<IndexMap<String, String>>,
}

/// Host of a [`DomBindingSymbol`] (`ElementSymbol | TemplateSymbol`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum DomBindingHostSymbol {
    Element(ElementSymbol),
    Template(TemplateSymbol),
}

/// Representation of an unclaimed DOM attribute/property binding on an element or template.
#[derive(Debug, Clone, PartialEq)]
pub struct DomBindingSymbol {
    pub host: DomBindingHostSymbol,
}

/// Representation of a class instance variable in the TCB (e.g. `var _pipe1 = null! as MyPipe`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassSymbol {
    pub tcb_location: TcbLocation,
    pub is_pipe_class_symbol: bool,
}

/// Representation of a pipe `transform` call in a component template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipeSymbol {
    pub tcb_location: TcbLocation,
    pub class_symbol: ClassSymbol,
}

/// Representation of a selectorless component node in a template.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectorlessComponentSymbol {
    pub tcb_location: TcbLocation,
    pub r#ref: SymbolReference,
    pub directives: Vec<DirectiveSymbol>,
}

/// Representation of a selectorless directive node in a template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectorlessDirectiveSymbol {
    pub tcb_location: TcbLocation,
    pub r#ref: SymbolReference,
    pub exposed_inputs: Option<IndexMap<String, String>>,
    pub exposed_outputs: Option<IndexMap<String, String>>,
}

// ============================================================================
// Completions (`api/completion.ts`)
// ============================================================================

/// Discriminant of a template-scoped completion entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    Reference,
    Variable,
    LetDeclaration,
    Property,
    Method,
}

/// Autocompletion entry for a local `#ref` reference in scope.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceCompletion {
    pub node: TmplReference,
}

/// Autocompletion entry for a template `let-` or `@for`/`@if` variable in scope.
#[derive(Debug, Clone, PartialEq)]
pub struct VariableCompletion {
    pub node: Variable,
}

/// Autocompletion entry for an `@let` declaration in scope.
#[derive(Debug, Clone, PartialEq)]
pub struct LetDeclarationCompletion {
    pub node: LetDeclaration,
}

/// Template-scoped autocompletion source (`Reference | Variable | LetDeclaration`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Completion {
    Reference(ReferenceCompletion),
    Variable(VariableCompletion),
    LetDeclaration(LetDeclarationCompletion),
}

impl Completion {
    pub const fn kind(&self) -> CompletionKind {
        match self {
            Self::Reference(_) => CompletionKind::Reference,
            Self::Variable(_) => CompletionKind::Variable,
            Self::LetDeclaration(_) => CompletionKind::LetDeclaration,
        }
    }
}

/// Global autocompletion result combining the component class's TCB context with template-local
/// references, variables, and `@let` declarations in scope.
///
/// Mirrors `GlobalCompletion` in `@angular/compiler-cli/src/ngtsc/typecheck/api/completion.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalCompletion {
    pub component_context: TcbLocation,
    pub template_context: IndexMap<String, Completion>,
    pub node_context: Option<TcbLocation>,
}

/// In-process expression member completion entry resolved from `tsrs_checker` for a receiver
/// expression (`foo.|` or `foo?.|`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionCompletion {
    pub name: String,
    pub kind: CompletionKind,
    pub tcb_location: TcbLocation,
}

// ============================================================================
// TypeCheckContext & ProgramTypeCheckAdapter (`api/context.ts`)
// ============================================================================

/// Contextual data for type-checking the template of a component.
#[derive(Debug, Clone)]
pub struct TemplateContext {
    pub nodes: Arc<[r3_ast::Node]>,
    pub source_mapping: TemplateSourceMapping,
    pub file: Arc<ParseSourceFile>,
    pub parse_errors: Option<Vec<ParseError>>,
    pub pipes: Arc<IndexMap<String, PipeMeta>>,
    pub preserve_whitespaces: bool,
}

/// Contextual data for type-checking the host bindings of a directive or component.
#[derive(Debug, Clone)]
pub struct HostBindingsContext {
    pub node: HostElement,
    pub directives: Vec<TypeCheckableDirectiveMeta>,
    pub source_mapping: TemplateSourceMapping,
}

/// Pending template type-checking pass into which directives and components register their
/// templates and host bindings.
///
/// Mirrors `TypeCheckContext` in `@angular/compiler-cli/src/ngtsc/typecheck/api/context.ts`.
pub trait TypeCheckContext {
    fn add_directive(
        &mut self,
        ref_: Reference<ClassDeclaration>,
        binder: &R3TargetBinder<'_, TypeCheckableDirectiveMeta>,
        schemas: Vec<SchemaMetadata>,
        template_context: Option<TemplateContext>,
        host_binding_context: Option<HostBindingsContext>,
        is_standalone: bool,
    );

    fn add_directive_prebound(
        &mut self,
        ref_: Reference<ClassDeclaration>,
        bound_target: Arc<dyn BoundTarget<TypeCheckableDirectiveMeta> + Send + Sync>,
        schemas: Vec<SchemaMetadata>,
        template_context: Option<TemplateContext>,
        host_binding_context: Option<HostBindingsContext>,
        is_standalone: bool,
    ) {
        let _ = (
            ref_,
            bound_target,
            schemas,
            template_context,
            host_binding_context,
            is_standalone,
        );
        unimplemented!("TypeCheckContext::add_directive_prebound not implemented for this context");
    }
}

/// Stack-scoped `Any`-compatible wrapper around `&mut dyn TypeCheckContext` passed into
/// [`crate::transform::TraitCompiler::type_check`].
pub struct ErasedTypeCheckContext {
    ptr: *mut (dyn TypeCheckContext + 'static),
}

impl ErasedTypeCheckContext {
    /// Temporarily wraps `ctx` so it can be passed as `&mut dyn Any` to `f`.
    pub fn with<R>(ctx: &mut dyn TypeCheckContext, f: impl FnOnce(&mut Self) -> R) -> R {
        // SAFETY: `self` only lives on the stack for the synchronous execution of `f`.
        #[allow(clippy::transmute_ptr_to_ptr)]
        let ptr: *mut (dyn TypeCheckContext + 'static) = unsafe {
            std::mem::transmute::<*mut dyn TypeCheckContext, *mut (dyn TypeCheckContext + 'static)>(
                ctx,
            )
        };
        let mut erased = Self { ptr };
        f(&mut erased)
    }

    /// Re-borrows the underlying `&mut dyn TypeCheckContext`.
    pub fn get_mut(&mut self) -> &mut dyn TypeCheckContext {
        unsafe { &mut *self.ptr }
    }
}

/// Adapter triggered by [`TemplateTypeChecker`] to populate a [`TypeCheckContext`] for a given
/// TypeScript [`SourceFile`].
///
/// Mirrors `ProgramTypeCheckAdapter` in `@angular/compiler-cli/src/ngtsc/typecheck/api/context.ts`.
pub trait ProgramTypeCheckAdapter {
    fn type_check(&self, sf: P<SourceFile>, ctx: &mut dyn TypeCheckContext);
}

impl<F> ProgramTypeCheckAdapter for F
where
    F: Fn(P<SourceFile>, &mut dyn TypeCheckContext),
{
    fn type_check(&self, sf: P<SourceFile>, ctx: &mut dyn TypeCheckContext) {
        (self)(sf, ctx);
    }
}

// ============================================================================
// TemplateTypeChecker & Query Target Wrappers (`api/checker.ts`)
// ============================================================================

/// Scope optimization hint passed to [`TemplateTypeChecker`] diagnostic and template queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OptimizeFor {
    /// Prepare only the single queried file/shim as fast as possible.
    #[default]
    SingleFile,
    /// Prepare type-check shims for the entire program in one batch.
    WholeProgram,
}

/// Unified wrapper for any template AST node or expression AST node queried via
/// [`TemplateTypeChecker::get_symbol_of_node`] or [`TemplateTypeChecker::get_global_completions`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum SymbolNode {
    Element(Element),
    Template(Template),
    BoundAttribute(BoundAttribute),
    TextAttribute(TextAttribute),
    BoundEvent(BoundEvent),
    Reference(TmplReference),
    Variable(Variable),
    LetDeclaration(LetDeclaration),
    BindingPipe(BindingPipe),
    Ast(AST),
    TemplateNode(r3_ast::Node),
}

impl From<Element> for SymbolNode {
    fn from(v: Element) -> Self {
        Self::Element(v)
    }
}

impl From<&Element> for SymbolNode {
    fn from(v: &Element) -> Self {
        Self::Element(v.clone())
    }
}

impl From<Template> for SymbolNode {
    fn from(v: Template) -> Self {
        Self::Template(v)
    }
}

impl From<&Template> for SymbolNode {
    fn from(v: &Template) -> Self {
        Self::Template(v.clone())
    }
}

impl From<BoundAttribute> for SymbolNode {
    fn from(v: BoundAttribute) -> Self {
        Self::BoundAttribute(v)
    }
}

impl From<&BoundAttribute> for SymbolNode {
    fn from(v: &BoundAttribute) -> Self {
        Self::BoundAttribute(v.clone())
    }
}

impl From<TextAttribute> for SymbolNode {
    fn from(v: TextAttribute) -> Self {
        Self::TextAttribute(v)
    }
}

impl From<&TextAttribute> for SymbolNode {
    fn from(v: &TextAttribute) -> Self {
        Self::TextAttribute(v.clone())
    }
}

impl From<BoundEvent> for SymbolNode {
    fn from(v: BoundEvent) -> Self {
        Self::BoundEvent(v)
    }
}

impl From<&BoundEvent> for SymbolNode {
    fn from(v: &BoundEvent) -> Self {
        Self::BoundEvent(v.clone())
    }
}

impl From<TmplReference> for SymbolNode {
    fn from(v: TmplReference) -> Self {
        Self::Reference(v)
    }
}

impl From<&TmplReference> for SymbolNode {
    fn from(v: &TmplReference) -> Self {
        Self::Reference(v.clone())
    }
}

impl From<Variable> for SymbolNode {
    fn from(v: Variable) -> Self {
        Self::Variable(v)
    }
}

impl From<&Variable> for SymbolNode {
    fn from(v: &Variable) -> Self {
        Self::Variable(v.clone())
    }
}

impl From<LetDeclaration> for SymbolNode {
    fn from(v: LetDeclaration) -> Self {
        Self::LetDeclaration(v)
    }
}

impl From<&LetDeclaration> for SymbolNode {
    fn from(v: &LetDeclaration) -> Self {
        Self::LetDeclaration(v.clone())
    }
}

impl From<BindingPipe> for SymbolNode {
    fn from(v: BindingPipe) -> Self {
        Self::BindingPipe(v)
    }
}

impl From<&BindingPipe> for SymbolNode {
    fn from(v: &BindingPipe) -> Self {
        Self::BindingPipe(v.clone())
    }
}

impl From<AST> for SymbolNode {
    fn from(v: AST) -> Self {
        match v {
            AST::BindingPipe(p) => Self::BindingPipe(p),
            other => Self::Ast(other),
        }
    }
}

impl From<&AST> for SymbolNode {
    fn from(v: &AST) -> Self {
        Self::from(v.clone())
    }
}

impl From<&ASTWithSource> for SymbolNode {
    fn from(v: &ASTWithSource) -> Self {
        Self::from(v.ast.clone())
    }
}

impl From<r3_ast::Node> for SymbolNode {
    fn from(v: r3_ast::Node) -> Self {
        match v {
            r3_ast::Node::Element(n) => Self::Element(n),
            r3_ast::Node::Template(n) => Self::Template(n),
            r3_ast::Node::BoundAttribute(n) => Self::BoundAttribute(n),
            r3_ast::Node::TextAttribute(n) => Self::TextAttribute(n),
            r3_ast::Node::BoundEvent(n) => Self::BoundEvent(n),
            r3_ast::Node::Reference(n) => Self::Reference(n),
            r3_ast::Node::Variable(n) => Self::Variable(n),
            r3_ast::Node::LetDeclaration(n) => Self::LetDeclaration(n),
            other => Self::TemplateNode(other),
        }
    }
}

impl From<&r3_ast::Node> for SymbolNode {
    fn from(v: &r3_ast::Node) -> Self {
        Self::from(v.clone())
    }
}

/// Property-access target passed to expression completion methods.
#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionCompletionTarget {
    PropertyRead(PropertyRead),
    SafePropertyRead(SafePropertyRead),
}

impl From<PropertyRead> for ExpressionCompletionTarget {
    fn from(v: PropertyRead) -> Self {
        Self::PropertyRead(v)
    }
}

impl From<&PropertyRead> for ExpressionCompletionTarget {
    fn from(v: &PropertyRead) -> Self {
        Self::PropertyRead(v.clone())
    }
}

impl From<SafePropertyRead> for ExpressionCompletionTarget {
    fn from(v: SafePropertyRead) -> Self {
        Self::SafePropertyRead(v)
    }
}

impl From<&SafePropertyRead> for ExpressionCompletionTarget {
    fn from(v: &SafePropertyRead) -> Self {
        Self::SafePropertyRead(v.clone())
    }
}

/// Literal target passed to [`TemplateTypeChecker::get_literal_completion_location`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum LiteralCompletionTarget {
    LiteralPrimitive(LiteralPrimitive),
    TextAttribute(TextAttribute),
}

impl From<LiteralPrimitive> for LiteralCompletionTarget {
    fn from(v: LiteralPrimitive) -> Self {
        Self::LiteralPrimitive(v)
    }
}

impl From<&LiteralPrimitive> for LiteralCompletionTarget {
    fn from(v: &LiteralPrimitive) -> Self {
        Self::LiteralPrimitive(v.clone())
    }
}

impl From<TextAttribute> for LiteralCompletionTarget {
    fn from(v: TextAttribute) -> Self {
        Self::TextAttribute(v)
    }
}

impl From<&TextAttribute> for LiteralCompletionTarget {
    fn from(v: &TextAttribute) -> Self {
        Self::TextAttribute(v.clone())
    }
}

/// Span argument accepted by [`TemplateTypeChecker::make_template_diagnostic`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateSpan {
    Parse(ParseSourceSpan),
    Absolute(AbsoluteSourceSpan),
}

impl From<ParseSourceSpan> for TemplateSpan {
    fn from(v: ParseSourceSpan) -> Self {
        Self::Parse(v)
    }
}

impl From<&ParseSourceSpan> for TemplateSpan {
    fn from(v: &ParseSourceSpan) -> Self {
        Self::Parse(v.clone())
    }
}

impl From<AbsoluteSourceSpan> for TemplateSpan {
    fn from(v: AbsoluteSourceSpan) -> Self {
        Self::Absolute(v)
    }
}

/// Interface to the Angular Template Type Checker to extract diagnostics, symbols, types, and
/// completions from component templates and directive host bindings.
///
/// Mirrors `TemplateTypeChecker` in `@angular/compiler-cli/src/ngtsc/typecheck/api/checker.ts`.
/// Output of [`TemplateTypeChecker::collect_fused_whole_program_diagnostics_parallel`].
pub struct FusedWholeProgramDiagnostics {
    /// Per-file TypeScript syntactic, bind, and semantic diagnostics on `tc_prog`.
    pub per_file_raw_ts: Vec<Vec<P<tsrs_ast::Diagnostic>>>,
    /// Per-file Angular validation, template type-checking, template semantics, and extended
    /// template diagnostics.
    pub per_file_ng: Vec<Vec<NgDiagnostic>>,
}

pub trait TemplateTypeChecker {
    /// Retrieves the parsed template AST nodes in use for `component`.
    fn get_template(
        &mut self,
        component: &ClassDeclaration,
        optimize_for: OptimizeFor,
    ) -> Option<Arc<[r3_ast::Node]>>;

    /// Retrieves the [`HostElement`] AST node of `directive`, if any.
    fn get_host_element(
        &mut self,
        directive: &ClassDeclaration,
        optimize_for: OptimizeFor,
    ) -> Option<HostElement>;

    /// Returns all template and host-binding diagnostics for `sf`.
    fn get_diagnostics_for_file(
        &mut self,
        sf: P<SourceFile>,
        optimize_for: OptimizeFor,
    ) -> Vec<TemplateDiagnostic>;

    /// Returns all template and host-binding diagnostics pertaining to `component`.
    fn get_diagnostics_for_component(
        &mut self,
        component: &ClassDeclaration,
    ) -> Vec<TemplateDiagnostic>;

    /// Maps a [`TcbLocation`] in a `.ngtypecheck.ts` shim or inline TCB back to its template span.
    fn get_source_mapping_at_tcb_location(
        &self,
        tcb_location: &TcbLocation,
    ) -> Option<FullTemplateMapping>;

    /// Ensures TCB shims for the entire program are generated.
    fn generate_all_type_check_blocks(&mut self);

    /// Multi-core variant of [`Self::generate_all_type_check_blocks`] accepting a thread-safe
    /// [`crate::transform::api::ParallelAnalysisContext`] so directive reference emission and
    /// `TcbDirectiveMetadata` adaptation execute across Rayon worker threads.
    fn generate_all_type_check_blocks_with_parallel(
        &mut self,
        _par_ctx: Option<&crate::transform::api::ParallelAnalysisContext<'_>>,
        _fast_exported_ts_ok: bool,
    ) {
        self.generate_all_type_check_blocks();
    }

    /// Returns user `SourceFile`s that do not yet have complete TCB state (after adopting reusable
    /// prior-build results), allowing parallel `R3TargetBinder` pre-binding before TCB generation.
    fn uncached_type_check_files(&mut self) -> Vec<P<SourceFile>> {
        Vec::new()
    }

    /// Returns `true` if `file_path` is a known `.ngtypecheck.ts` shim tracked by the checker.
    fn is_tracked_type_check_file(&self, file_path: &AbsoluteFsPath) -> bool;

    /// Retrieves the top-level `FunctionDeclaration` AST node representing the TCB for `component`.
    fn get_type_check_block(&mut self, component: &ClassDeclaration) -> Option<P<Node>>;

    /// Resolves a semantic [`Symbol`] for `node` in `component`'s template.
    fn get_symbol_of_node(
        &mut self,
        node: SymbolNode,
        component: &ClassDeclaration,
    ) -> Option<Symbol>;

    /// Resolves a [`Symbol`]'s `tsrs_checker` [`TsType`] in the type-checking program.
    fn get_type_of_symbol(&mut self, symbol: &Symbol) -> Option<P<TsType>>;

    /// Resolves a [`BindingSymbol`]'s `tsrs_checker` [`TsType`] in the type-checking program.
    fn get_type_of_binding(&mut self, binding: &BindingSymbol) -> Option<P<TsType>> {
        let loc = binding
            .tcb_type_location
            .as_ref()
            .unwrap_or(&binding.tcb_location);
        self.get_type_at_tcb_location(loc)
    }

    /// Resolves a [`ClassSymbol`]'s `tsrs_checker` [`TsType`] in the type-checking program.
    fn get_type_of_class_symbol(&mut self, class_symbol: &ClassSymbol) -> Option<P<TsType>> {
        self.get_type_at_tcb_location(&class_symbol.tcb_location)
    }

    /// Resolves a [`TcbLocation`]'s `tsrs_checker` [`TsType`] in the type-checking program.
    fn get_type_at_tcb_location(&mut self, location: &TcbLocation) -> Option<P<TsType>>;

    /// Resolves a [`Symbol`]'s `tsrs_ast` [`TsSymbol`] in the type-checking program.
    fn get_ts_symbol_of_symbol(&mut self, symbol: &Symbol) -> Option<P<TsSymbol>>;

    /// Resolves a [`BindingSymbol`]'s `tsrs_ast` [`TsSymbol`] in the type-checking program.
    fn get_ts_symbol_of_binding(&mut self, binding: &BindingSymbol) -> Option<P<TsSymbol>>;

    /// Resolves a [`ClassSymbol`]'s `tsrs_ast` [`TsSymbol`] in the type-checking program.
    fn get_ts_symbol_of_class_symbol(&mut self, class_symbol: &ClassSymbol)
        -> Option<P<TsSymbol>>;

    /// Computes global completions at `context` (`None` for root template) and optional `node`.
    fn get_global_completions(
        &mut self,
        context: Option<&Template>,
        component: &ClassDeclaration,
        node: Option<SymbolNode>,
    ) -> Option<GlobalCompletion>;

    /// Returns the [`TcbLocation`] of the global `this` context in `component`'s TCB.
    fn get_global_ts_context(&mut self, component: &ClassDeclaration) -> Option<TcbLocation>;

    /// Returns the [`TcbLocation`] for autocompleting `expr` (`foo.|` or `foo?.|`).
    fn get_expression_completion_location(
        &mut self,
        expr: ExpressionCompletionTarget,
        component: &ClassDeclaration,
    ) -> Option<TcbLocation>;

    /// Resolves in-process property/method [`ExpressionCompletion`]s on the receiver of `expr`
    /// using `tsrs_checker`.
    fn get_expression_completions(
        &mut self,
        expr: ExpressionCompletionTarget,
        component: &ClassDeclaration,
    ) -> Option<Vec<ExpressionCompletion>>;

    /// Returns the [`TcbLocation`] for autocompleting a string/number literal or text attribute.
    fn get_literal_completion_location(
        &mut self,
        node: LiteralCompletionTarget,
        component: &ClassDeclaration,
    ) -> Option<TcbLocation>;

    /// Returns directives in scope or declared in the same file for `component`.
    fn get_potential_template_directives(
        &mut self,
        component: &ClassDeclaration,
        options: GetPotentialAngularMetaOptions,
    ) -> Vec<PotentialDirective>;

    /// Returns pipes in scope or known locally in the program for `component`.
    fn get_potential_pipes(&mut self, component: &ClassDeclaration) -> Vec<PotentialPipe>;

    /// Returns a map of known HTML/custom element tag names to their declaring [`PotentialDirective`]
    /// (`None` for native DOM tags).
    fn get_potential_element_tags(
        &mut self,
        component: &ClassDeclaration,
        options: GetPotentialAngularMetaOptions,
    ) -> IndexMap<String, Option<PotentialDirective>>;

    /// Returns element tags declared by directives in `component`'s current scope or file.
    fn get_elements_in_file_scope(
        &mut self,
        component: &ClassDeclaration,
    ) -> IndexMap<String, Option<PotentialDirective>>;

    /// Generates potential imports for bringing `to_import` into `in_context`.
    fn get_potential_imports_for(
        &mut self,
        to_import: &Reference<ClassDeclaration>,
        in_context: P<Node>,
        import_mode: PotentialImportMode,
        resolver: Option<&dyn PotentialDirectiveModuleSpecifierResolver>,
    ) -> Vec<PotentialImport>;

    /// Returns the primary Angular decorator (`@Component`, `@Directive`, `@Pipe`, `@NgModule`)
    /// on `target`.
    fn get_primary_angular_decorator(&mut self, target: &ClassDeclaration) -> Option<P<Node>>;

    /// Returns the `NgModule` class declaring `component`, or `None` if standalone/undeclared.
    fn get_owning_ng_module(&self, component: &ClassDeclaration) -> Option<ClassDeclaration>;

    /// Returns all known DOM attribute-to-property bindings for `tag_name`.
    fn get_potential_dom_bindings(&self, tag_name: &str) -> Vec<PotentialDomBinding>;

    /// Returns all known DOM event names for `tag_name`.
    fn get_potential_dom_events(&self, tag_name: &str) -> Vec<String>;

    /// Returns flattened [`TypeCheckableDirectiveMeta`] for `dir`, if known.
    fn get_directive_metadata(
        &self,
        dir: &ClassDeclaration,
    ) -> Option<TypeCheckableDirectiveMeta>;

    /// Returns [`NgModuleMeta`] for `module`, if known.
    fn get_ng_module_metadata(&self, module: &ClassDeclaration) -> Option<NgModuleMeta>;

    /// Returns [`PipeMeta`] for `pipe`, if known.
    fn get_pipe_metadata(&self, pipe: &ClassDeclaration) -> Option<PipeMeta>;

    /// Returns all directives matched on `node` in `component`'s template.
    fn get_directives_of_node(
        &mut self,
        component: &ClassDeclaration,
        node: &DirectiveOwner,
    ) -> Option<Vec<TypeCheckableDirectiveMeta>>;

    /// Returns the foreign component matched on `element` in `component`'s template, if any.
    fn get_foreign_component(
        &mut self,
        component: &ClassDeclaration,
        element: &Element,
    ) -> Option<T2ForeignComponentMeta>;

    /// Returns all directives used in `component`'s template.
    fn get_used_directives(
        &mut self,
        component: &ClassDeclaration,
    ) -> Option<Vec<TypeCheckableDirectiveMeta>>;

    /// Returns all pipe names used in `component`'s template.
    fn get_used_pipes(&mut self, component: &ClassDeclaration) -> Option<Vec<String>>;

    /// Resets cached TCB/completion/symbol state for `clazz` so it will be recomputed lazily.
    fn invalidate_class(&mut self, clazz: &ClassDeclaration);

    /// Resolves the local [`TemplateEntity`] targeted by `expression` in `clazz`'s template.
    fn get_expression_target(
        &mut self,
        expression: &AST,
        clazz: &ClassDeclaration,
    ) -> Option<TemplateEntity>;

    /// Returns the underlying `tsrs_compiler::Program` containing the latest generated TCBs.
    fn get_type_check_program(&self) -> &'static tsrs_compiler::Program;

    /// Returns `true` if any analyzed file required an inline TCB modification on the user `.ts`
    /// source file rather than an isolated `.ngtypecheck.ts` shim.
    fn has_any_inline_type_check_blocks(&self) -> bool {
        false
    }

    /// Returns all generated `.ngtypecheck.ts` shim paths associated with `sf`.
    fn get_shim_paths_for_file(&self, _sf: P<SourceFile>) -> Vec<AbsoluteFsPath> {
        Vec::new()
    }

    /// Variant of [`Self::get_diagnostics_for_file`] that reuses pre-collected semantic diagnostics
    /// for `.ngtypecheck.ts` shims (avoiding redundant per-file checker passes when shims were
    /// already batch-checked in parallel across `CheckerPool`).
    fn get_diagnostics_for_file_with_precomputed_shims(
        &mut self,
        sf: P<SourceFile>,
        optimize_for: OptimizeFor,
        _precomputed_shims: &rustc_hash::FxHashMap<AbsoluteFsPath, Vec<P<tsrs_ast::Diagnostic>>>,
    ) -> Vec<TemplateDiagnostic> {
        self.get_diagnostics_for_file(sf, optimize_for)
    }

    /// Configures whether internal `FileTypeCheckingData` snapshots should be cloned into
    /// `IncrementalBuild` after updating the type-check program (disabled in one-shot CLI mode).
    fn set_retain_incremental_state(&mut self, _retain: bool) {}

    /// Releases transient per-file `BoundTarget` / `TemplateSourceManager` caches after whole-program
    /// diagnostics finish in one-shot CLI mode while preserving `get_type_check_program()` and
    /// `has_any_inline_type_check_blocks()` for `.d.ts` emission.
    fn drop_transient_one_shot_data(&mut self) {}

    /// Frees any derived template type-checking `Program` (and its `CheckerPool` arena regions)
    /// once diagnostics and `.d.ts` emission are complete.
    fn release_type_check_program(&mut self, _clear_overlays: bool) {}

    /// Checks whether `ts_type` at `location` has a call signature AND a Signal brand property
    /// (`SIGNAL`, `ɵSIGNAL`, `ɵINPUT_SIGNAL_BRAND_WRITE_TYPE`, etc.), reusing any worker-held
    /// [`tsrs_checker::Checker`] without re-locking `CheckerPool`.
    fn has_callable_signal_brand(&mut self, ts_type: P<TsType>, location: &TcbLocation) -> bool {
        let program = self.get_type_check_program();
        let ctx = tsrs_compiler::Context::default();
        let mut checker = if let Some(prog_sf) = program
            .get_source_file(location.tcb_path.as_str())
            .and_then(|sf| program.get_source_file_by_path(sf.path()))
        {
            program.get_type_checker_for_file(&ctx, prog_sf)
        } else {
            program.get_type_checker(&ctx)
        };
        let call_sigs =
            checker.get_signatures_of_type_exported(ts_type, tsrs_checker::SignatureKind::Call);
        if !call_sigs.is_empty() {
            let props = checker.get_properties_of_type(ts_type);
            return props.iter().copied().any(|prop| {
                let name = prop.name();
                name == "SIGNAL"
                    || name == "ɵSIGNAL"
                    || name == "ɵINPUT_SIGNAL_BRAND_WRITE_TYPE"
                    || name.contains("__@SIGNAL")
                    || name.contains("ɵINPUT_SIGNAL_BRAND")
            });
        }
        false
    }

    /// Returns `true` if `ts_type.getNonNullableType() === ts_type` (i.e. `ts_type` does not
    /// include `null` or `undefined`), reusing any worker-held [`tsrs_checker::Checker`] without
    /// re-locking `CheckerPool`.
    fn is_non_nullable_type(&mut self, ts_type: P<TsType>, location: &TcbLocation) -> bool {
        let program = self.get_type_check_program();
        let ctx = tsrs_compiler::Context::default();
        let mut checker = if let Some(prog_sf) = program
            .get_source_file(location.tcb_path.as_str())
            .and_then(|sf| program.get_source_file_by_path(sf.path()))
        {
            program.get_type_checker_for_file(&ctx, prog_sf)
        } else {
            program.get_type_checker(&ctx)
        };
        checker.get_non_nullable_type(ts_type) == ts_type
    }

    /// Computes per-file Angular validation, template type-checking, template semantics, and
    /// extended template diagnostics in parallel across Rayon worker threads after
    /// [`Self::generate_all_type_check_blocks`] has completed.
    #[allow(clippy::too_many_arguments)]
    fn collect_whole_program_ng_diagnostics_parallel(
        &mut self,
        _files: &[P<SourceFile>],
        _precomputed_shims: &rustc_hash::FxHashMap<AbsoluteFsPath, Vec<P<tsrs_ast::Diagnostic>>>,
        _par_scope_reader: &(dyn crate::scope::ComponentScopeReader + Sync),
        _par_tc_scope_reg: &(dyn crate::scope::TypeCheckScopeLookup + Sync),
        _par_validator: &(dyn Fn(P<SourceFile>) -> Option<Vec<NgDiagnostic>> + Sync),
        _extended_check: Option<(
            &crate::core::NgCompilerOptions,
            &(dyn Fn(P<SourceFile>) -> Vec<ClassDeclaration> + Sync),
        )>,
    ) -> Option<Vec<Vec<NgDiagnostic>>> {
        None
    }

    /// Fuses whole-program TypeScript semantic diagnostics (`orig_sf` + `.ngtypecheck.ts` shims),
    /// Angular `SourceFileValidator`, `TemplateTypeChecker`, `TemplateSemanticsChecker`, and
    /// `ExtendedTemplateChecker` into a single `CheckerPool` + `rayon::join` pass.
    #[allow(clippy::too_many_arguments)]
    fn collect_fused_whole_program_diagnostics_parallel(
        &mut self,
        _orig_program: &'static tsrs_compiler::Program,
        _files: &[P<SourceFile>],
        _par_scope_reader: &(dyn crate::scope::ComponentScopeReader + Sync),
        _par_tc_scope_reg: &(dyn crate::scope::TypeCheckScopeLookup + Sync),
        _par_validator: &(dyn Fn(P<SourceFile>) -> Option<Vec<NgDiagnostic>> + Sync),
        _extended_check: Option<(
            &crate::core::NgCompilerOptions,
            &(dyn Fn(P<SourceFile>) -> Vec<ClassDeclaration> + Sync),
        )>,
    ) -> Option<FusedWholeProgramDiagnostics> {
        None
    }

    /// Constructs a [`TemplateDiagnostic`] for `source_span` in `clazz`'s template.
    fn make_template_diagnostic(
        &self,
        clazz: &ClassDeclaration,
        source_span: TemplateSpan,
        category: NgDiagnosticCategory,
        error_code: ErrorCode,
        message: NgDiagnosticMessageText,
        related_information: Option<Vec<TemplateRelatedMessage>>,
    ) -> Option<TemplateDiagnostic>;
}
