//! Port of `@angular/compiler/src/typecheck/api.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/api.ts`

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, OnceLock};

use indexmap::{IndexMap, IndexSet};

use crate::core::SchemaMetadata;
use crate::expression_parser::ast::AbsoluteSourceSpan;
use crate::property_mapping::{
    BindingPropertyName, ClassPropertyMapping, ClassPropertyName, InputBindingValue, InputOrOutput,
    InputTransformMetadata, MappedPropertyValue, PropertyMappingEntry,
};
use crate::render3::view::t2_api::{
    BoundTarget, DirectiveMeta, LegacyAnimationTriggerNames, MatchSource,
};

use crate::typecheck::ops::codegen::TcbExpr;

/// Unique key identifying the target of a [`TcbReferenceMetadata`].
pub type TcbReferenceKey = String;

/// Identifier of a template type-check block.
pub type TypeCheckId = String;

/// Fields included as constructor inputs in [`TypeCtorMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TypeCtorFields {
    pub inputs: ClassPropertyMapping<TcbInputMapping>,
}

/// Metadata required to generate a directive type constructor function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeCtorMetadata {
    /// The name of the requested type constructor function.
    pub fn_name: String,
    /// Whether to generate a body (`= null!`) or `declare function` signature.
    pub body: bool,
    /// Input field names in the type which should be included as constructor input.
    pub fields: TypeCtorFields,
    /// Set of field names which have type coercion enabled.
    pub coerced_input_fields: IndexSet<String>,
}

/// Reference metadata describing a class symbol in the TCB environment.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TcbReferenceMetadata {
    /// The name of the class.
    pub name: String,
    /// The module path where the symbol is located, or `None` if local/ambient.
    pub module_name: Option<String>,
    /// `true` if the symbol is emitted locally (no external import required).
    pub is_local: bool,
    /// Diagnostic reason if the reference could not be externally emitted.
    pub unexported_diagnostic: Option<String>,
    /// Key used to uniquely identify the target of this reference.
    pub key: TcbReferenceKey,
    /// Optional `AbsoluteSourceSpan` of the target's node name.
    pub node_name_span: Option<AbsoluteSourceSpan>,
    /// Optional absolute path to the file containing the reference node.
    pub node_file_path: Option<String>,
}

/// Representation of a generic type parameter on a component or directive class.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TcbTypeParameter {
    pub name: String,
    pub representation: String,
    pub representation_with_default: String,
}

impl TcbTypeParameter {
    pub fn new(
        name: impl Into<String>,
        representation: impl Into<String>,
        representation_with_default: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            representation: representation.into(),
            representation_with_default: representation_with_default.into(),
        }
    }
}

/// Input mapping metadata for a directive or component in TCB generation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TcbInputMapping {
    pub class_property_name: ClassPropertyName,
    pub binding_property_name: BindingPropertyName,
    pub is_signal: bool,
    pub required: bool,
    /// AST-free string representation of the transform type of the input, if available.
    pub transform_type: Option<String>,
}

impl TcbInputMapping {
    pub fn new(
        class_property_name: impl Into<ClassPropertyName>,
        binding_property_name: impl Into<BindingPropertyName>,
        is_signal: bool,
        required: bool,
        transform_type: Option<String>,
    ) -> Self {
        Self {
            class_property_name: class_property_name.into(),
            binding_property_name: binding_property_name.into(),
            is_signal,
            required,
            transform_type,
        }
    }

    pub fn to_input_or_output(&self) -> InputOrOutput {
        InputOrOutput {
            class_property_name: self.class_property_name.clone(),
            binding_property_name: self.binding_property_name.clone(),
            is_signal: self.is_signal,
        }
    }
}

impl PropertyMappingEntry for TcbInputMapping {
    fn class_property_name(&self) -> &str {
        &self.class_property_name
    }

    fn binding_property_name(&self) -> &str {
        &self.binding_property_name
    }

    fn is_signal(&self) -> bool {
        self.is_signal
    }

    fn from_names(
        class_property_name: ClassPropertyName,
        binding_property_name: BindingPropertyName,
    ) -> Self {
        Self {
            class_property_name,
            binding_property_name,
            is_signal: false,
            required: false,
            transform_type: None,
        }
    }
}

impl From<TcbInputMapping> for MappedPropertyValue<TcbInputMapping> {
    fn from(value: TcbInputMapping) -> Self {
        Self::Entry(value)
    }
}

impl From<InputBindingValue> for TcbInputMapping {
    fn from(value: InputBindingValue) -> Self {
        Self {
            class_property_name: value.class_property_name,
            binding_property_name: value.binding_property_name,
            is_signal: value.is_signal,
            required: value.required,
            transform_type: value.transform.and_then(|t| t.transform_type),
        }
    }
}

impl From<TcbInputMapping> for InputBindingValue {
    fn from(value: TcbInputMapping) -> Self {
        Self {
            class_property_name: value.class_property_name,
            binding_property_name: value.binding_property_name,
            is_signal: value.is_signal,
            required: value.required,
            transform: value.transform_type.map(InputTransformMetadata::from_type),
        }
    }
}

/// Pipe metadata used during TCB generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcbPipeMetadata {
    pub name: String,
    pub r#ref: TcbReferenceMetadata,
    pub is_explicitly_deferred: bool,
    pub deferred_blocks: Option<IndexSet<String>>,
}

/// Kind of template guard applied to a directive input (`'invocation' | 'binding'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TemplateGuardType {
    /// Emits `Dir.ngTemplateGuard_<input>(dirInst, expr)` to narrow the input type.
    Invocation,
    /// Uses the input binding expression itself as the guard condition.
    Binding,
}

/// Metadata describing a template guard for one of a directive's inputs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateGuardMeta {
    pub input_name: String,
    pub r#type: TemplateGuardType,
}

/// Lazily computed [`ClassPropertyMapping<InputOrOutput>`] projection enabling
/// [`TcbDirectiveMetadata`] to implement [`DirectiveMeta`] without duplicating input state.
#[derive(Debug, Default)]
pub struct BaseInputsCache(OnceLock<ClassPropertyMapping<InputOrOutput>>);

impl BaseInputsCache {
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }

    fn get_or_init(
        &self,
        inputs: &ClassPropertyMapping<TcbInputMapping>,
    ) -> &ClassPropertyMapping<InputOrOutput> {
        self.0.get_or_init(|| {
            ClassPropertyMapping::from_entries(
                inputs
                    .iter()
                    .map(|entry| (entry.class_property_name.clone(), entry.to_input_or_output())),
            )
        })
    }
}

impl Clone for BaseInputsCache {
    fn clone(&self) -> Self {
        Self::new()
    }
}

impl PartialEq for BaseInputsCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for BaseInputsCache {}

/// Shared heap payload of [`TcbDirectiveMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TcbDirectiveMetadataInner {
    pub r#ref: TcbReferenceMetadata,
    pub name: String,
    pub selector: Option<String>,
    pub is_component: bool,
    pub is_generic: bool,
    pub is_structural: bool,
    pub is_standalone: bool,
    pub is_explicitly_deferred: bool,
    pub deferred_blocks: Option<IndexSet<String>>,
    pub preserve_whitespaces: bool,
    pub export_as: Option<Vec<String>>,
    pub match_source: MatchSource,
    /// Type parameters of the directive, if available.
    pub type_parameters: Option<Vec<TcbTypeParameter>>,
    pub inputs: ClassPropertyMapping<TcbInputMapping>,
    pub outputs: ClassPropertyMapping,
    pub requires_inline_type_ctor: bool,
    pub ng_template_guards: Vec<TemplateGuardMeta>,
    pub has_ng_template_context_guard: bool,
    pub has_ng_field_directive: bool,
    pub coerced_input_fields: IndexSet<ClassPropertyName>,
    pub restricted_input_fields: IndexSet<ClassPropertyName>,
    pub string_literal_input_fields: IndexSet<ClassPropertyName>,
    pub undeclared_input_fields: IndexSet<ClassPropertyName>,
    pub public_methods: IndexSet<String>,
    pub ng_content_selectors: Option<Vec<String>>,
    pub animation_trigger_names: Option<LegacyAnimationTriggerNames>,
    #[doc(hidden)]
    pub base_inputs_cache: BaseInputsCache,
}

/// Directive/component metadata consumed by the TCB generator and [`BoundTarget`], backed by
/// [`Arc<TcbDirectiveMetadataInner>`] for O(1) cloning and shared [`BaseInputsCache`] reuse.
#[derive(Clone)]
pub struct TcbDirectiveMetadata(pub Arc<TcbDirectiveMetadataInner>);

impl TcbDirectiveMetadata {
    #[inline]
    pub fn new(inner: TcbDirectiveMetadataInner) -> Self {
        Self(Arc::new(inner))
    }
}

impl Default for TcbDirectiveMetadata {
    fn default() -> Self {
        static EMPTY: OnceLock<TcbDirectiveMetadata> = OnceLock::new();
        EMPTY
            .get_or_init(|| Self(Arc::new(TcbDirectiveMetadataInner::default())))
            .clone()
    }
}

impl Deref for TcbDirectiveMetadata {
    type Target = TcbDirectiveMetadataInner;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for TcbDirectiveMetadata {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

impl fmt::Debug for TcbDirectiveMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, f)
    }
}

impl PartialEq for TcbDirectiveMetadata {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl Eq for TcbDirectiveMetadata {}

impl DirectiveMeta for TcbDirectiveMetadata {
    fn name(&self) -> &str {
        &self.name
    }

    fn ref_key(&self) -> &str {
        &self.r#ref.key
    }

    fn selector(&self) -> Option<&str> {
        self.selector.as_deref()
    }

    fn is_component(&self) -> bool {
        self.is_component
    }

    fn inputs(&self) -> &ClassPropertyMapping {
        self.base_inputs_cache.get_or_init(&self.inputs)
    }

    fn outputs(&self) -> &ClassPropertyMapping {
        &self.outputs
    }

    fn export_as(&self) -> Option<&[String]> {
        self.export_as.as_deref()
    }

    fn is_structural(&self) -> bool {
        self.is_structural
    }

    fn ng_content_selectors(&self) -> Option<&[String]> {
        self.ng_content_selectors.as_deref()
    }

    fn preserve_whitespaces(&self) -> bool {
        self.preserve_whitespaces
    }

    fn animation_trigger_names(&self) -> Option<&LegacyAnimationTriggerNames> {
        self.animation_trigger_names.as_ref()
    }

    fn match_source(&self) -> MatchSource {
        self.match_source
    }

    fn with_merged_bindings(
        &self,
        inputs: ClassPropertyMapping,
        outputs: ClassPropertyMapping,
    ) -> Self {
        let merged_inputs = ClassPropertyMapping::from_entries(inputs.iter().map(|entry| {
            let existing = self
                .inputs
                .get_by_class_property_name(&entry.class_property_name);
            let mapped = TcbInputMapping {
                class_property_name: entry.class_property_name.clone(),
                binding_property_name: entry.binding_property_name.clone(),
                is_signal: entry.is_signal,
                required: existing.is_some_and(|e| e.required),
                transform_type: existing.and_then(|e| e.transform_type.clone()),
            };
            (entry.class_property_name.clone(), mapped)
        }));
        let mut copy = self.clone();
        copy.inputs = merged_inputs;
        copy.outputs = outputs;
        copy.base_inputs_cache = BaseInputsCache::new();
        copy
    }
}

/// Metadata about the host component class for which a TCB function is generated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcbComponentMetadata {
    pub r#ref: TcbReferenceMetadata,
    pub type_parameters: Option<Vec<TcbTypeParameter>>,
    pub type_arguments: Option<Vec<String>>,
}

/// Metadata about a component's template and host bindings passed to [`generate_type_check_block`](crate::typecheck::generate_type_check_block).
pub struct TcbTypeCheckBlockMetadata<'a> {
    pub id: TypeCheckId,
    pub bound_target: &'a dyn BoundTarget<TcbDirectiveMetadata>,
    pub pipes: Option<IndexMap<String, TcbPipeMetadata>>,
    pub schemas: Vec<SchemaMetadata>,
    pub is_standalone: bool,
    pub preserve_whitespaces: bool,
}

/// Severity/reporting mode for configurable TCB diagnostics (`'error' | 'warning' | 'suppress'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TcbDiagnosticBehavior {
    Error,
    #[default]
    Warning,
    Suppress,
}

/// Configuration flags controlling Type Check Block generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeCheckingConfig {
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
    pub enable_template_type_checker: bool,
    pub check_type_of_pipes: bool,
    pub apply_template_context_guards: bool,
    pub strict_safe_navigation_types: bool,
    pub check_template_bodies: bool,
    pub always_check_schema_in_template_bodies: bool,
    pub control_flow_preventing_content_projection: TcbDiagnosticBehavior,
    pub unused_standalone_imports: TcbDiagnosticBehavior,
    pub use_context_generic_type: bool,
    pub strict_literal_types: bool,
    pub use_inline_type_constructors: bool,
    pub allow_signals_in_two_way_bindings: bool,
    pub allow_dom_event_assertion: bool,
    pub check_control_flow_bodies: bool,
    pub check_unknown_elements: bool,
    pub check_type_of_ng_template_bindings: bool,
}

impl Default for TypeCheckingConfig {
    fn default() -> Self {
        Self {
            check_type_of_input_bindings: true,
            honor_access_modifiers_for_input_bindings: false,
            strict_null_input_bindings: true,
            check_type_of_attributes: true,
            check_type_of_dom_bindings: false,
            check_type_of_output_events: true,
            check_type_of_animation_events: true,
            check_type_of_dom_events: true,
            check_unclaimed_event_names: false,
            check_type_of_dom_references: true,
            check_type_of_non_dom_references: true,
            enable_template_type_checker: false,
            check_type_of_pipes: true,
            apply_template_context_guards: true,
            strict_safe_navigation_types: true,
            check_template_bodies: true,
            always_check_schema_in_template_bodies: true,
            control_flow_preventing_content_projection: TcbDiagnosticBehavior::Warning,
            unused_standalone_imports: TcbDiagnosticBehavior::Warning,
            use_context_generic_type: true,
            strict_literal_types: true,
            use_inline_type_constructors: true,
            allow_signals_in_two_way_bindings: true,
            allow_dom_event_assertion: true,
            check_control_flow_bodies: true,
            check_unknown_elements: true,
            check_type_of_ng_template_bindings: true,
        }
    }
}

/// Interface representing the environment needed for TCB generation (imports, pipe instances,
/// type constructors, and prelude statements).
pub trait TcbEnvironment {
    fn config(&self) -> &TypeCheckingConfig;
    fn reference_tcb_value(&mut self, r#ref: &TcbReferenceMetadata) -> TcbExpr;
    fn reference_external_symbol(&mut self, module_name: &str, name: &str) -> TcbExpr;
    fn pipe_inst(&mut self, pipe_meta: &TcbPipeMetadata) -> TcbExpr;
    fn type_ctor_for(&mut self, dir: &TcbDirectiveMetadata) -> TcbExpr;
    fn get_prelude_statements(&mut self) -> Vec<TcbExpr>;
}
