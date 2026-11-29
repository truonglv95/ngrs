//! Adapts `ngtsc`'s [`TypeCheckBlockMetadata`] (`TypeCheckableDirectiveMeta` + TS AST nodes) into
//! `ngrs_compiler`'s detached [`TcbTypeCheckBlockMetadata`] and [`TcbComponentMetadata`].
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_adapter.ts`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::expression_parser::ast::{AST, AbsoluteSourceSpan, BindingPipe};
use ngrs_compiler::output::output_ast::{
    Expression, ExpressionType, TransplantedType, Type, TypeModifier,
};
use ngrs_compiler::property_mapping::ClassPropertyMapping;
use ngrs_compiler::render3::r3_ast::{
    DeferredBlock, DeferredTrigger, Element, HostElement, RecursiveVisitor,
    Reference as TmplReference, Template, TemplateAttr, walk_element, walk_nodes, walk_template,
};
use ngrs_compiler::render3::view::t2_api::{
    BindingConsumer, BindingNode, BoundTarget, ConflictingHostDirectiveBinding, DirectiveOwner,
    ForeignComponentMeta as T2ForeignComponentMeta, HostTarget, ReferenceTarget, ScopedNode,
    Target, TemplateEntity,
};
use ngrs_compiler::typecheck::api::{
    BaseInputsCache as TcbBaseInputsCache, TcbComponentMetadata, TcbDirectiveMetadata,
    TcbDirectiveMetadataInner, TcbInputMapping, TcbPipeMetadata, TcbReferenceKey,
    TcbReferenceMetadata, TcbTypeCheckBlockMetadata, TcbTypeParameter, TypeCheckId,
};
use ngrs_compiler::typecheck::ops::TcbGenericContextBehavior;
use rustc_hash::FxHashMap;
use tsrs_ast::{
    Node, NodeId, get_source_file_of_node, is_class_declaration, is_computed_property_name,
    is_identifier, is_property_access_expression, is_property_declaration,
};
use tsrs_core::P;

use crate::imports::{
    EmittedReference, ImportFlags, Reference, ReferenceEmitResult,
    assert_successful_reference_emit,
};
use crate::incremental::source_file_to_abs_path;
use crate::reflection::{ClassDeclaration, ReflectionHost};
use crate::translator::translate_type;
use crate::translator::typescript_ast_factory::unwrap_node_from_wrapped;
use crate::util::node_start_and_width;

use super::api::{TypeCheckBlockMetadata, TypeCheckableDirectiveMeta};
use super::environment::Environment;
use super::reference_emit_environment::default_tcb_type_import_flags;
use super::tcb_util::{generate_tcb_type_parameters, temp_print};
use super::type_constructor::requires_inline_type_ctor;
use super::type_parameter_emitter::TypeParameterEmitter;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct SpanTagKey {
    tag: u8,
    start: usize,
    end: usize,
    extra: usize,
}

impl SpanTagKey {
    fn from_owner(owner: &DirectiveOwner) -> Self {
        let extra = match owner {
            DirectiveOwner::Template(t) => t.template_attrs.first().map_or(usize::MAX, |ta| match ta {
                TemplateAttr::Text(a) => a.source_span.start.offset,
                TemplateAttr::Bound(b) => b.source_span.start.offset,
            }),
            DirectiveOwner::Element(e) => e.start_source_span.end.offset,
            DirectiveOwner::HostElement(_) => 0,
        };
        let s = owner.source_span();
        Self {
            tag: owner.kind_tag(),
            start: s.start.offset,
            end: s.end.offset,
            extra,
        }
    }

    fn from_binding(binding: &BindingNode) -> Self {
        let s = binding.source_span();
        Self {
            tag: binding.kind_tag(),
            start: s.start.offset,
            end: s.end.offset,
            extra: 0,
        }
    }

    fn from_reference(r: &TmplReference) -> Self {
        Self {
            tag: 99,
            start: r.source_span.start.offset,
            end: r.source_span.end.offset,
            extra: 0,
        }
    }
}

struct BucketStore<K, V> {
    buckets: FxHashMap<SpanTagKey, Vec<(K, V)>>,
}

impl<K: PartialEq, V> Default for BucketStore<K, V> {
    fn default() -> Self {
        Self {
            buckets: FxHashMap::default(),
        }
    }
}

impl<K: PartialEq, V> BucketStore<K, V> {
    fn insert(&mut self, hash_key: SpanTagKey, key: K, val: V) {
        let bucket = self.buckets.entry(hash_key).or_default();
        if let Some(existing) = bucket.iter_mut().find(|(k, _)| *k == key) {
            existing.1 = val;
        } else {
            bucket.push((key, val));
        }
    }

    fn get(&self, hash_key: &SpanTagKey, key: &K) -> Option<&V> {
        self.buckets
            .get(hash_key)?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }
}

/// Owned adapted [`BoundTarget<TcbDirectiveMetadata>`] delegating non-directive queries to the
/// original `BoundTarget<TypeCheckableDirectiveMeta>` while serving pre-adapted
/// [`TcbDirectiveMetadata`] slices and references without runtime borrow conflicts.
pub struct AdaptedBoundTarget {
    delegate: Arc<dyn BoundTarget<TypeCheckableDirectiveMeta> + Send + Sync>,
    target: Target<TcbDirectiveMetadata>,
    used_directives: Vec<TcbDirectiveMetadata>,
    eagerly_used_directives: Vec<TcbDirectiveMetadata>,
    directives_of_node: FxHashMap<SpanTagKey, Vec<TcbDirectiveMetadata>>,
    reference_targets: BucketStore<TmplReference, ReferenceTarget<TcbDirectiveMetadata>>,
    binding_consumers: BucketStore<BindingNode, BindingConsumer<TcbDirectiveMetadata>>,
    conflicting_bindings:
        FxHashMap<SpanTagKey, Vec<ConflictingHostDirectiveBinding<TcbDirectiveMetadata>>>,
}

impl BoundTarget<TcbDirectiveMetadata> for AdaptedBoundTarget {
    fn target(&self) -> &Target<TcbDirectiveMetadata> {
        &self.target
    }

    fn get_directives_of_node(&self, node: &DirectiveOwner) -> Option<&[TcbDirectiveMetadata]> {
        self.directives_of_node
            .get(&SpanTagKey::from_owner(node))
            .map(Vec::as_slice)
    }

    fn get_foreign_component(&self, element: &Element) -> Option<&T2ForeignComponentMeta> {
        self.delegate.get_foreign_component(element)
    }

    fn get_reference_target(
        &self,
        reference: &TmplReference,
    ) -> Option<&ReferenceTarget<TcbDirectiveMetadata>> {
        self.reference_targets
            .get(&SpanTagKey::from_reference(reference), reference)
    }

    fn get_consumer_of_binding(
        &self,
        binding: &BindingNode,
    ) -> Option<&BindingConsumer<TcbDirectiveMetadata>> {
        self.binding_consumers
            .get(&SpanTagKey::from_binding(binding), binding)
    }

    fn get_expression_target(&self, expr: &AST) -> Option<&TemplateEntity> {
        self.delegate.get_expression_target(expr)
    }

    fn get_definition_node_of_symbol(&self, symbol: &TemplateEntity) -> Option<&ScopedNode> {
        self.delegate.get_definition_node_of_symbol(symbol)
    }

    fn get_nesting_level(&self, node: &ScopedNode) -> usize {
        self.delegate.get_nesting_level(node)
    }

    fn get_entities_in_scope(&self, node: Option<&ScopedNode>) -> &[TemplateEntity] {
        self.delegate.get_entities_in_scope(node)
    }

    fn get_used_directives(&self) -> Vec<TcbDirectiveMetadata> {
        self.used_directives.clone()
    }

    fn get_eagerly_used_directives(&self) -> Vec<TcbDirectiveMetadata> {
        self.eagerly_used_directives.clone()
    }

    fn get_used_pipes(&self) -> Vec<String> {
        self.delegate.get_used_pipes()
    }

    fn get_eagerly_used_pipes(&self) -> Vec<String> {
        self.delegate.get_eagerly_used_pipes()
    }

    fn get_defer_blocks(&self) -> &[DeferredBlock] {
        self.delegate.get_defer_blocks()
    }

    fn get_deferred_trigger_target(
        &self,
        block: &DeferredBlock,
        trigger: &DeferredTrigger,
    ) -> Option<Element> {
        self.delegate.get_deferred_trigger_target(block, trigger)
    }

    fn is_deferred(&self, node: &DirectiveOwner) -> bool {
        self.delegate.is_deferred(node)
    }

    fn get_defer_blocks_of_node(&self, node: &DirectiveOwner) -> Vec<DeferredBlock> {
        self.delegate.get_defer_blocks_of_node(node)
    }

    fn get_defer_blocks_of_pipe(&self, ast: &BindingPipe) -> Vec<DeferredBlock> {
        self.delegate.get_defer_blocks_of_pipe(ast)
    }

    fn get_conflicting_host_directive_bindings(
        &self,
        node: &DirectiveOwner,
    ) -> Option<&[ConflictingHostDirectiveBinding<TcbDirectiveMetadata>]> {
        self.conflicting_bindings
            .get(&SpanTagKey::from_owner(node))
            .map(Vec::as_slice)
    }
}

/// Owned bundle returned by [`adapt_type_check_block_metadata`] ready to pass to
/// [`ngrs_compiler::typecheck::generate_type_check_block`].
pub struct AdaptedTcbBlockBundle {
    pub id: TypeCheckId,
    pub adapted_bound_target: AdaptedBoundTarget,
    pub pipes: Option<IndexMap<String, TcbPipeMetadata>>,
    pub schemas: Vec<SchemaMetadata>,
    pub is_standalone: bool,
    pub preserve_whitespaces: bool,
    pub component: TcbComponentMetadata,
}

impl AdaptedTcbBlockBundle {
    /// Borrows this bundle as a [`TcbTypeCheckBlockMetadata`] for `generate_type_check_block`.
    pub fn as_tcb_meta(&self) -> TcbTypeCheckBlockMetadata<'_> {
        TcbTypeCheckBlockMetadata {
            id: self.id.clone(),
            bound_target: &self.adapted_bound_target,
            pipes: self.pipes.clone(),
            schemas: self.schemas.clone(),
            is_standalone: self.is_standalone,
            preserve_whitespaces: self.preserve_whitespaces,
        }
    }
}

struct AdapterCtx<'a, 'env> {
    component_ref_key: TcbReferenceKey,
    env: &'a mut Environment<'env>,
    reflector: &'a dyn ReflectionHost,
    generic_context_behavior: TcbGenericContextBehavior,
    ref_cache: FxHashMap<NodeId, TcbReferenceMetadata>,
    dir_cache: FxHashMap<(NodeId, u8), TcbDirectiveMetadata>,
}

impl AdapterCtx<'_, '_> {
    fn extract_ref(&mut self, ref_: &Reference<ClassDeclaration>) -> TcbReferenceMetadata {
        if let Some(cached) = self.ref_cache.get(&ref_.node.id) {
            return cached.clone();
        }
        let extracted = extract_reference_metadata(ref_, self.env);
        self.ref_cache.insert(ref_.node.id, extracted.clone());
        extracted
    }

    fn convert_dir(&mut self, dir: &TypeCheckableDirectiveMeta) -> TcbDirectiveMetadata {
        let cache_key = (dir.r#ref.node.id, dir.match_source as u8);
        // Only use cache when `match_source == Selector`; `HostDirective` matches can carry
        // distinct merged input/output alias maps on different elements.
        if dir.match_source == ngrs_compiler::render3::view::t2_api::MatchSource::Selector
            && let Some(cached) = self.dir_cache.get(&cache_key)
        {
            return cached.clone();
        }

        let dir_tcb_ref = self.extract_ref(&dir.r#ref);
        let behavior = if dir_tcb_ref.key == self.component_ref_key {
            self.generic_context_behavior
        } else {
            TcbGenericContextBehavior::UseEmitter
        };

        let (type_parameters, _) =
            adapt_generics(&dir.r#ref.node, self.env, self.reflector, behavior);
        let core_supports_signal_brand = self.env.core_supports_signal_brand;
        let mut coerced_input_fields = dir.coerced_input_fields.clone();

        let fallback_dir_type_expr = if !core_supports_signal_brand
            && dir.inputs.iter().any(|i| i.is_signal)
        {
            let base = self.env.emit_env.reference_tcb_value(&dir_tcb_ref).print();
            match &type_parameters {
                Some(tps) if !tps.is_empty() => {
                    let anys = vec!["any"; tps.len()].join(", ");
                    Some(format!("{base}<{anys}>"))
                }
                _ => Some(base),
            }
        } else {
            None
        };

        let inputs = ClassPropertyMapping::from_entries(dir.inputs.iter().map(|input| {
            let mut transform_type = input.transform.as_ref().map(|tr| {
                let context_file = self.env.context_file();
                let ref_emitter = self.env.emit_env.ref_emitter;
                let type_node = translate_type(
                    &Type::Transplanted(TransplantedType::new(
                        tr.r#type.clone(),
                        TypeModifier::None,
                    )),
                    context_file,
                    self.reflector,
                    ref_emitter,
                    &mut self.env.emit_env.import_manager,
                );
                temp_print(type_node, Some(context_file))
            });

            let mut is_signal = input.is_signal;
            if is_signal && !core_supports_signal_brand {
                is_signal = false;
                coerced_input_fields.insert(input.class_property_name.clone());
                if transform_type.is_none()
                    && let Some(dir_ty) = &fallback_dir_type_expr
                {
                    let quoted = ngrs_compiler::typecheck::ops::codegen::TcbExpr::quote_and_escape(
                        &input.class_property_name,
                    );
                    transform_type = Some(format!(
                        "({dir_ty}[{quoted}] extends () => infer __NgIn ? __NgIn : any)"
                    ));
                }
            }

            (
                input.class_property_name.clone(),
                TcbInputMapping {
                    class_property_name: input.class_property_name.clone(),
                    binding_property_name: input.binding_property_name.clone(),
                    is_signal,
                    required: input.required,
                    transform_type,
                },
            )
        }));

        let requires_inline = requires_inline_type_ctor(&dir.r#ref.node, self.reflector, |r| {
            self.env.can_reference_type(r)
        });
        let has_ng_field_directive = has_ng_field_directive_member(dir.r#ref.node.node);

        let tcb_dir = TcbDirectiveMetadata::new(TcbDirectiveMetadataInner {
            r#ref: dir_tcb_ref,
            name: dir.name.clone(),
            selector: dir.selector.clone(),
            is_component: dir.is_component,
            is_generic: dir.is_generic,
            is_structural: dir.is_structural,
            is_standalone: dir.is_standalone,
            is_explicitly_deferred: dir.is_explicitly_deferred,
            deferred_blocks: dir.deferred_blocks.clone(),
            preserve_whitespaces: dir.preserve_whitespaces,
            export_as: dir.export_as.clone(),
            match_source: dir.match_source,
            type_parameters,
            inputs,
            outputs: dir.outputs.clone(),
            requires_inline_type_ctor: requires_inline,
            ng_template_guards: dir.ng_template_guards.clone(),
            has_ng_template_context_guard: dir.has_ng_template_context_guard,
            has_ng_field_directive,
            coerced_input_fields,
            restricted_input_fields: dir.restricted_input_fields.clone(),
            string_literal_input_fields: dir.string_literal_input_fields.clone(),
            undeclared_input_fields: dir.undeclared_input_fields.clone(),
            public_methods: dir.public_methods.clone(),
            ng_content_selectors: dir.ng_content_selectors.clone(),
            animation_trigger_names: dir.animation_trigger_names.clone(),
            base_inputs_cache: TcbBaseInputsCache::new(),
        });

        if dir.match_source == ngrs_compiler::render3::view::t2_api::MatchSource::Selector {
            self.dir_cache.insert(cache_key, tcb_dir.clone());
        }
        tcb_dir
    }
}

struct TargetPrepopulator<'b, 'a, 'env> {
    ctx: &'b mut AdapterCtx<'a, 'env>,
    delegate: &'b dyn BoundTarget<TypeCheckableDirectiveMeta>,
    has_any_directives: bool,
    directives_of_node: &'b mut FxHashMap<SpanTagKey, Vec<TcbDirectiveMetadata>>,
    reference_targets: &'b mut BucketStore<TmplReference, ReferenceTarget<TcbDirectiveMetadata>>,
    binding_consumers: &'b mut BucketStore<BindingNode, BindingConsumer<TcbDirectiveMetadata>>,
    conflicting_bindings:
        &'b mut FxHashMap<SpanTagKey, Vec<ConflictingHostDirectiveBinding<TcbDirectiveMetadata>>>,
}

impl TargetPrepopulator<'_, '_, '_> {
    fn record_owner(&mut self, owner: DirectiveOwner) {
        if let Some(dirs) = self.delegate.get_directives_of_node(&owner) {
            let converted = dirs.iter().map(|d| self.ctx.convert_dir(d)).collect();
            self.directives_of_node
                .insert(SpanTagKey::from_owner(&owner), converted);
        }
        if let Some(conflicts) = self.delegate.get_conflicting_host_directive_bindings(&owner) {
            let converted = conflicts
                .iter()
                .map(|c| ConflictingHostDirectiveBinding {
                    directive: self.ctx.convert_dir(&c.directive),
                    class_property_name: c.class_property_name.clone(),
                    conflicting_aliases: c.conflicting_aliases.clone(),
                    kind: c.kind,
                })
                .collect();
            self.conflicting_bindings
                .insert(SpanTagKey::from_owner(&owner), converted);
        }
    }

    fn record_binding(&mut self, binding: BindingNode) {
        if let Some(consumer) = self.delegate.get_consumer_of_binding(&binding) {
            let converted = match consumer {
                BindingConsumer::Directive(d) => {
                    BindingConsumer::Directive(self.ctx.convert_dir(d))
                }
                BindingConsumer::Element(el) => BindingConsumer::Element(el.clone()),
                BindingConsumer::Template(tpl) => BindingConsumer::Template(tpl.clone()),
            };
            self.binding_consumers
                .insert(SpanTagKey::from_binding(&binding), binding, converted);
        }
    }

    fn record_reference(&mut self, r: &TmplReference) {
        if let Some(target) = self.delegate.get_reference_target(r) {
            let converted = match target {
                ReferenceTarget::Directive { directive, node } => ReferenceTarget::Directive {
                    directive: self.ctx.convert_dir(directive),
                    node: node.clone(),
                },
                ReferenceTarget::Element(el) => ReferenceTarget::Element(el.clone()),
                ReferenceTarget::Template(tpl) => ReferenceTarget::Template(tpl.clone()),
            };
            self.reference_targets
                .insert(SpanTagKey::from_reference(r), r.clone(), converted);
        }
    }

    fn record_host_element(&mut self, host_el: &HostElement) {
        self.record_owner(DirectiveOwner::HostElement(host_el.clone()));
        for b in &host_el.bindings {
            self.record_binding(BindingNode::BoundAttribute(b.clone()));
        }
        for l in &host_el.listeners {
            self.record_binding(BindingNode::BoundEvent(l.clone()));
        }
    }
}

impl RecursiveVisitor for TargetPrepopulator<'_, '_, '_> {
    fn visit_element(&mut self, element: &Element) {
        if self.has_any_directives {
            self.record_owner(DirectiveOwner::Element(element.clone()));
        }
        for a in &element.attributes {
            self.record_binding(BindingNode::TextAttribute(a.clone()));
        }
        for i in &element.inputs {
            self.record_binding(BindingNode::BoundAttribute(i.clone()));
        }
        for o in &element.outputs {
            self.record_binding(BindingNode::BoundEvent(o.clone()));
        }
        for r in &element.references {
            self.record_reference(r);
        }
        walk_element(self, element);
    }

    fn visit_template(&mut self, template: &Template) {
        if self.has_any_directives {
            self.record_owner(DirectiveOwner::Template(template.clone()));
        }
        for a in &template.attributes {
            self.record_binding(BindingNode::TextAttribute(a.clone()));
        }
        for i in &template.inputs {
            self.record_binding(BindingNode::BoundAttribute(i.clone()));
        }
        for o in &template.outputs {
            self.record_binding(BindingNode::BoundEvent(o.clone()));
        }
        for ta in &template.template_attrs {
            match ta {
                TemplateAttr::Text(t) => self.record_binding(BindingNode::TextAttribute(t.clone())),
                TemplateAttr::Bound(b) => {
                    self.record_binding(BindingNode::BoundAttribute(b.clone()));
                }
            }
        }
        for r in &template.references {
            self.record_reference(r);
        }
        walk_template(self, template);
    }
}

/// Pre-extracted thread-safe inputs allowing [`TargetPrepopulator`] (`walk_nodes`) and optionally
/// full [`prepare_deferred_tcb_block_metadata`] to run on Rayon worker threads inside
/// `ParallelShimJob::run`.
pub enum DeferredAdaptedTcbBundle {
    Ready(Box<AdaptedTcbBlockBundle>),
    Deferred(Box<PreparedTcbBlockBundle>),
    Unprepared {
        meta: TypeCheckBlockMetadata,
        behavior: TcbGenericContextBehavior,
        shim_dir: String,
    },
}

pub struct PreparedTcbBlockBundle {
    pub id: TypeCheckId,
    pub delegate: Arc<dyn BoundTarget<TypeCheckableDirectiveMeta> + Send + Sync>,
    pub used_directives: Vec<TcbDirectiveMetadata>,
    pub eagerly_used_directives: Vec<TcbDirectiveMetadata>,
    pub dir_by_node_id: FxHashMap<NodeId, TcbDirectiveMetadata>,
    pub pipes: Option<IndexMap<String, TcbPipeMetadata>>,
    pub schemas: Vec<SchemaMetadata>,
    pub is_standalone: bool,
    pub preserve_whitespaces: bool,
    pub component: TcbComponentMetadata,
}

impl DeferredAdaptedTcbBundle {
    #[inline]
    pub fn id(&self) -> &TypeCheckId {
        match self {
            Self::Ready(b) => &b.id,
            Self::Deferred(p) => &p.id,
            Self::Unprepared { meta, .. } => &meta.id,
        }
    }

    pub fn into_adapted_with_env(
        self,
        ref_: &Reference<ClassDeclaration>,
        env: &mut Environment<'_>,
        reflector: &dyn ReflectionHost,
        shared_cache: &mut SharedTcbAdapterCache,
    ) -> AdaptedTcbBlockBundle {
        match self {
            Self::Ready(b) => *b,
            Self::Deferred(p) => p.build_adapted(),
            Self::Unprepared {
                meta,
                behavior,
                shim_dir,
            } => {
                let shim_dir_id = shared_cache.intern_shim_dir(&shim_dir);
                prepare_deferred_tcb_block_metadata(
                    ref_,
                    &meta,
                    env,
                    reflector,
                    behavior,
                    shim_dir_id,
                    shared_cache,
                )
                .into_adapted_prepared()
            }
        }
    }

    pub fn into_adapted_prepared(self) -> AdaptedTcbBlockBundle {
        match self {
            Self::Ready(b) => *b,
            Self::Deferred(p) => p.build_adapted(),
            Self::Unprepared { .. } => {
                panic!("Unprepared bundle requires into_adapted_with_env")
            }
        }
    }
}

struct PreconvertedTargetPrepopulator<'a> {
    dir_by_node_id: &'a FxHashMap<NodeId, TcbDirectiveMetadata>,
    delegate: &'a dyn BoundTarget<TypeCheckableDirectiveMeta>,
    has_any_directives: bool,
    directives_of_node: &'a mut FxHashMap<SpanTagKey, Vec<TcbDirectiveMetadata>>,
    reference_targets: &'a mut BucketStore<TmplReference, ReferenceTarget<TcbDirectiveMetadata>>,
    binding_consumers: &'a mut BucketStore<BindingNode, BindingConsumer<TcbDirectiveMetadata>>,
}

impl PreconvertedTargetPrepopulator<'_> {
    #[inline]
    fn lookup_dir(&self, d: &TypeCheckableDirectiveMeta) -> TcbDirectiveMetadata {
        self.dir_by_node_id
            .get(&d.r#ref.node.id)
            .expect("all Selector-matched directives exist in used_directives")
            .clone()
    }

    fn record_owner(&mut self, owner: DirectiveOwner) -> bool {
        if let Some(dirs) = self.delegate.get_directives_of_node(&owner) {
            let has_dirs = !dirs.is_empty();
            let converted = dirs.iter().map(|d| self.lookup_dir(d)).collect();
            self.directives_of_node
                .insert(SpanTagKey::from_owner(&owner), converted);
            has_dirs
        } else {
            false
        }
    }

    fn record_binding(&mut self, binding: BindingNode) {
        if let Some(consumer) = self.delegate.get_consumer_of_binding(&binding) {
            let converted = match consumer {
                BindingConsumer::Directive(d) => BindingConsumer::Directive(self.lookup_dir(d)),
                BindingConsumer::Element(el) => BindingConsumer::Element(el.clone()),
                BindingConsumer::Template(tpl) => BindingConsumer::Template(tpl.clone()),
            };
            self.binding_consumers
                .insert(SpanTagKey::from_binding(&binding), binding, converted);
        }
    }

    fn record_reference(&mut self, r: &TmplReference) {
        if let Some(target) = self.delegate.get_reference_target(r) {
            let converted = match target {
                ReferenceTarget::Directive { directive, node } => ReferenceTarget::Directive {
                    directive: self.lookup_dir(directive),
                    node: node.clone(),
                },
                ReferenceTarget::Element(el) => ReferenceTarget::Element(el.clone()),
                ReferenceTarget::Template(tpl) => ReferenceTarget::Template(tpl.clone()),
            };
            self.reference_targets
                .insert(SpanTagKey::from_reference(r), r.clone(), converted);
        }
    }
}

impl RecursiveVisitor for PreconvertedTargetPrepopulator<'_> {
    fn visit_element(&mut self, element: &Element) {
        let el_has_dirs =
            self.has_any_directives && self.record_owner(DirectiveOwner::Element(element.clone()));
        if el_has_dirs {
            for a in &element.attributes {
                self.record_binding(BindingNode::TextAttribute(a.clone()));
            }
        }
        for i in &element.inputs {
            self.record_binding(BindingNode::BoundAttribute(i.clone()));
        }
        for o in &element.outputs {
            self.record_binding(BindingNode::BoundEvent(o.clone()));
        }
        for r in &element.references {
            self.record_reference(r);
        }
        walk_element(self, element);
    }

    fn visit_template(&mut self, template: &Template) {
        if self.has_any_directives {
            self.record_owner(DirectiveOwner::Template(template.clone()));
        }
        for a in &template.attributes {
            self.record_binding(BindingNode::TextAttribute(a.clone()));
        }
        for i in &template.inputs {
            self.record_binding(BindingNode::BoundAttribute(i.clone()));
        }
        for o in &template.outputs {
            self.record_binding(BindingNode::BoundEvent(o.clone()));
        }
        for ta in &template.template_attrs {
            match ta {
                TemplateAttr::Text(t) => self.record_binding(BindingNode::TextAttribute(t.clone())),
                TemplateAttr::Bound(b) => {
                    self.record_binding(BindingNode::BoundAttribute(b.clone()));
                }
            }
        }
        for r in &template.references {
            self.record_reference(r);
        }
        walk_template(self, template);
    }
}

impl PreparedTcbBlockBundle {
    pub fn build_adapted(self) -> AdaptedTcbBlockBundle {
        let orig_target = self.delegate.target();
        let adapted_target = Target {
            template: orig_target.template.clone(),
            host: None,
        };
        let mut directives_of_node = FxHashMap::default();
        let mut reference_targets = BucketStore::default();
        let mut binding_consumers = BucketStore::default();
        let has_any_directives = !self.used_directives.is_empty();

        if let Some(tpl_nodes) = &orig_target.template {
            let mut prepop = PreconvertedTargetPrepopulator {
                dir_by_node_id: &self.dir_by_node_id,
                delegate: self.delegate.as_ref(),
                has_any_directives,
                directives_of_node: &mut directives_of_node,
                reference_targets: &mut reference_targets,
                binding_consumers: &mut binding_consumers,
            };
            walk_nodes(&mut prepop, tpl_nodes);
        }

        let adapted_bound_target = AdaptedBoundTarget {
            delegate: self.delegate,
            target: adapted_target,
            used_directives: self.used_directives,
            eagerly_used_directives: self.eagerly_used_directives,
            directives_of_node,
            reference_targets,
            binding_consumers,
            conflicting_bindings: FxHashMap::default(),
        };

        AdaptedTcbBlockBundle {
            id: self.id,
            adapted_bound_target,
            pipes: self.pipes,
            schemas: self.schemas,
            is_standalone: self.is_standalone,
            preserve_whitespaces: self.preserve_whitespaces,
            component: self.component,
        }
    }
}

/// Sentinel directory ID used to share external module references (`@angular/core`, `@angular/common`,
/// etc.) globally across all directories in a [`SharedTcbAdapterCache`].
pub const EXTERNAL_SHIM_DIR_ID: u32 = u32::MAX;

/// Cross-component cache shared across a [`super::context::TypeCheckContextImpl`] pass (or Rayon
/// worker chunk) so shared directives (`HighlightDirective`, `RouterOutlet`, etc.) and pipes
/// (`UpperCasePipe`, `DecimalPipe`, etc.) aren't re-emitted and re-adapted hundreds of times.
#[derive(Default)]
pub struct SharedTcbAdapterCache {
    pub shim_dir_ids: FxHashMap<String, u32>,
    pub can_ref_cache: FxHashMap<(NodeId, u32), bool>,
    pub ref_cache: FxHashMap<(NodeId, u32), TcbReferenceMetadata>,
    pub dir_cache: FxHashMap<(NodeId, u32), TcbDirectiveMetadata>,
}

impl SharedTcbAdapterCache {
    #[inline]
    pub fn intern_shim_dir(&mut self, shim_dir: &str) -> u32 {
        if let Some(&id) = self.shim_dir_ids.get(shim_dir) {
            return id;
        }
        let next = self.shim_dir_ids.len() as u32;
        self.shim_dir_ids.insert(shim_dir.to_owned(), next);
        next
    }

    #[inline]
    pub fn key_for_ref(ref_: &Reference<ClassDeclaration>, shim_dir_id: u32) -> (NodeId, u32) {
        if ref_.owned_by_module_guess().is_some() {
            (ref_.node.id, EXTERNAL_SHIM_DIR_ID)
        } else {
            (ref_.node.id, shim_dir_id)
        }
    }
}

/// Fast preparation for parallel shim rendering: converts only the unique directives in
/// `used_directives` and defers the full template [`TargetPrepopulator`] walk to Rayon workers
/// whenever no host bindings or `hostDirectives` alias remappings are present.
pub fn prepare_deferred_tcb_block_metadata(
    ref_: &Reference<ClassDeclaration>,
    meta: &TypeCheckBlockMetadata,
    env: &mut Environment<'_>,
    reflector: &dyn ReflectionHost,
    generic_context_behavior: TcbGenericContextBehavior,
    shim_dir_id: u32,
    shared_cache: &mut SharedTcbAdapterCache,
) -> DeferredAdaptedTcbBundle {
    let orig_target = meta.bound_target.target();
    let used_raw = meta.bound_target.get_used_directives();
    let can_defer_walk = orig_target.host.is_none()
        && used_raw.iter().all(|d| {
            d.match_source == ngrs_compiler::render3::view::t2_api::MatchSource::Selector
        });

    if !can_defer_walk {
        return DeferredAdaptedTcbBundle::Ready(Box::new(adapt_type_check_block_metadata(
            ref_,
            meta,
            env,
            reflector,
            generic_context_behavior,
        )));
    }

    let comp_ref_key = SharedTcbAdapterCache::key_for_ref(ref_, shim_dir_id);
    let component_tcb_ref = if let Some(cached) = shared_cache.ref_cache.get(&comp_ref_key) {
        cached.clone()
    } else {
        let r = extract_reference_metadata(ref_, env);
        if env.emit_env.fatal_errors.is_empty() {
            shared_cache.ref_cache.insert(comp_ref_key, r.clone());
        }
        r
    };
    let core_supports_signal_brand = env.core_supports_signal_brand;

    let mut ctx = AdapterCtx {
        component_ref_key: component_tcb_ref.key.clone(),
        env,
        reflector,
        generic_context_behavior,
        ref_cache: FxHashMap::from_iter([(ref_.node.id, component_tcb_ref.clone())]),
        dir_cache: FxHashMap::default(),
    };

    let convert_with_shared = |d: &TypeCheckableDirectiveMeta,
                               ctx: &mut AdapterCtx<'_, '_>,
                               shared: &mut SharedTcbAdapterCache|
     -> TcbDirectiveMetadata {
        let shareable = core_supports_signal_brand
            && d.r#ref.node.id != ref_.node.id
            && d.match_source == ngrs_compiler::render3::view::t2_api::MatchSource::Selector
            && d.inputs.iter().all(|i| i.transform.is_none());
        if shareable {
            let key = SharedTcbAdapterCache::key_for_ref(&d.r#ref, shim_dir_id);
            if let Some(cached) = shared.dir_cache.get(&key) {
                return cached.clone();
            }
            if let Some(cached_ref) = shared.ref_cache.get(&key) {
                ctx.ref_cache.insert(d.r#ref.node.id, cached_ref.clone());
            }
            let converted = ctx.convert_dir(d);
            if ctx.env.emit_env.fatal_errors.is_empty() {
                shared
                    .ref_cache
                    .entry(key)
                    .or_insert_with(|| converted.r#ref.clone());
                shared.dir_cache.insert(key, converted.clone());
            }
            converted
        } else {
            ctx.convert_dir(d)
        }
    };

    let mut dir_by_node_id =
        FxHashMap::with_capacity_and_hasher(used_raw.len(), rustc_hash::FxBuildHasher);
    let mut used_directives = Vec::with_capacity(used_raw.len());
    for d in &used_raw {
        let converted = convert_with_shared(d, &mut ctx, shared_cache);
        dir_by_node_id.insert(d.r#ref.node.id, converted.clone());
        used_directives.push(converted);
    }
    let eagerly_used_directives: Vec<TcbDirectiveMetadata> = meta
        .bound_target
        .get_eagerly_used_directives()
        .iter()
        .map(|d| convert_with_shared(d, &mut ctx, shared_cache))
        .collect();

    let pipes = meta.pipes.as_ref().map(|pipe_map| {
        let mut out = IndexMap::new();
        for pipe_name in meta.bound_target.get_used_pipes() {
            if out.contains_key(&pipe_name) {
                continue;
            }
            if let Some(pipe) = pipe_map.get(&pipe_name)
                && let Some(name) = &pipe.name
            {
                let p_key = SharedTcbAdapterCache::key_for_ref(&pipe.r#ref, shim_dir_id);
                let pipe_ref = if let Some(cached) = shared_cache.ref_cache.get(&p_key) {
                    cached.clone()
                } else {
                    let extracted = ctx.extract_ref(&pipe.r#ref);
                    if ctx.env.emit_env.fatal_errors.is_empty() {
                        shared_cache.ref_cache.insert(p_key, extracted.clone());
                    }
                    extracted
                };
                out.insert(
                    pipe_name,
                    TcbPipeMetadata {
                        name: name.clone(),
                        r#ref: pipe_ref,
                        is_explicitly_deferred: pipe.is_explicitly_deferred,
                        deferred_blocks: pipe.deferred_blocks.clone(),
                    },
                );
            }
        }
        out
    });

    let (comp_type_parameters, comp_type_arguments) = adapt_generics(
        &ref_.node,
        ctx.env,
        ctx.reflector,
        generic_context_behavior,
    );

    let component = TcbComponentMetadata {
        r#ref: component_tcb_ref,
        type_parameters: comp_type_parameters,
        type_arguments: comp_type_arguments,
    };

    DeferredAdaptedTcbBundle::Deferred(Box::new(PreparedTcbBlockBundle {
        id: meta.id.clone(),
        delegate: Arc::clone(&meta.bound_target),
        used_directives,
        eagerly_used_directives,
        dir_by_node_id,
        pipes,
        schemas: meta.schemas.clone(),
        is_standalone: meta.is_standalone,
        preserve_whitespaces: meta.preserve_whitespaces,
        component,
    }))
}

/// Adapts `ngtsc` [`TypeCheckBlockMetadata`] into an [`AdaptedTcbBlockBundle`] ready for
/// [`ngrs_compiler::typecheck::generate_type_check_block`].
///
/// Mirrors `adaptTypeCheckBlockMetadata` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_adapter.ts`.
pub fn adapt_type_check_block_metadata(
    ref_: &Reference<ClassDeclaration>,
    meta: &TypeCheckBlockMetadata,
    env: &mut Environment<'_>,
    reflector: &dyn ReflectionHost,
    generic_context_behavior: TcbGenericContextBehavior,
) -> AdaptedTcbBlockBundle {
    let component_tcb_ref = extract_reference_metadata(ref_, env);
    let mut ctx = AdapterCtx {
        component_ref_key: component_tcb_ref.key.clone(),
        env,
        reflector,
        generic_context_behavior,
        ref_cache: FxHashMap::from_iter([(ref_.node.id, component_tcb_ref.clone())]),
        dir_cache: FxHashMap::default(),
    };

    let orig_target = meta.bound_target.target();
    let adapted_host = orig_target.host.as_ref().map(|h| HostTarget {
        node: h.node.clone(),
        directives: h.directives.iter().map(|d| ctx.convert_dir(d)).collect(),
    });
    let adapted_target = Target {
        template: orig_target.template.clone(),
        host: adapted_host,
    };

    let used_directives: Vec<TcbDirectiveMetadata> = meta
        .bound_target
        .get_used_directives()
        .iter()
        .map(|d| ctx.convert_dir(d))
        .collect();
    let eagerly_used_directives: Vec<TcbDirectiveMetadata> = meta
        .bound_target
        .get_eagerly_used_directives()
        .iter()
        .map(|d| ctx.convert_dir(d))
        .collect();

    let mut directives_of_node = FxHashMap::default();
    let mut reference_targets = BucketStore::default();
    let mut binding_consumers = BucketStore::default();
    let mut conflicting_bindings = FxHashMap::default();
    let has_any_directives = !used_directives.is_empty();

    {
        let mut prepop = TargetPrepopulator {
            ctx: &mut ctx,
            delegate: meta.bound_target.as_ref(),
            has_any_directives,
            directives_of_node: &mut directives_of_node,
            reference_targets: &mut reference_targets,
            binding_consumers: &mut binding_consumers,
            conflicting_bindings: &mut conflicting_bindings,
        };
        if let Some(tpl_nodes) = &orig_target.template {
            walk_nodes(&mut prepop, tpl_nodes);
        }
        if let Some(host) = &orig_target.host {
            prepop.record_host_element(&host.node);
        }
    }

    let pipes = meta.pipes.as_ref().map(|pipe_map| {
        let mut out = IndexMap::new();
        for pipe_name in meta.bound_target.get_used_pipes() {
            if out.contains_key(&pipe_name) {
                continue;
            }
            if let Some(pipe) = pipe_map.get(&pipe_name)
                && let Some(name) = &pipe.name
            {
                out.insert(
                    pipe_name,
                    TcbPipeMetadata {
                        name: name.clone(),
                        r#ref: ctx.extract_ref(&pipe.r#ref),
                        is_explicitly_deferred: pipe.is_explicitly_deferred,
                        deferred_blocks: pipe.deferred_blocks.clone(),
                    },
                );
            }
        }
        out
    });

    let (comp_type_parameters, comp_type_arguments) = adapt_generics(
        &ref_.node,
        ctx.env,
        ctx.reflector,
        generic_context_behavior,
    );

    let component = TcbComponentMetadata {
        r#ref: component_tcb_ref,
        type_parameters: comp_type_parameters,
        type_arguments: comp_type_arguments,
    };

    let adapted_bound_target = AdaptedBoundTarget {
        delegate: Arc::clone(&meta.bound_target),
        target: adapted_target,
        used_directives,
        eagerly_used_directives,
        directives_of_node,
        reference_targets,
        binding_consumers,
        conflicting_bindings,
    };

    AdaptedTcbBlockBundle {
        id: meta.id.clone(),
        adapted_bound_target,
        pipes,
        schemas: meta.schemas.clone(),
        is_standalone: meta.is_standalone,
        preserve_whitespaces: meta.preserve_whitespaces,
        component,
    }
}

fn adapt_generics(
    node: &ClassDeclaration,
    env: &mut Environment<'_>,
    reflector: &dyn ReflectionHost,
    mut generic_context_behavior: TcbGenericContextBehavior,
) -> (Option<Vec<TcbTypeParameter>>, Option<Vec<String>>) {
    let class_like = node.class_like_node().unwrap_or(node.node);
    let Some(raw_params) = class_like
        .type_parameter_list()
        .map(|l| l.nodes())
        .filter(|p| !p.is_empty())
    else {
        return (None, None);
    };

    if !env.config.use_context_generic_type {
        generic_context_behavior = TcbGenericContextBehavior::FallbackToAny;
    }

    let context_file = env.context_file();
    let origin_sf = get_source_file_of_node(node.node);

    match generic_context_behavior {
        TcbGenericContextBehavior::UseEmitter => {
            let emitter = TypeParameterEmitter::new(Some(raw_params), reflector);
            let can_emit = emitter.can_emit(|r| env.can_reference_type(r));
            let emitted_params = if can_emit {
                let ref_emitter = env.emit_env.ref_emitter;
                emitter.emit(|r| {
                    let emit_res =
                        ref_emitter.emit(r, context_file, default_tcb_type_import_flags());
                    let emitted =
                        assert_successful_reference_emit(emit_res, context_file.as_node(), "symbol")
                            .ok()?;
                    Some(translate_type(
                        &Type::Expression(ExpressionType::new(
                            emitted.expression,
                            TypeModifier::None,
                            None,
                        )),
                        context_file,
                        reflector,
                        ref_emitter,
                        &mut env.emit_env.import_manager,
                    ))
                })
            } else {
                None
            };
            let type_parameters = match emitted_params.as_deref() {
                Some(emitted) => generate_tcb_type_parameters(emitted, Some(context_file)),
                None => generate_tcb_type_parameters(raw_params, origin_sf),
            };
            let type_arguments = type_parameters.iter().map(|p| p.name.clone()).collect();
            (Some(type_parameters), Some(type_arguments))
        }
        TcbGenericContextBehavior::CopyClassNodes => {
            let type_parameters = generate_tcb_type_parameters(raw_params, origin_sf);
            let type_arguments = type_parameters.iter().map(|p| p.name.clone()).collect();
            (Some(type_parameters), Some(type_arguments))
        }
        TcbGenericContextBehavior::FallbackToAny => {
            let type_parameters = generate_tcb_type_parameters(raw_params, origin_sf);
            let type_arguments = vec!["any".to_owned(); raw_params.len()];
            (Some(type_parameters), Some(type_arguments))
        }
    }
}

fn extract_reference_metadata(
    ref_: &Reference<ClassDeclaration>,
    env: &Environment<'_>,
) -> TcbReferenceMetadata {
    let mut name = ref_
        .debug_name()
        .map_or_else(|| ref_.node.name.clone(), str::to_owned);
    let mut module_name = ref_.owned_by_module_guess().map(str::to_owned);
    let mut unexported_diagnostic: Option<String> = None;
    let mut is_local = true;

    let decl_sf = get_source_file_of_node(ref_.node.node);
    let node_name = ref_.node.name_node;
    let node_name_span = node_start_and_width(node_name, decl_sf)
        .map(|(s, w)| AbsoluteSourceSpan::new(s as usize, (s + w) as usize));
    let node_file_path = decl_sf.map(|sf| source_file_to_abs_path(&sf).into_string());

    if let (Some(copied_origin), Some(sf)) = (&env.emit_env.copied_source_origin_path, decl_sf) {
        let ref_file = source_file_to_abs_path(&sf);
        if &ref_file == copied_origin {
            let key = match node_name_span {
                Some(span) => format!("{}#{}", ref_file.as_str(), span.start),
                None => name.clone(),
            };
            return TcbReferenceMetadata {
                name,
                module_name: None,
                is_local: true,
                unexported_diagnostic: None,
                key,
                node_name_span,
                node_file_path: Some(ref_file.into_string()),
            };
        }
    }

    let emitted = env.emit_env.ref_emitter.emit(
        &ref_.to_erased(),
        env.context_file(),
        ImportFlags::NoAliasing,
    );
    match emitted {
        ReferenceEmitResult::Emitted(EmittedReference { expression, .. }) => match expression {
            Expression::External(ext) => {
                if let Some(ext_name) = ext.value.name {
                    name = ext_name.into_owned();
                }
                module_name = ext.value.module_name.map(std::borrow::Cow::into_owned);
                is_local = false;
            }
            Expression::WrappedNode(wrapped) => {
                if let Some(raw_node) = unwrap_node_from_wrapped(&wrapped.node)
                    && let Some(extracted_name) = extract_name_from_expr(raw_node)
                {
                    name = extracted_name;
                }
            }
            _ => {}
        },
        ReferenceEmitResult::Failed(failed) => {
            unexported_diagnostic = Some(failed.reason);
            is_local = false;
        }
    }

    let key = match (&node_file_path, node_name_span) {
        (Some(path), Some(span)) => format!("{path}#{}", span.start),
        _ => match &module_name {
            Some(m) => format!("{m}#{name}"),
            None => name.clone(),
        },
    };

    TcbReferenceMetadata {
        name,
        module_name,
        is_local,
        unexported_diagnostic,
        key,
        node_name_span,
        node_file_path,
    }
}

fn extract_name_from_expr(node: P<Node>) -> Option<String> {
    if is_identifier(node) {
        Some(node.text().to_owned())
    } else if is_property_access_expression(node) {
        let pa = node.as_property_access_expression();
        let recv = extract_name_from_expr(pa.expression())?;
        Some(format!("{recv}.{}", pa.name().text()))
    } else {
        None
    }
}

fn has_ng_field_directive_member(class_node: P<Node>) -> bool {
    if !is_class_declaration(class_node) {
        return false;
    }
    class_node.members().iter().copied().any(|member| {
        if !is_property_declaration(member) {
            return false;
        }
        let Some(name) = member.name() else {
            return false;
        };
        if !is_computed_property_name(name) {
            return false;
        }
        name.expression()
            .is_some_and(|expr| is_identifier(expr) && expr.text() == "ɵNgFieldDirective")
    })
}
