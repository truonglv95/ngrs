//! Core metadata types and traits (`DirectiveMeta`, `PipeMeta`, `NgModuleMeta`,
//! `MetadataReader`, and `MetadataRegistry`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/api.ts`.

use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::output::output_ast::{Expression, ExternalReference};
use ngrs_compiler::property_mapping::{
    BindingPropertyName, ClassPropertyMapping, ClassPropertyName, InputBindingValue, InputOrOutput,
    InputTransformMetadata, MappedPropertyValue, PropertyMappingEntry,
};
use ngrs_compiler::render3::view::t2_api::{
    DirectiveMeta as T2DirectiveMeta, ForeignComponentMeta as T2ForeignComponentMeta,
    LegacyAnimationTriggerNames, MatchSource, SimpleDirectiveMeta,
};
use ngrs_compiler::typecheck::api::{
    BaseInputsCache as TcbBaseInputsCache, TcbDirectiveMetadata, TcbDirectiveMetadataInner,
    TcbInputMapping, TcbPipeMetadata, TcbReferenceMetadata, TcbTypeParameter, TemplateGuardMeta,
};
use tsrs_ast::Node;
use tsrs_core::P;

use crate::imports::Reference;
use crate::reflection::ClassDeclaration;

/// Disambiguates different kinds of compiler metadata objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetaKind {
    Directive,
    Pipe,
    NgModule,
}

/// Metadata for a resolved foreign component import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignComponentMeta {
    pub name: String,
    pub raw_expression: P<Node>,
}

impl ForeignComponentMeta {
    /// Creates a new [`ForeignComponentMeta`].
    pub fn new(name: impl Into<String>, raw_expression: P<Node>) -> Self {
        Self {
            name: name.into(),
            raw_expression,
        }
    }

    /// Projects this metadata to [`ngrs_compiler::render3::view::t2_api::ForeignComponentMeta`].
    pub fn to_t2_foreign_component_meta(&self) -> T2ForeignComponentMeta {
        T2ForeignComponentMeta::new(self.name.clone())
    }
}

/// Metadata collected for an `NgModule`.
#[derive(Debug, Clone, PartialEq)]
pub struct NgModuleMeta {
    pub kind: MetaKind,
    pub r#ref: Reference<ClassDeclaration>,
    pub declarations: Vec<Reference<ClassDeclaration>>,
    pub imports: Vec<Reference<ClassDeclaration>>,
    pub exports: Vec<Reference<ClassDeclaration>>,
    pub schemas: Vec<SchemaMetadata>,
    /// Whether the module had some issue being analyzed.
    pub is_poisoned: bool,
    /// Raw expression which gave rise to `declarations`, if available.
    pub raw_declarations: Option<P<Node>>,
    /// Raw expression which gave rise to `imports`, if available.
    pub raw_imports: Option<P<Node>>,
    /// Raw expression which gave rise to `exports`, if available.
    pub raw_exports: Option<P<Node>>,
    /// Primary `@NgModule` decorator node, or `None` if from a `.d.ts` file.
    pub decorator: Option<P<Node>>,
    /// Whether this `NgModule` may declare providers.
    pub may_declare_providers: bool,
}

impl NgModuleMeta {
    /// Creates a baseline [`NgModuleMeta`] for `ref_` with empty lists and non-poisoned defaults.
    pub fn new(ref_: Reference<ClassDeclaration>) -> Self {
        Self {
            kind: MetaKind::NgModule,
            r#ref: ref_,
            declarations: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            schemas: Vec::new(),
            is_poisoned: false,
            raw_declarations: None,
            raw_imports: None,
            raw_exports: None,
            decorator: None,
            may_declare_providers: false,
        }
    }
}

/// Typing metadata collected for a directive within an `NgModule`'s or standalone scope.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DirectiveTypeCheckMeta {
    /// Static `ngTemplateGuard_<input>` members found on the directive's class.
    pub ng_template_guards: Vec<TemplateGuardMeta>,
    /// Whether the directive's class has a static `ngTemplateContextGuard` method.
    pub has_ng_template_context_guard: bool,
    /// Input fields with a static `ngAcceptInputType_` member or input transform.
    pub coerced_input_fields: IndexSet<ClassPropertyName>,
    /// Input fields mapping to `readonly`, `private`, or `protected` class members.
    pub restricted_input_fields: IndexSet<ClassPropertyName>,
    /// Input fields declared as string literal property names on the class.
    pub string_literal_input_fields: IndexSet<ClassPropertyName>,
    /// Input fields that do not have corresponding members on the directive's class.
    pub undeclared_input_fields: IndexSet<ClassPropertyName>,
    /// Names of public non-static methods of the class.
    pub public_methods: IndexSet<String>,
    /// Whether the directive's class has generic type parameters (`class MyDir<T>`).
    pub is_generic: bool,
}

/// Metadata for an `@Input()` transform function.
#[derive(Debug, Clone, PartialEq)]
pub struct DecoratorInputTransform {
    /// AST node referencing the runtime transform function.
    pub node: P<Node>,
    /// Emittable type node reference capturing the input transform write type.
    pub r#type: Reference<P<Node>>,
}

/// Metadata for a single directive or component input mapping.
#[derive(Debug, Clone, PartialEq)]
pub struct InputMapping {
    pub class_property_name: ClassPropertyName,
    pub binding_property_name: BindingPropertyName,
    pub is_signal: bool,
    pub required: bool,
    /// Transform for decorator `@Input`s, or `None` if no transform is configured (or signal-based).
    pub transform: Option<DecoratorInputTransform>,
}

impl InputMapping {
    /// Creates a new [`InputMapping`].
    pub fn new(
        class_property_name: impl Into<ClassPropertyName>,
        binding_property_name: impl Into<BindingPropertyName>,
        is_signal: bool,
        required: bool,
        transform: Option<DecoratorInputTransform>,
    ) -> Self {
        Self {
            class_property_name: class_property_name.into(),
            binding_property_name: binding_property_name.into(),
            is_signal,
            required,
            transform,
        }
    }

    /// Projects this entry into its base [`InputOrOutput`].
    pub fn to_input_or_output(&self) -> InputOrOutput {
        InputOrOutput {
            class_property_name: self.class_property_name.clone(),
            binding_property_name: self.binding_property_name.clone(),
            is_signal: self.is_signal,
        }
    }

    /// Converts this entry into a [`TcbInputMapping`] with an optional serialized `transform_type`.
    pub fn to_tcb_input_mapping(&self, transform_type: Option<String>) -> TcbInputMapping {
        TcbInputMapping {
            class_property_name: self.class_property_name.clone(),
            binding_property_name: self.binding_property_name.clone(),
            is_signal: self.is_signal,
            required: self.required,
            transform_type,
        }
    }

    /// Converts this entry into an [`InputBindingValue`].
    pub fn to_input_binding_value(&self, transform_type: Option<String>) -> InputBindingValue {
        InputBindingValue {
            class_property_name: self.class_property_name.clone(),
            binding_property_name: self.binding_property_name.clone(),
            is_signal: self.is_signal,
            required: self.required,
            transform: transform_type.map(InputTransformMetadata::from_type),
        }
    }
}

impl PropertyMappingEntry for InputMapping {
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
            transform: None,
        }
    }
}

impl From<InputMapping> for MappedPropertyValue<InputMapping> {
    fn from(value: InputMapping) -> Self {
        Self::Entry(value)
    }
}

/// Metadata for a `model()` two-way binding declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelMapping {
    /// Call expression node defining the model mapping.
    pub call: P<Node>,
    /// Input declared by the model.
    pub input: InputMapping,
    /// Output (`<name>Change`) implicitly declared by the model.
    pub output: InputOrOutput,
}

/// Base class detected for a directive (`Reference<ClassDeclaration> | 'dynamic'` in TypeScript).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum BaseClass {
    /// Statically resolved base class declaration.
    Reference(Reference<ClassDeclaration>),
    /// Dynamic `extends` expression whose base class could not be statically resolved.
    Dynamic,
}

impl BaseClass {
    /// Returns the resolved [`Reference<ClassDeclaration>`] if static.
    #[inline]
    pub fn as_reference(&self) -> Option<&Reference<ClassDeclaration>> {
        match self {
            Self::Reference(r) => Some(r),
            Self::Dynamic => None,
        }
    }

    /// Returns `true` if this is [`BaseClass::Dynamic`].
    #[inline]
    pub fn is_dynamic(&self) -> bool {
        matches!(self, Self::Dynamic)
    }
}

impl From<Reference<ClassDeclaration>> for BaseClass {
    fn from(value: Reference<ClassDeclaration>) -> Self {
        Self::Reference(value)
    }
}

/// Target directive referenced in [`HostDirectiveMeta`] (`Reference<ClassDeclaration> | Expression | ExternalReference`).
#[derive(Debug, Clone, PartialEq)]
pub enum HostDirectiveTarget {
    /// Resolved class reference (global compilation mode and `.d.ts` reading).
    Reference(Reference<ClassDeclaration>),
    /// Unresolved raw output expression (local compilation mode).
    Expression(Expression),
    /// External reference to a host directive symbol.
    ExternalReference(ExternalReference),
}

impl HostDirectiveTarget {
    /// Returns the [`Reference<ClassDeclaration>`] if resolved in global mode.
    #[inline]
    pub fn as_reference(&self) -> Option<&Reference<ClassDeclaration>> {
        match self {
            Self::Reference(r) => Some(r),
            Self::Expression(_) | Self::ExternalReference(_) => None,
        }
    }

    /// Returns `true` if this target holds a resolved [`Reference<ClassDeclaration>`].
    #[inline]
    pub fn is_global_mode(&self) -> bool {
        matches!(self, Self::Reference(_))
    }
}

impl From<Reference<ClassDeclaration>> for HostDirectiveTarget {
    fn from(value: Reference<ClassDeclaration>) -> Self {
        Self::Reference(value)
    }
}

impl From<Expression> for HostDirectiveTarget {
    fn from(value: Expression) -> Self {
        Self::Expression(value)
    }
}

impl From<ExternalReference> for HostDirectiveTarget {
    fn from(value: ExternalReference) -> Self {
        Self::ExternalReference(value)
    }
}

/// Metadata collected about an additional directive applied to a directive or component host.
#[derive(Debug, Clone, PartialEq)]
pub struct HostDirectiveMeta {
    pub directive: HostDirectiveTarget,
    pub is_forward_reference: bool,
    /// Exposed inputs mapping `publicName -> aliasName`.
    pub inputs: Option<IndexMap<String, String>>,
    /// Exposed outputs mapping `publicName -> aliasName`.
    pub outputs: Option<IndexMap<String, String>>,
}

impl HostDirectiveMeta {
    /// Creates a global-mode [`HostDirectiveMeta`] from a [`Reference<ClassDeclaration>`].
    pub fn for_reference(
        directive: Reference<ClassDeclaration>,
        is_forward_reference: bool,
        inputs: Option<IndexMap<String, String>>,
        outputs: Option<IndexMap<String, String>>,
    ) -> Self {
        Self {
            directive: HostDirectiveTarget::Reference(directive),
            is_forward_reference,
            inputs,
            outputs,
        }
    }
}

/// Lazily computed [`ClassPropertyMapping<InputOrOutput>`] projection enabling [`DirectiveMeta`]
/// to implement [`ngrs_compiler::render3::view::t2_api::DirectiveMeta`] directly.
#[derive(Debug, Default)]
pub struct BaseInputsCache(OnceLock<ClassPropertyMapping<InputOrOutput>>);

impl BaseInputsCache {
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }

    fn get_or_init(
        &self,
        inputs: &ClassPropertyMapping<InputMapping>,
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

/// Shared immutable payload of [`DirectiveMeta`] so cloning across scopes, `SelectorMatcher`s, and
/// `R3BoundTarget` elements is an O(1) `Arc::clone` and preserves [`BaseInputsCache`].
#[derive(Debug, Clone, PartialEq)]
pub struct DirectiveMetaInner {
    pub kind: MetaKind,
    pub name: String,
    pub selector: Option<String>,
    pub is_component: bool,
    pub queries: Vec<String>,
    pub inputs: ClassPropertyMapping<InputMapping>,
    pub input_field_names_from_metadata_array: Option<IndexSet<String>>,
    pub outputs: ClassPropertyMapping<InputOrOutput>,
    pub export_as: Option<Vec<String>>,
    pub ng_template_guards: Vec<TemplateGuardMeta>,
    pub has_ng_template_context_guard: bool,
    pub coerced_input_fields: IndexSet<ClassPropertyName>,
    pub restricted_input_fields: IndexSet<ClassPropertyName>,
    pub string_literal_input_fields: IndexSet<ClassPropertyName>,
    pub undeclared_input_fields: IndexSet<ClassPropertyName>,
    pub public_methods: IndexSet<String>,
    pub is_generic: bool,
    pub base_class: Option<BaseClass>,
    pub is_poisoned: bool,
    pub is_structural: bool,
    pub is_standalone: bool,
    pub animation_trigger_names: Option<LegacyAnimationTriggerNames>,
    pub ng_content_selectors: Option<Vec<String>>,
    pub preserve_whitespaces: bool,
    pub imports: Option<Vec<Reference<ClassDeclaration>>>,
    pub foreign_imports: Option<Vec<ForeignComponentMeta>>,
    pub raw_imports: Option<P<Node>>,
    pub deferred_imports: Option<Vec<Reference<ClassDeclaration>>>,
    pub deferred_imports_by_block: Option<IndexMap<String, Vec<Reference<ClassDeclaration>>>>,
    pub schemas: Option<Vec<SchemaMetadata>>,
    pub decorator: Option<P<Node>>,
    pub host_directives: Option<Vec<HostDirectiveMeta>>,
    pub assumed_to_export_providers: bool,
    #[doc(hidden)]
    pub base_inputs_cache: BaseInputsCache,
}

/// Metadata collected for a directive or component within an `NgModule` or standalone scope.
///
/// Implements [`ngrs_compiler::render3::view::t2_api::DirectiveMeta`] directly for seamless template
/// binding with `R3TargetBinder`, and converts cleanly to [`TcbDirectiveMetadata`].
#[derive(Debug, Clone)]
pub struct DirectiveMeta {
    pub match_source: MatchSource,
    pub r#ref: Reference<ClassDeclaration>,
    pub is_explicitly_deferred: bool,
    pub deferred_blocks: Option<IndexSet<String>>,
    pub inner: Arc<DirectiveMetaInner>,
}

impl Deref for DirectiveMeta {
    type Target = DirectiveMetaInner;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for DirectiveMeta {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.inner)
    }
}

impl PartialEq for DirectiveMeta {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.match_source == other.match_source
            && self.r#ref == other.r#ref
            && self.is_explicitly_deferred == other.is_explicitly_deferred
            && self.deferred_blocks == other.deferred_blocks
            && (Arc::ptr_eq(&self.inner, &other.inner) || *self.inner == *other.inner)
    }
}

impl DirectiveMeta {
    /// Creates a baseline [`DirectiveMeta`] for `ref_` with sensible defaults.
    pub fn new(ref_: Reference<ClassDeclaration>) -> Self {
        let name = ref_.node.name.clone();
        Self {
            match_source: MatchSource::Selector,
            r#ref: ref_,
            is_explicitly_deferred: false,
            deferred_blocks: None,
            inner: Arc::new(DirectiveMetaInner {
                kind: MetaKind::Directive,
                name,
                selector: None,
                is_component: false,
                queries: Vec::new(),
                inputs: ClassPropertyMapping::empty(),
                input_field_names_from_metadata_array: None,
                outputs: ClassPropertyMapping::empty(),
                export_as: None,
                ng_template_guards: Vec::new(),
                has_ng_template_context_guard: false,
                coerced_input_fields: IndexSet::new(),
                restricted_input_fields: IndexSet::new(),
                string_literal_input_fields: IndexSet::new(),
                undeclared_input_fields: IndexSet::new(),
                public_methods: IndexSet::new(),
                is_generic: false,
                base_class: None,
                is_poisoned: false,
                is_structural: false,
                is_standalone: false,
                animation_trigger_names: None,
                ng_content_selectors: None,
                preserve_whitespaces: false,
                imports: None,
                foreign_imports: None,
                raw_imports: None,
                deferred_imports: None,
                deferred_imports_by_block: None,
                schemas: None,
                decorator: None,
                host_directives: None,
                assumed_to_export_providers: false,
                base_inputs_cache: BaseInputsCache::new(),
            }),
        }
    }

    /// Applies [`DirectiveTypeCheckMeta`] fields onto `self` and returns the updated [`DirectiveMeta`].
    #[must_use]
    pub fn with_type_check_meta(mut self, meta: DirectiveTypeCheckMeta) -> Self {
        self.ng_template_guards = meta.ng_template_guards;
        self.has_ng_template_context_guard = meta.has_ng_template_context_guard;
        self.coerced_input_fields = meta.coerced_input_fields;
        self.restricted_input_fields = meta.restricted_input_fields;
        self.string_literal_input_fields = meta.string_literal_input_fields;
        self.undeclared_input_fields = meta.undeclared_input_fields;
        self.public_methods = meta.public_methods;
        self.is_generic = meta.is_generic;
        self
    }

    /// Extracts the [`DirectiveTypeCheckMeta`] subset of fields.
    pub fn type_check_meta(&self) -> DirectiveTypeCheckMeta {
        DirectiveTypeCheckMeta {
            ng_template_guards: self.ng_template_guards.clone(),
            has_ng_template_context_guard: self.has_ng_template_context_guard,
            coerced_input_fields: self.coerced_input_fields.clone(),
            restricted_input_fields: self.restricted_input_fields.clone(),
            string_literal_input_fields: self.string_literal_input_fields.clone(),
            undeclared_input_fields: self.undeclared_input_fields.clone(),
            public_methods: self.public_methods.clone(),
            is_generic: self.is_generic,
        }
    }

    /// Converts this [`DirectiveMeta`] to a [`SimpleDirectiveMeta`].
    pub fn to_simple_directive_meta(&self) -> SimpleDirectiveMeta {
        SimpleDirectiveMeta {
            name: self.name.clone(),
            ref_key: self.r#ref.key.clone(),
            selector: self.selector.clone(),
            is_component: self.is_component,
            inputs: self.inputs().clone(),
            outputs: self.outputs.clone(),
            export_as: self.export_as.clone(),
            is_structural: self.is_structural,
            ng_content_selectors: self.ng_content_selectors.clone(),
            preserve_whitespaces: self.preserve_whitespaces,
            animation_trigger_names: self.animation_trigger_names.clone(),
            match_source: self.match_source,
        }
    }

    /// Builds a default [`TcbReferenceMetadata`] from `self.r#ref`.
    pub fn default_tcb_reference(&self) -> TcbReferenceMetadata {
        let module_name = self.r#ref.owned_by_module_guess().map(str::to_owned);
        let is_local = module_name.is_none();
        TcbReferenceMetadata {
            name: self.r#ref.node.name.clone(),
            module_name,
            is_local,
            unexported_diagnostic: None,
            key: self.r#ref.key.clone(),
            node_name_span: None,
            node_file_path: (!self.r#ref.node.source_file_path.is_empty())
                .then(|| self.r#ref.node.source_file_path.clone()),
        }
    }

    /// Converts this [`DirectiveMeta`] into [`TcbDirectiveMetadata`] for `ngrs_compiler::typecheck`.
    pub fn to_tcb_directive_metadata(
        &self,
        tcb_ref: TcbReferenceMetadata,
        type_parameters: Option<Vec<TcbTypeParameter>>,
        requires_inline_type_ctor: bool,
        has_ng_field_directive: bool,
    ) -> TcbDirectiveMetadata {
        let tcb_inputs = ClassPropertyMapping::from_entries(self.inputs.iter().map(|entry| {
            (
                entry.class_property_name.clone(),
                entry.to_tcb_input_mapping(None),
            )
        }));
        TcbDirectiveMetadata::new(TcbDirectiveMetadataInner {
            r#ref: tcb_ref,
            name: self.name.clone(),
            selector: self.selector.clone(),
            is_component: self.is_component,
            is_generic: self.is_generic,
            is_structural: self.is_structural,
            is_standalone: self.is_standalone,
            is_explicitly_deferred: self.is_explicitly_deferred,
            deferred_blocks: self.deferred_blocks.clone(),
            preserve_whitespaces: self.preserve_whitespaces,
            export_as: self.export_as.clone(),
            match_source: self.match_source,
            type_parameters,
            inputs: tcb_inputs,
            outputs: self.outputs.clone(),
            requires_inline_type_ctor,
            ng_template_guards: self.ng_template_guards.clone(),
            has_ng_template_context_guard: self.has_ng_template_context_guard,
            has_ng_field_directive,
            coerced_input_fields: self.coerced_input_fields.clone(),
            restricted_input_fields: self.restricted_input_fields.clone(),
            string_literal_input_fields: self.string_literal_input_fields.clone(),
            undeclared_input_fields: self.undeclared_input_fields.clone(),
            public_methods: self.public_methods.clone(),
            ng_content_selectors: self.ng_content_selectors.clone(),
            animation_trigger_names: self.animation_trigger_names.clone(),
            base_inputs_cache: TcbBaseInputsCache::new(),
        })
    }

    /// Convenience conversion into [`TcbDirectiveMetadata`] using [`Self::default_tcb_reference`].
    pub fn to_default_tcb_directive_metadata(&self) -> TcbDirectiveMetadata {
        self.to_tcb_directive_metadata(self.default_tcb_reference(), None, false, false)
    }
}

impl T2DirectiveMeta for DirectiveMeta {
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
            let mapped = InputMapping {
                class_property_name: entry.class_property_name.clone(),
                binding_property_name: entry.binding_property_name.clone(),
                is_signal: entry.is_signal,
                required: existing.is_some_and(|e| e.required),
                transform: existing.and_then(|e| e.transform.clone()),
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

/// Metadata for a pipe within an `NgModule` or standalone scope.
#[derive(Debug, Clone, PartialEq)]
pub struct PipeMeta {
    pub kind: MetaKind,
    pub r#ref: Reference<ClassDeclaration>,
    pub name: Option<String>,
    pub name_expr: Option<P<Node>>,
    pub is_standalone: bool,
    pub is_pure: bool,
    pub decorator: Option<P<Node>>,
    pub is_explicitly_deferred: bool,
    pub deferred_blocks: Option<IndexSet<String>>,
}

impl PipeMeta {
    /// Creates a baseline [`PipeMeta`] for `ref_` and `name`.
    pub fn new(ref_: Reference<ClassDeclaration>, name: Option<String>) -> Self {
        Self {
            kind: MetaKind::Pipe,
            r#ref: ref_,
            name,
            name_expr: None,
            is_standalone: false,
            is_pure: true,
            decorator: None,
            is_explicitly_deferred: false,
            deferred_blocks: None,
        }
    }

    /// Builds a default [`TcbReferenceMetadata`] from `self.r#ref`.
    pub fn default_tcb_reference(&self) -> TcbReferenceMetadata {
        let module_name = self.r#ref.owned_by_module_guess().map(str::to_owned);
        let is_local = module_name.is_none();
        TcbReferenceMetadata {
            name: self.r#ref.node.name.clone(),
            module_name,
            is_local,
            unexported_diagnostic: None,
            key: self.r#ref.key.clone(),
            node_name_span: None,
            node_file_path: (!self.r#ref.node.source_file_path.is_empty())
                .then(|| self.r#ref.node.source_file_path.clone()),
        }
    }

    /// Converts this [`PipeMeta`] into [`TcbPipeMetadata`] if `self.name` is present.
    pub fn to_tcb_pipe_metadata(&self, tcb_ref: TcbReferenceMetadata) -> Option<TcbPipeMetadata> {
        let name = self.name.as_ref()?;
        Some(TcbPipeMetadata {
            name: name.clone(),
            r#ref: tcb_ref,
            is_explicitly_deferred: self.is_explicitly_deferred,
            deferred_blocks: self.deferred_blocks.clone(),
        })
    }

    /// Convenience conversion into [`TcbPipeMetadata`] using [`Self::default_tcb_reference`].
    pub fn to_default_tcb_pipe_metadata(&self) -> Option<TcbPipeMetadata> {
        self.to_tcb_pipe_metadata(self.default_tcb_reference())
    }
}

/// Reads metadata for directives, pipes, and `NgModule`s from a particular source (such as a
/// local registry or `.d.ts` files).
pub trait MetadataReader {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta>;
    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta>;
    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta>;
}

impl<T: MetadataReader + ?Sized> MetadataReader for &T {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        (**self).get_directive_metadata(node)
    }

    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        (**self).get_ng_module_metadata(node)
    }

    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        (**self).get_pipe_metadata(node)
    }
}

impl<T: MetadataReader + ?Sized> MetadataReader for Box<T> {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        (**self).get_directive_metadata(node)
    }

    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        (**self).get_ng_module_metadata(node)
    }

    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        (**self).get_pipe_metadata(node)
    }
}

impl<T: MetadataReader + ?Sized> MetadataReader for Rc<T> {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        (**self).get_directive_metadata(node)
    }

    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        (**self).get_ng_module_metadata(node)
    }

    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        (**self).get_pipe_metadata(node)
    }
}

impl<T: MetadataReader + ?Sized> MetadataReader for Arc<T> {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        (**self).get_directive_metadata(node)
    }

    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        (**self).get_ng_module_metadata(node)
    }

    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        (**self).get_pipe_metadata(node)
    }
}

/// A [`MetadataReader`] which also provides access to the set of all known trait classes.
pub trait MetadataReaderWithIndex: MetadataReader {
    fn get_known(&self, kind: MetaKind) -> Vec<ClassDeclaration>;
}

impl<T: MetadataReaderWithIndex + ?Sized> MetadataReaderWithIndex for &T {
    fn get_known(&self, kind: MetaKind) -> Vec<ClassDeclaration> {
        (**self).get_known(kind)
    }
}

impl<T: MetadataReaderWithIndex + ?Sized> MetadataReaderWithIndex for Box<T> {
    fn get_known(&self, kind: MetaKind) -> Vec<ClassDeclaration> {
        (**self).get_known(kind)
    }
}

impl<T: MetadataReaderWithIndex + ?Sized> MetadataReaderWithIndex for Rc<T> {
    fn get_known(&self, kind: MetaKind) -> Vec<ClassDeclaration> {
        (**self).get_known(kind)
    }
}

impl<T: MetadataReaderWithIndex + ?Sized> MetadataReaderWithIndex for Arc<T> {
    fn get_known(&self, kind: MetaKind) -> Vec<ClassDeclaration> {
        (**self).get_known(kind)
    }
}

/// Provides lookup of `NgModule`s that export or re-export a given directive or pipe.
pub trait NgModuleIndex {
    fn get_ng_modules_exporting(
        &self,
        directive_or_pipe: &ClassDeclaration,
    ) -> Vec<Reference<ClassDeclaration>>;
}

impl<T: NgModuleIndex + ?Sized> NgModuleIndex for &T {
    fn get_ng_modules_exporting(
        &self,
        directive_or_pipe: &ClassDeclaration,
    ) -> Vec<Reference<ClassDeclaration>> {
        (**self).get_ng_modules_exporting(directive_or_pipe)
    }
}

/// Registers new metadata for directives, pipes, and `NgModule`s.
pub trait MetadataRegistry {
    fn register_directive_metadata(&self, meta: DirectiveMeta);
    fn register_ng_module_metadata(&self, meta: NgModuleMeta);
    fn register_pipe_metadata(&self, meta: PipeMeta);
}

impl<T: MetadataRegistry + ?Sized> MetadataRegistry for &T {
    fn register_directive_metadata(&self, meta: DirectiveMeta) {
        (**self).register_directive_metadata(meta);
    }

    fn register_ng_module_metadata(&self, meta: NgModuleMeta) {
        (**self).register_ng_module_metadata(meta);
    }

    fn register_pipe_metadata(&self, meta: PipeMeta) {
        (**self).register_pipe_metadata(meta);
    }
}

impl<T: MetadataRegistry + ?Sized> MetadataRegistry for Box<T> {
    fn register_directive_metadata(&self, meta: DirectiveMeta) {
        (**self).register_directive_metadata(meta);
    }

    fn register_ng_module_metadata(&self, meta: NgModuleMeta) {
        (**self).register_ng_module_metadata(meta);
    }

    fn register_pipe_metadata(&self, meta: PipeMeta) {
        (**self).register_pipe_metadata(meta);
    }
}

impl<T: MetadataRegistry + ?Sized> MetadataRegistry for Rc<T> {
    fn register_directive_metadata(&self, meta: DirectiveMeta) {
        (**self).register_directive_metadata(meta);
    }

    fn register_ng_module_metadata(&self, meta: NgModuleMeta) {
        (**self).register_ng_module_metadata(meta);
    }

    fn register_pipe_metadata(&self, meta: PipeMeta) {
        (**self).register_pipe_metadata(meta);
    }
}

impl<T: MetadataRegistry + ?Sized> MetadataRegistry for Arc<T> {
    fn register_directive_metadata(&self, meta: DirectiveMeta) {
        (**self).register_directive_metadata(meta);
    }

    fn register_ng_module_metadata(&self, meta: NgModuleMeta) {
        (**self).register_ng_module_metadata(meta);
    }

    fn register_pipe_metadata(&self, meta: PipeMeta) {
        (**self).register_pipe_metadata(meta);
    }
}
