//! Port of `@angular/compiler/src/template/pipeline/src/ingest.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/ingest.ts`

use std::collections::HashSet;

use indexmap::{IndexMap, IndexSet};

use crate::constant_pool::ConstantPool;
use crate::core::SecurityContext;
use crate::expression_parser::ast as e;
use crate::i18n::i18n_ast as i18n;
use crate::ml_parser::tags::split_ns_name;
use crate::output::output_ast as o;
use crate::render3::r3_ast as t;
use crate::render3::view::api::{R3ComponentDeferMetadata, R3ForeignComponentMetadata};
use crate::render3::view::i18n::util::icu_from_i18n_message;
use crate::schema::{DomElementSchemaRegistry, ElementSchemaRegistry};
use crate::template_parser::binding_parser::{BindingParser, calc_possible_security_contexts};
use crate::util::{ParseError, ParseSourceSpan};

use super::super::ir;
use super::compilation::{
    CompilationJob, ComponentCompilationJob, ContextVariableValue, HostBindingCompilationJob,
    TemplateCompilationMode, TemplateJobFeatures,
};
use super::conversion::{
    binary_operator_for_str, namespace_for_key, prefix_with_namespace, unary_operator_for_str,
};
use super::namespaces::{MATH_ML_NAMESPACE, SVG_NAMESPACE};

const NG_TEMPLATE_TAG_NAME: &str = "ng-template";
const ANIMATE_PREFIX: &str = "animate.";

/// Checks whether `meta` represents the root of an i18n message (`meta instanceof i18n.Message`).
#[inline]
pub fn is_i18n_root_node(meta: Option<&i18n::I18nMeta>) -> bool {
    matches!(meta, Some(i18n::I18nMeta::Message(_)))
}

fn is_single_i18n_icu(meta: Option<&i18n::I18nMeta>) -> Option<&i18n::Message> {
    let Some(i18n::I18nMeta::Message(msg)) = meta else {
        return None;
    };
    if msg.nodes.len() == 1
        && matches!(
            msg.nodes.first(),
            Some(i18n::Node::Icu(_) | i18n::Node::IcuPlaceholder(_))
        )
    {
        Some(msg)
    } else {
        None
    }
}

/// Processes a Render3 template AST and converts it into a [`ComponentCompilationJob`] in the
/// intermediate representation.
#[allow(clippy::too_many_arguments)]
pub fn ingest_component<'a>(
    component_name: impl Into<String>,
    template: &[t::Node],
    constant_pool: &'a mut ConstantPool,
    compilation_mode: TemplateCompilationMode,
    relative_context_file_path: impl Into<String>,
    i18n_use_external_ids: bool,
    defer_meta: R3ComponentDeferMetadata,
    all_deferrable_deps_fn: Option<o::ReadVarExpr>,
    relative_template_path: Option<String>,
    enable_debug_locations: bool,
    legacy_optional_chaining: bool,
    foreign_imports: Option<Vec<R3ForeignComponentMetadata>>,
) -> ComponentCompilationJob<'a> {
    let mut job = ComponentCompilationJob::new(
        component_name,
        constant_pool,
        compilation_mode,
        relative_context_file_path,
        i18n_use_external_ids,
        defer_meta,
        all_deferrable_deps_fn,
        relative_template_path,
        enable_debug_locations,
        legacy_optional_chaining,
        foreign_imports,
    );
    job.features = TemplateJobFeatures::none();
    let root_xref = job.root_xref;
    ingest_nodes(&mut job, root_xref, template);
    job
}

/// Input descriptor for [`ingest_host_binding`].
#[derive(Debug, Clone)]
pub struct HostBindingInput {
    pub component_name: String,
    pub component_selector: String,
    pub properties: Option<Vec<e::ParsedProperty>>,
    pub attributes: IndexMap<String, o::Expression>,
    pub events: Option<Vec<e::ParsedEvent>>,
    pub legacy_optional_chaining: bool,
    pub enable_css_var_namespacing: bool,
}

/// Processes a host binding AST and converts it into a [`HostBindingCompilationJob`] in the IR.
pub fn ingest_host_binding<'a>(
    input: HostBindingInput,
    binding_parser: &mut BindingParser<'_>,
    constant_pool: &'a mut ConstantPool,
) -> HostBindingCompilationJob<'a> {
    let dom_schema = DomElementSchemaRegistry::new();
    let mut job = HostBindingCompilationJob::new(
        input.component_name,
        constant_pool,
        TemplateCompilationMode::DomOnly,
        input.legacy_optional_chaining,
    );
    job.enable_css_var_namespacing = input.enable_css_var_namespacing;
    job.features = TemplateJobFeatures::none();

    for mut property in input.properties.unwrap_or_default() {
        let mut binding_kind = ir::BindingKind::Property;
        if let Some(stripped) = property.name.strip_prefix("attr.") {
            property.name = stripped.to_string();
            binding_kind = ir::BindingKind::Attribute;
        }
        if property.is_legacy_animation {
            binding_kind = ir::BindingKind::LegacyAnimation;
            job.features.has_animations = true;
        }
        if property.is_animation {
            binding_kind = ir::BindingKind::Animation;
            job.features.has_animations = true;
        }
        if binding_kind == ir::BindingKind::Attribute && property.name.starts_with(ANIMATE_PREFIX) {
            job.features.has_animations = true;
        }

        if binding_kind == ir::BindingKind::Attribute {
            let report = dom_schema.validate_attribute(&property.name);
            if report.error
                && let Some(msg) = report.msg
            {
                binding_parser
                    .errors
                    .push(ParseError::new(property.source_span.clone(), msg));
            }
        } else if binding_kind == ir::BindingKind::Property
            && !property.name.starts_with("class.")
            && !property.name.starts_with("style.")
            && !property.name.starts_with("class!")
            && !property.name.starts_with("style!")
        {
            let report = dom_schema.validate_property(&property.name);
            if report.error
                && let Some(msg) = report.msg
            {
                binding_parser
                    .errors
                    .push(ParseError::new(property.source_span.clone(), msg));
            }
        }

        let security_contexts = calc_host_binding_security_contexts(
            binding_parser,
            &dom_schema,
            &input.component_selector,
            &property.name,
            binding_kind == ir::BindingKind::Attribute,
        );
        ingest_dom_property(&mut job, &property, binding_kind, security_contexts);
    }

    for (name, expr) in input.attributes {
        if name.starts_with(ANIMATE_PREFIX) {
            job.features.has_animations = true;
        }
        if name == "ngNonBindable" {
            job.features.has_non_bindable = true;
        }
        let security_contexts = calc_host_binding_security_contexts(
            binding_parser,
            &dom_schema,
            &input.component_selector,
            &name,
            true,
        );
        ingest_host_attribute(&mut job, name, expr, security_contexts);
    }

    for event in input.events.unwrap_or_default() {
        if matches!(
            event.event_type,
            e::ParsedEventType::Animation | e::ParsedEventType::LegacyAnimation
        ) {
            job.features.has_animations = true;
        }
        ingest_host_event(&mut job, &event);
    }

    job
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn calc_host_binding_security_contexts(
    binding_parser: &BindingParser<'_>,
    dom_schema: &DomElementSchemaRegistry,
    selector: &str,
    name: &str,
    is_attribute: bool,
) -> Vec<SecurityContext> {
    let declaring_selector_contexts =
        binding_parser.calc_possible_security_contexts(selector, name, is_attribute);
    let concrete_host_contexts = calc_possible_security_contexts(
        dom_schema,
        None,
        dom_schema.get_mapped_prop_name(name),
        is_attribute,
    );
    let concrete_host_non_none_contexts: Vec<SecurityContext> = concrete_host_contexts
        .iter()
        .copied()
        .filter(|&ctx| ctx != SecurityContext::None)
        .collect();
    let concrete_host_non_none_count = concrete_host_non_none_contexts.len();
    let has_concrete_host_none_context =
        concrete_host_non_none_count != concrete_host_contexts.len();

    if has_concrete_host_none_context && concrete_host_non_none_count > 0 {
        return concrete_host_contexts;
    }

    if concrete_host_non_none_contexts
        .iter()
        .any(|ctx| !declaring_selector_contexts.contains(ctx))
    {
        return concrete_host_contexts;
    }

    declaring_selector_contexts
        .into_iter()
        .filter(|&ctx| ctx != SecurityContext::None)
        .collect()
}

fn ingest_dom_property(
    job: &mut HostBindingCompilationJob<'_>,
    property: &e::ParsedProperty,
    binding_kind: ir::BindingKind,
    security_contexts: Vec<SecurityContext>,
) {
    let expression: ir::BindingExpression = match &property.expression.ast {
        e::AST::Interpolation(interp) => {
            let exprs = interp
                .expressions
                .iter()
                .map(|expr| convert_ast(expr, job, Some(&property.source_span)))
                .collect();
            ir::BindingExpression::Interpolation(ir::Interpolation::new(
                interp.strings.clone(),
                exprs,
                Vec::new(),
            ))
        }
        ast => ir::BindingExpression::Expression(convert_ast(
            ast,
            job,
            Some(&property.source_span),
        )),
    };
    let root_xref = job.root.xref;
    job.root.update.push(ir::create_binding_op(
        root_xref,
        binding_kind,
        property.name.clone(),
        expression,
        None,
        security_contexts,
        false,
        false,
        None,
        None,
        property.source_span.clone(),
    ));
}

#[inline]
fn empty_source_span() -> ParseSourceSpan {
    ParseSourceSpan::empty()
}

fn ingest_host_attribute(
    job: &mut HostBindingCompilationJob<'_>,
    name: String,
    value: o::Expression,
    security_contexts: Vec<SecurityContext>,
) {
    let span = value.source_span().cloned().unwrap_or_else(empty_source_span);
    let root_xref = job.root.xref;
    let attr_binding = ir::create_binding_op(
        root_xref,
        ir::BindingKind::Attribute,
        name,
        value,
        None,
        security_contexts,
        true,
        false,
        None,
        None,
        span,
    );
    job.root.update.push(attr_binding);
}

fn ingest_host_event(job: &mut HostBindingCompilationJob<'_>, event: &e::ParsedEvent) {
    let root_xref = job.root.xref;
    let handler_ops = make_listener_handler_ops(job, &event.handler.ast, &event.handler_span);
    let event_binding: ir::CreateOp = if event.event_type == e::ParsedEventType::Animation {
        let anim_kind = if event.name.ends_with("enter") {
            ir::AnimationKind::Enter
        } else {
            ir::AnimationKind::Leave
        };
        ir::CreateOp::from(ir::create_animation_listener_op(
            root_xref,
            ir::SlotHandle::new(),
            event.name.clone(),
            None,
            handler_ops,
            anim_kind,
            event.target_or_phase.clone(),
            true,
            event.source_span.clone(),
        ))
    } else {
        let (phase, target) = if event.event_type != e::ParsedEventType::LegacyAnimation {
            (None, event.target_or_phase.clone())
        } else {
            (event.target_or_phase.clone(), None)
        };
        ir::CreateOp::from(ir::create_listener_op(
            root_xref,
            ir::SlotHandle::new(),
            event.name.clone(),
            None,
            handler_ops,
            phase,
            target,
            true,
            event.source_span.clone(),
        ))
    };
    job.root.create.push(event_binding);
}

// ============================================================================
// Component Template Node Ingestion
// ============================================================================

fn ingest_nodes(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    template: &[t::Node],
) {
    for node in template {
        match node {
            t::Node::Element(el) => ingest_element(job, view_xref, el),
            t::Node::Template(tmpl) => ingest_template(job, view_xref, tmpl),
            t::Node::Content(content) => ingest_content(job, view_xref, content),
            t::Node::Text(text) => ingest_text(job, view_xref, text, None),
            t::Node::BoundText(bound_text) => ingest_bound_text(job, view_xref, bound_text, None),
            t::Node::IfBlock(if_block) => ingest_if_block(job, view_xref, if_block),
            t::Node::SwitchBlock(switch_block) => ingest_switch_block(job, view_xref, switch_block),
            t::Node::DeferredBlock(defer_block) => ingest_defer_block(job, view_xref, defer_block),
            t::Node::Icu(icu) => ingest_icu(job, view_xref, icu),
            t::Node::ForLoopBlock(for_block) => ingest_for_block(job, view_xref, for_block),
            t::Node::LetDeclaration(let_decl) => ingest_let_declaration(job, view_xref, let_decl),
            t::Node::BoundaryBlock(boundary) => ingest_boundary_block(job, view_xref, boundary),
            t::Node::Comment(_) => {
                panic!("Unsupported template node: Comment");
            }
            other => {
                panic!(
                    "Unsupported template node: {:?}",
                    std::mem::discriminant(other)
                );
            }
        }
    }
}

fn ingest_element(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    element: &t::Element,
) {
    if element.i18n.is_some() {
        job.features.has_i18n = true;
    }
    let i18n_tag_placeholder = match &element.i18n {
        None | Some(i18n::I18nMeta::Message(_)) => None,
        Some(i18n::I18nMeta::Node(n)) => match &**n {
            i18n::Node::TagPlaceholder(tp) => Some(tp.clone()),
            other => panic!("Unhandled i18n metadata type for element: {other:?}"),
        },
    };

    let id = job.allocate_xref_id();

    if let Some(foreign_comp) = job.get_foreign_component(element).cloned() {
        job.features.has_foreign_component = true;
        ingest_foreign_component(job, view_xref, id, element, &foreign_comp);
        return;
    }

    let (namespace_key, element_name) = split_ns_name(&element.name, true);
    let namespace = namespace_for_key(namespace_key);
    if namespace != ir::Namespace::HTML {
        job.features.has_non_html_namespace = true;
    }
    let mut start_op = ir::create_element_start_op(
        element_name,
        id,
        namespace,
        i18n_tag_placeholder,
        element.start_source_span.clone(),
        element.source_span.clone(),
    );
    ingest_references(&mut start_op.local_refs, &element.references);

    let start_handle = start_op.handle.clone();
    let start_tag = start_op.tag.clone();
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(start_op);

    ingest_element_bindings(
        job,
        view_xref,
        id,
        &start_handle,
        start_tag.as_deref(),
        namespace,
        element,
    );

    let mut i18n_block_id: Option<ir::XrefId> = None;
    if let Some(i18n::I18nMeta::Message(msg)) = &element.i18n {
        let block_id = job.allocate_xref_id();
        i18n_block_id = Some(block_id);
        job.view_mut(view_xref)
            .expect("view must exist")
            .create
            .push(ir::create_i18n_start_op(
                block_id,
                (**msg).clone(),
                None,
                Some(element.start_source_span.clone()),
            ));
    }

    ingest_nodes(job, view_xref, &element.children);

    let end_span = element
        .end_source_span
        .clone()
        .unwrap_or_else(|| element.start_source_span.clone());
    let end_op = ir::create_element_end_op(id, Some(end_span.clone()));
    let view = job.view_mut(view_xref).expect("view must exist");
    let end_op_id = view.create.push(end_op);

    if let Some(block_id) = i18n_block_id {
        view.create.insert_before(
            end_op_id,
            ir::create_i18n_end_op(block_id, Some(end_span)),
        );
    }
}

fn ingest_foreign_component(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    id: ir::XrefId,
    element: &t::Element,
    foreign_comp: &R3ForeignComponentMetadata,
) {
    let mut props = IndexMap::new();
    for attr in &element.attributes {
        props.insert(attr.name.clone(), o::literal(attr.value.as_str()));
    }
    for input in &element.inputs {
        let expr = convert_ast(&input.value.ast, job, Some(&input.source_span));
        props.insert(input.name.clone(), expr);
    }

    let mut content_blocks: Vec<&t::ContentBlock> = Vec::new();
    let mut child_nodes: Vec<t::Node> = Vec::new();

    for child in &element.children {
        if let t::Node::ContentBlock(cb) = child {
            content_blocks.push(cb);
        } else {
            child_nodes.push(child.clone());
        }
    }

    for block in content_blocks {
        let block_view_xref = job.allocate_view(view_xref);
        {
            let block_view = job.view_mut(block_view_xref).expect("block view must exist");
            for (i, var) in block.variables.iter().enumerate() {
                block_view
                    .context_variables
                    .insert(var.name.clone(), ContextVariableValue::Index(i));
            }
        }
        ingest_nodes(job, block_view_xref, &block.children);
        job.view_mut(view_xref)
            .expect("view must exist")
            .create
            .push(ir::create_content_op(
                id,
                block_view_xref,
                block.name.clone(),
                block.start_source_span.clone(),
                block.source_span.clone(),
            ));
    }

    if !child_nodes.is_empty() {
        let child_view_xref = job.allocate_view(view_xref);
        ingest_nodes(job, child_view_xref, &child_nodes);
        job.view_mut(view_xref)
            .expect("view must exist")
            .create
            .push(ir::create_content_op(
                id,
                child_view_xref,
                "children",
                element.start_source_span.clone(),
                element.source_span.clone(),
            ));
    }

    let const_index = job.add_const(foreign_comp.component.clone(), None);
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(ir::create_foreign_component_op(
            id,
            const_index,
            props,
            Some(element.start_source_span.clone()),
        ));
}

fn ingest_template(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    tmpl: &t::Template,
) {
    if tmpl.i18n.is_some() {
        job.features.has_i18n = true;
    }
    let i18n_placeholder = match &tmpl.i18n {
        None | Some(i18n::I18nMeta::Message(_)) => None,
        Some(i18n::I18nMeta::Node(n)) => match &**n {
            i18n::Node::TagPlaceholder(tp) => Some(ir::TemplateI18nPlaceholder::Tag(tp.clone())),
            other => panic!("Unhandled i18n metadata type for template: {other:?}"),
        },
    };

    let child_view_xref = job.allocate_view(view_xref);

    let (namespace_prefix, tag_name_without_namespace) = match tmpl.tag_name.as_deref() {
        Some(tag_name) => {
            let (ns, stripped) = split_ns_name(tag_name, true);
            (ns, Some(stripped.to_string()))
        }
        None => (Some(""), None),
    };

    let namespace = namespace_for_key(namespace_prefix);
    let function_name_suffix = match &tag_name_without_namespace {
        None => String::new(),
        Some(stripped) => prefix_with_namespace(stripped, namespace),
    };
    let template_kind = if is_plain_template(tmpl) {
        ir::TemplateKind::NgTemplate
    } else {
        ir::TemplateKind::Structural
    };

    let mut template_op = ir::create_template_op(
        child_view_xref,
        template_kind,
        tag_name_without_namespace,
        function_name_suffix,
        namespace,
        i18n_placeholder,
        tmpl.start_source_span.clone(),
        tmpl.source_span.clone(),
    );
    ingest_references(&mut template_op.local_refs, &tmpl.references);

    let tpl_handle = template_op.handle.clone();
    let tpl_tag = template_op.tag.clone();
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(template_op);

    ingest_template_bindings(
        job,
        view_xref,
        child_view_xref,
        &tpl_handle,
        tpl_tag.as_deref(),
        tmpl,
        Some(template_kind),
    );
    ingest_nodes(job, child_view_xref, &tmpl.children);

    {
        let child_view = job.view_mut(child_view_xref).expect("child view must exist");
        for var in &tmpl.variables {
            let val = if var.value.is_empty() {
                "$implicit".to_string()
            } else {
                var.value.clone()
            };
            child_view
                .context_variables
                .insert(var.name.clone(), ContextVariableValue::Property(val));
        }
    }

    if template_kind == ir::TemplateKind::NgTemplate
        && let Some(i18n::I18nMeta::Message(msg)) = &tmpl.i18n
    {
        let id = job.allocate_xref_id();
        let end_span = tmpl
            .end_source_span
            .clone()
            .unwrap_or_else(|| tmpl.start_source_span.clone());
        let child_view = job.view_mut(child_view_xref).expect("child view must exist");
        let head = child_view.create.head();
        let tail = child_view.create.tail();
        child_view.create.insert_after(
            head,
            ir::create_i18n_start_op(
                id,
                (**msg).clone(),
                None,
                Some(tmpl.start_source_span.clone()),
            ),
        );
        child_view
            .create
            .insert_before(tail, ir::create_i18n_end_op(id, Some(end_span)));
    }
}

fn ingest_content(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    content: &t::Content,
) {
    job.features.has_ng_content = true;
    if content.i18n.is_some() {
        job.features.has_i18n = true;
    }
    let i18n_placeholder = match &content.i18n {
        None => None,
        Some(i18n::I18nMeta::Node(n)) => match &**n {
            i18n::Node::TagPlaceholder(tp) => Some(tp.clone()),
            other => panic!("Unhandled i18n metadata type for element: {other:?}"),
        },
        Some(other) => {
            panic!("Unhandled i18n metadata type for element: {other:?}");
        }
    };

    let has_non_empty_fallback = content.children.iter().any(|child| match child {
        t::Node::Comment(_) => false,
        t::Node::Text(txt) => !txt.value.trim().is_empty(),
        _ => true,
    });

    let fallback_view_xref = if has_non_empty_fallback {
        let fb_xref = job.allocate_view(view_xref);
        ingest_nodes(job, fb_xref, &content.children);
        Some(fb_xref)
    } else {
        None
    };

    let id = job.allocate_xref_id();
    let op = ir::create_projection_op(
        id,
        content.selector.clone(),
        i18n_placeholder,
        fallback_view_xref,
        content.source_span.clone(),
    );

    let dom_schema = DomElementSchemaRegistry::new();
    for attr in &content.attributes {
        if attr.i18n.is_some() {
            job.features.has_i18n = true;
        }
        if attr.name.starts_with(ANIMATE_PREFIX) {
            job.features.has_animations = true;
        }
        if attr.name == "ngNonBindable" {
            job.features.has_non_bindable = true;
        }
    }
    let view = job.view_mut(view_xref).expect("view must exist");
    for attr in &content.attributes {
        let security_context = dom_schema.security_context(&content.name, &attr.name, true);
        view.update.push(ir::create_binding_op(
            op.xref,
            ir::BindingKind::Attribute,
            attr.name.clone(),
            o::literal(attr.value.as_str()),
            None,
            security_context,
            true,
            false,
            None,
            as_message(attr.i18n.as_ref()),
            attr.source_span.clone(),
        ));
    }
    view.create.push(op);
}

fn ingest_text(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    text: &t::Text,
    icu_placeholder: Option<String>,
) {
    let xref = job.allocate_xref_id();
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(ir::create_text_op(
            xref,
            text.value.clone(),
            icu_placeholder,
            Some(text.source_span.clone()),
        ));
}

fn ingest_bound_text(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    text: &t::BoundText,
    icu_placeholder: Option<String>,
) {
    let e::AST::Interpolation(interp) = &text.value.ast else {
        panic!(
            "AssertionError: expected Interpolation for BoundText node, got {:?}",
            std::mem::discriminant(&text.value.ast)
        );
    };

    if text.i18n.is_some() {
        job.features.has_i18n = true;
    }
    let i18n_placeholders: Vec<String> = match &text.i18n {
        None => Vec::new(),
        Some(i18n::I18nMeta::Node(n)) => match &**n {
            i18n::Node::Container(container) => container
                .children
                .iter()
                .filter_map(|node| match node {
                    i18n::Node::Placeholder(ph) => Some(ph.name.clone()),
                    _ => None,
                })
                .collect(),
            other => panic!("Unhandled i18n metadata type for text interpolation: {other:?}"),
        },
        Some(other) => {
            panic!("Unhandled i18n metadata type for text interpolation: {other:?}");
        }
    };

    assert!(
        i18n_placeholders.is_empty() || i18n_placeholders.len() == interp.expressions.len(),
        "Unexpected number of i18n placeholders ({}) for BoundText with {} expressions",
        i18n_placeholders.len(),
        interp.expressions.len()
    );

    let text_xref = job.allocate_xref_id();
    let converted_exprs: Vec<o::Expression> = interp
        .expressions
        .iter()
        .map(|expr| convert_ast(expr, job, None))
        .collect();

    let view = job.view_mut(view_xref).expect("view must exist");
    view.create.push(ir::create_text_op(
        text_xref,
        String::new(),
        icu_placeholder,
        Some(text.source_span.clone()),
    ));
    view.update.push(ir::create_interpolate_text_op(
        text_xref,
        ir::Interpolation::new(interp.strings.clone(), converted_exprs, i18n_placeholders),
        text.source_span.clone(),
    ));
}

fn ingest_if_block(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    if_block: &t::IfBlock,
) {
    let mut first_xref: Option<ir::XrefId> = None;
    let mut conditions: Vec<ir::ConditionalCaseExpr> = Vec::new();

    for (i, if_case) in if_block.branches.iter().enumerate() {
        let c_view_xref = job.allocate_view(view_xref);
        let tag_name =
            ingest_control_flow_insertion_point(job, view_xref, c_view_xref, &if_case.children);

        if let Some(alias) = &if_case.expression_alias {
            job.view_mut(c_view_xref)
                .expect("branch view must exist")
                .context_variables
                .insert(
                    alias.name.clone(),
                    ContextVariableValue::Property(ir::CTX_REF.to_string()),
                );
        }

        if if_case.i18n.is_some() {
            job.features.has_i18n = true;
        }
        let if_case_i18n_meta = match &if_case.i18n {
            None => None,
            Some(i18n::I18nMeta::Node(n)) => match &**n {
                i18n::Node::BlockPlaceholder(bp) => Some(ir::TemplateI18nPlaceholder::Block(bp.clone())),
                other => panic!("Unhandled i18n metadata type for if block: {other:?}"),
            },
            Some(other) => {
                panic!("Unhandled i18n metadata type for if block: {other:?}");
            }
        };

        let (op_xref, op_handle) = if i == 0 {
            let op = ir::create_conditional_create_op(
                c_view_xref,
                ir::TemplateKind::Block,
                tag_name,
                "Conditional",
                ir::Namespace::HTML,
                if_case_i18n_meta,
                if_case.start_source_span.clone(),
                if_case.source_span.clone(),
            );
            let res = (op.xref, op.handle.clone());
            job.view_mut(view_xref)
                .expect("view must exist")
                .create
                .push(op);
            res
        } else {
            let op = ir::create_conditional_branch_create_op(
                c_view_xref,
                ir::TemplateKind::Block,
                tag_name,
                "Conditional",
                ir::Namespace::HTML,
                if_case_i18n_meta,
                if_case.start_source_span.clone(),
                if_case.source_span.clone(),
            );
            let res = (op.xref, op.handle.clone());
            job.view_mut(view_xref)
                .expect("view must exist")
                .create
                .push(op);
            res
        };

        if first_xref.is_none() {
            first_xref = Some(c_view_xref);
        }

        let case_expr = if_case
            .expression
            .as_ref()
            .map(|expr| convert_ast(&expr.ast, job, None));
        conditions.push(ir::ConditionalCaseExpr::new(
            case_expr,
            op_xref,
            op_handle,
            if_case.expression_alias.clone(),
        ));

        ingest_nodes(job, c_view_xref, &if_case.children);
    }

    if let Some(first) = first_xref {
        job.view_mut(view_xref)
            .expect("view must exist")
            .update
            .push(ir::create_conditional_op(
                first,
                None,
                conditions,
                if_block.source_span.clone(),
            ));
    }
}

fn ingest_boundary_block(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    boundary_block: &t::BoundaryBlock,
) {
    job.features.has_boundary = true;
    let primary_view_xref = job.allocate_view(view_xref);
    let primary_tag_name = ingest_control_flow_insertion_point(
        job,
        view_xref,
        primary_view_xref,
        &boundary_block.children,
    );

    let boundary_xref = job.allocate_xref_id();
    let create_op = ir::create_boundary_create_op(
        boundary_xref,
        ir::TemplateKind::Block,
        primary_tag_name.clone(),
        "Boundary",
        ir::Namespace::HTML,
        None,
        boundary_block.start_source_span.clone(),
        boundary_block.source_span.clone(),
    );
    let create_op_handle = create_op.handle.clone();
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(create_op);

    let primary_create_op = ir::create_conditional_branch_create_op(
        primary_view_xref,
        ir::TemplateKind::Block,
        primary_tag_name,
        "Primary",
        ir::Namespace::HTML,
        None,
        boundary_block.start_source_span.clone(),
        boundary_block.source_span.clone(),
    );
    let primary_xref = primary_create_op.xref;
    let primary_handle = primary_create_op.handle.clone();
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(primary_create_op);

    let mut conditions: Vec<ir::ConditionalCaseExpr> = Vec::new();

    for error_block in &boundary_block.error_blocks {
        let error_view_xref = job.allocate_view(view_xref);
        let branch_create_op = ir::create_boundary_error_create_op(
            error_view_xref,
            ir::TemplateKind::Block,
            "Error",
            None,
            error_block.start_source_span.clone(),
            error_block.source_span.clone(),
            boundary_xref,
            error_block.context_variables.clone(),
        );
        let branch_xref = branch_create_op.xref;
        let branch_handle = branch_create_op.handle.clone();
        job.view_mut(view_xref)
            .expect("view must exist")
            .create
            .push(branch_create_op);

        let case_expr = error_block
            .expression
            .as_ref()
            .map(|expr| convert_ast(expr, job, None));
        let error_var = error_block
            .context_variables
            .iter()
            .find(|v| v.value == "$error")
            .cloned();

        conditions.push(ir::ConditionalCaseExpr::new(
            case_expr,
            branch_xref,
            branch_handle,
            error_var,
        ));

        {
            let error_view = job.view_mut(error_view_xref).expect("error view must exist");
            for variable in &error_block.context_variables {
                let alias_expr = ir::ContextExpr::new(error_view_xref)
                    .into_expr()
                    .prop(&variable.value);
                error_view
                    .aliases
                    .push(ir::AliasVariable::new(&variable.name, alias_expr));
            }
        }

        ingest_nodes(job, error_view_xref, &error_block.children);
    }

    let primary_case_expr =
        ir::ConditionalCaseExpr::new(None, primary_xref, primary_handle, None);
    ingest_nodes(job, primary_view_xref, &boundary_block.children);

    job.view_mut(view_xref)
        .expect("view must exist")
        .update
        .push(ir::create_boundary_op(
            boundary_xref,
            create_op_handle,
            primary_xref,
            primary_case_expr,
            conditions,
            boundary_block.source_span.clone(),
        ));
}

fn ingest_switch_block(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    switch_block: &t::SwitchBlock,
) {
    if switch_block.groups.is_empty() {
        return;
    }

    let mut first_xref: Option<ir::XrefId> = None;
    let mut conditions: Vec<ir::ConditionalCaseExpr> = Vec::new();

    for (i, switch_case_group) in switch_block.groups.iter().enumerate() {
        let c_view_xref = job.allocate_view(view_xref);
        let tag_name = ingest_control_flow_insertion_point(
            job,
            view_xref,
            c_view_xref,
            &switch_case_group.children,
        );
        if switch_case_group.i18n.is_some() {
            job.features.has_i18n = true;
        }
        let switch_case_i18n_meta = match &switch_case_group.i18n {
            None => None,
            Some(i18n::I18nMeta::Node(n)) => match &**n {
                i18n::Node::BlockPlaceholder(bp) => Some(ir::TemplateI18nPlaceholder::Block(bp.clone())),
                other => panic!("Unhandled i18n metadata type for switch block: {other:?}"),
            },
            Some(other) => {
                panic!("Unhandled i18n metadata type for switch block: {other:?}");
            }
        };

        let (op_xref, op_handle) = if i == 0 {
            let op = ir::create_conditional_create_op(
                c_view_xref,
                ir::TemplateKind::Block,
                tag_name,
                "Case",
                ir::Namespace::HTML,
                switch_case_i18n_meta,
                switch_case_group.start_source_span.clone(),
                switch_case_group.source_span.clone(),
            );
            let res = (op.xref, op.handle.clone());
            job.view_mut(view_xref)
                .expect("view must exist")
                .create
                .push(op);
            res
        } else {
            let op = ir::create_conditional_branch_create_op(
                c_view_xref,
                ir::TemplateKind::Block,
                tag_name,
                "Case",
                ir::Namespace::HTML,
                switch_case_i18n_meta,
                switch_case_group.start_source_span.clone(),
                switch_case_group.source_span.clone(),
            );
            let res = (op.xref, op.handle.clone());
            job.view_mut(view_xref)
                .expect("view must exist")
                .create
                .push(op);
            res
        };

        if first_xref.is_none() {
            first_xref = Some(c_view_xref);
        }

        for switch_case in &switch_case_group.cases {
            let case_expr = switch_case.expression.as_ref().map(|expr| {
                convert_ast(
                    &expr.ast,
                    job,
                    Some(&switch_block.start_source_span),
                )
            });
            conditions.push(ir::ConditionalCaseExpr::new(
                case_expr,
                op_xref,
                op_handle.clone(),
                None,
            ));
        }

        ingest_nodes(job, c_view_xref, &switch_case_group.children);
    }

    let switch_test = convert_ast(&switch_block.expression.ast, job, None);
    job.view_mut(view_xref)
        .expect("view must exist")
        .update
        .push(ir::create_conditional_op(
            first_xref.expect("non-empty switch must have first_xref"),
            Some(switch_test),
            conditions,
            switch_block.source_span.clone(),
        ));
}

fn ingest_defer_view(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    suffix: &str,
    i18n_meta: Option<&i18n::I18nMeta>,
    children: Option<&[t::Node]>,
    source_span: Option<&ParseSourceSpan>,
) -> Option<(ir::XrefId, ir::SlotHandle)> {
    if i18n_meta.is_some() {
        job.features.has_i18n = true;
    }
    let i18n_block = match i18n_meta {
        None => None,
        Some(i18n::I18nMeta::Node(n)) => match &**n {
            i18n::Node::BlockPlaceholder(bp) => Some(ir::TemplateI18nPlaceholder::Block(bp.clone())),
            _ => panic!("Unhandled i18n metadata type for defer block"),
        },
        Some(_) => panic!("Unhandled i18n metadata type for defer block"),
    };

    let children = children?;
    let span = source_span.expect("source_span must be present when children are present");
    let secondary_view_xref = job.allocate_view(view_xref);
    ingest_nodes(job, secondary_view_xref, children);
    let template_op = ir::create_template_op(
        secondary_view_xref,
        ir::TemplateKind::Block,
        None,
        format!("Defer{suffix}"),
        ir::Namespace::HTML,
        i18n_block,
        span.clone(),
        span.clone(),
    );
    let res = (template_op.xref, template_op.handle.clone());
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(template_op);
    Some(res)
}

fn ingest_defer_block(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    defer_block: &t::DeferredBlock,
) {
    job.features.has_defer = true;
    let own_resolver_fn = match &job.defer_meta {
        R3ComponentDeferMetadata::PerBlock { blocks } => {
            let found = blocks
                .iter()
                .find(|(blk, _)| blk == defer_block)
                .expect("AssertionError: unable to find a dependency function for this deferred block");
            found.1.clone()
        }
        R3ComponentDeferMetadata::PerComponent { .. } => None,
    };

    let (main_xref, main_handle) = ingest_defer_view(
        job,
        view_xref,
        "",
        defer_block.i18n.as_ref(),
        Some(&defer_block.children),
        Some(&defer_block.source_span),
    )
    .expect("main defer view must be created");

    let loading = ingest_defer_view(
        job,
        view_xref,
        "Loading",
        defer_block.loading.as_ref().and_then(|l| l.i18n.as_ref()),
        defer_block.loading.as_ref().map(|l| l.children.as_slice()),
        defer_block.loading.as_ref().map(|l| &l.source_span),
    );
    let placeholder = ingest_defer_view(
        job,
        view_xref,
        "Placeholder",
        defer_block
            .placeholder
            .as_ref()
            .and_then(|p| p.i18n.as_ref()),
        defer_block
            .placeholder
            .as_ref()
            .map(|p| p.children.as_slice()),
        defer_block.placeholder.as_ref().map(|p| &p.source_span),
    );
    let error = ingest_defer_view(
        job,
        view_xref,
        "Error",
        defer_block.error.as_ref().and_then(|e| e.i18n.as_ref()),
        defer_block.error.as_ref().map(|e| e.children.as_slice()),
        defer_block.error.as_ref().map(|e| &e.source_span),
    );

    let defer_xref = job.allocate_xref_id();
    let all_deps_fn = job
        .all_deferrable_deps_fn
        .as_ref()
        .map(|v| o::Expression::ReadVar(v.clone()));
    let mut defer_op = ir::create_defer_op(
        defer_xref,
        main_xref,
        main_handle,
        own_resolver_fn,
        all_deps_fn,
        defer_block.source_span.clone(),
    );
    defer_op.placeholder_view = placeholder.as_ref().map(|(x, _)| *x);
    defer_op.placeholder_slot = placeholder.map(|(_, h)| h);
    defer_op.loading_view = loading.as_ref().map(|(x, _)| *x);
    defer_op.loading_slot = loading.map(|(_, h)| h);
    defer_op.error_view = error.as_ref().map(|(x, _)| *x);
    defer_op.error_slot = error.map(|(_, h)| h);
    defer_op.placeholder_minimum_time = defer_block
        .placeholder
        .as_ref()
        .and_then(|p| p.minimum_time);
    defer_op.loading_minimum_time = defer_block.loading.as_ref().and_then(|l| l.minimum_time);
    defer_op.loading_after_time = defer_block.loading.as_ref().and_then(|l| l.after_time);
    defer_op.flags = calc_defer_block_flags(defer_block);
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(defer_op);

    let mut defer_on_ops: Vec<ir::DeferOnOp> = Vec::new();
    let mut defer_when_ops: Vec<ir::DeferWhenOp> = Vec::new();

    ingest_defer_triggers(
        ir::DeferOpModifierKind::Hydrate,
        &defer_block.hydrate_triggers,
        &mut defer_on_ops,
        &mut defer_when_ops,
        job,
        defer_xref,
    );
    ingest_defer_triggers(
        ir::DeferOpModifierKind::None,
        &defer_block.triggers,
        &mut defer_on_ops,
        &mut defer_when_ops,
        job,
        defer_xref,
    );
    ingest_defer_triggers(
        ir::DeferOpModifierKind::Prefetch,
        &defer_block.prefetch_triggers,
        &mut defer_on_ops,
        &mut defer_when_ops,
        job,
        defer_xref,
    );

    let has_concrete_trigger = defer_on_ops
        .iter()
        .any(|op| op.modifier == ir::DeferOpModifierKind::None)
        || defer_when_ops
            .iter()
            .any(|op| op.modifier == ir::DeferOpModifierKind::None);

    if !has_concrete_trigger {
        defer_on_ops.push(ir::create_defer_on_op(
            defer_xref,
            ir::DeferTrigger::Idle { timeout: None },
            ir::DeferOpModifierKind::None,
            None,
        ));
    }

    let view = job.view_mut(view_xref).expect("view must exist");
    view.create.push_all(defer_on_ops);
    view.update.push_all(defer_when_ops);
}

fn calc_defer_block_flags(defer_block: &t::DeferredBlock) -> Option<ir::TDeferDetailsFlags> {
    if !defer_block.hydrate_triggers.is_empty() {
        Some(ir::TDeferDetailsFlags::HasHydrateTriggers)
    } else {
        None
    }
}

fn ingest_defer_triggers(
    modifier: ir::DeferOpModifierKind,
    triggers: &t::DeferredBlockTriggers,
    on_ops: &mut Vec<ir::DeferOnOp>,
    when_ops: &mut Vec<ir::DeferWhenOp>,
    job: &mut ComponentCompilationJob<'_>,
    defer_xref: ir::XrefId,
) {
    if let Some(idle) = &triggers.idle {
        on_ops.push(ir::create_defer_on_op(
            defer_xref,
            ir::DeferTrigger::Idle {
                timeout: idle.timeout,
            },
            modifier,
            Some(idle.source_span.clone()),
        ));
    }
    if let Some(immediate) = &triggers.immediate {
        on_ops.push(ir::create_defer_on_op(
            defer_xref,
            ir::DeferTrigger::Immediate,
            modifier,
            Some(immediate.source_span.clone()),
        ));
    }
    if let Some(timer) = &triggers.timer {
        on_ops.push(ir::create_defer_on_op(
            defer_xref,
            ir::DeferTrigger::Timer { delay: timer.delay },
            modifier,
            Some(timer.source_span.clone()),
        ));
    }
    if let Some(hover) = &triggers.hover {
        on_ops.push(ir::create_defer_on_op(
            defer_xref,
            ir::DeferTrigger::Hover {
                target: ir::DeferTriggerTarget::from_reference(hover.reference.clone()),
            },
            modifier,
            Some(hover.source_span.clone()),
        ));
    }
    if let Some(interaction) = &triggers.interaction {
        on_ops.push(ir::create_defer_on_op(
            defer_xref,
            ir::DeferTrigger::Interaction {
                target: ir::DeferTriggerTarget::from_reference(interaction.reference.clone()),
            },
            modifier,
            Some(interaction.source_span.clone()),
        ));
    }
    if let Some(viewport) = &triggers.viewport {
        let options = viewport.options.as_ref().map(|opts| {
            convert_ast(
                &e::AST::LiteralMap(opts.clone()),
                job,
                Some(&viewport.source_span),
            )
        });
        on_ops.push(ir::create_defer_on_op(
            defer_xref,
            ir::DeferTrigger::Viewport {
                target: ir::DeferTriggerTarget::from_reference(viewport.reference.clone()),
                options,
            },
            modifier,
            Some(viewport.source_span.clone()),
        ));
    }
    if let Some(never) = &triggers.never {
        on_ops.push(ir::create_defer_on_op(
            defer_xref,
            ir::DeferTrigger::Never,
            modifier,
            Some(never.source_span.clone()),
        ));
    }
    if let Some(when_trigger) = &triggers.when {
        assert!(
            !matches!(when_trigger.value.ast, e::AST::Interpolation(_)),
            "Unexpected interpolation in defer block when trigger"
        );
        let expr = convert_ast(
            &when_trigger.value.ast,
            job,
            Some(&when_trigger.source_span),
        );
        when_ops.push(ir::create_defer_when_op(
            defer_xref,
            expr,
            modifier,
            when_trigger.source_span.clone(),
        ));
    }
}

fn ingest_icu(job: &mut ComponentCompilationJob<'_>, view_xref: ir::XrefId, icu: &t::Icu) {
    job.features.has_i18n = true;
    let Some(msg) = is_single_i18n_icu(icu.i18n.as_ref()).cloned() else {
        panic!("Unhandled i18n metadata type for ICU: {:?}", icu.i18n);
    };

    let xref = job.allocate_xref_id();
    let ph_name = icu_from_i18n_message(&msg).unwrap_or_default().to_owned();
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(ir::create_icu_start_op(xref, msg, ph_name, None));

    let mut merged: IndexMap<String, t::IcuPlaceholderValue> = IndexMap::new();
    for (k, bt) in &icu.vars {
        merged.insert(k.clone(), t::IcuPlaceholderValue::BoundText(bt.clone()));
    }
    for (k, val) in &icu.placeholders {
        merged.insert(k.clone(), val.clone());
    }

    for (placeholder, text_val) in merged {
        match text_val {
            t::IcuPlaceholderValue::BoundText(bt) => {
                ingest_bound_text(job, view_xref, &bt, Some(placeholder));
            }
            t::IcuPlaceholderValue::Text(txt) => {
                ingest_text(job, view_xref, &txt, Some(placeholder));
            }
        }
    }

    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(ir::create_icu_end_op(xref));
}

fn ingest_for_block(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    for_block: &t::ForLoopBlock,
) {
    let repeater_view_xref = job.allocate_view(view_xref);

    let index_name = format!("ɵ$index_{repeater_view_xref}");
    let count_name = format!("ɵ$count_{repeater_view_xref}");
    let mut index_var_names: IndexSet<String> = IndexSet::new();

    {
        let repeater_view = job
            .view_mut(repeater_view_xref)
            .expect("repeater view must exist");
        repeater_view.context_variables.insert(
            for_block.item.name.clone(),
            ContextVariableValue::Property(for_block.item.value.clone()),
        );

        for variable in &for_block.context_variables {
            if variable.value == "$index" {
                index_var_names.insert(variable.name.clone());
            }
            if variable.name == "$index" {
                repeater_view.context_variables.insert(
                    "$index".to_string(),
                    ContextVariableValue::Property(variable.value.clone()),
                );
                repeater_view.context_variables.insert(
                    index_name.clone(),
                    ContextVariableValue::Property(variable.value.clone()),
                );
            } else if variable.name == "$count" {
                repeater_view.context_variables.insert(
                    "$count".to_string(),
                    ContextVariableValue::Property(variable.value.clone()),
                );
                repeater_view.context_variables.insert(
                    count_name.clone(),
                    ContextVariableValue::Property(variable.value.clone()),
                );
            } else {
                let computed =
                    get_computed_for_loop_variable_expression(variable, &index_name, &count_name);
                repeater_view
                    .aliases
                    .push(ir::AliasVariable::new(variable.name.clone(), computed));
            }
        }
    }

    let track = match &for_block.track_by {
        None => o::variable("$index"),
        Some(track_by) => {
            let track_span = convert_source_span(track_by.span, Some(&for_block.source_span));
            convert_ast(&track_by.ast, job, track_span.as_ref())
        }
    };

    ingest_nodes(job, repeater_view_xref, &for_block.children);

    let (empty_view_xref, empty_tag_name) = if let Some(empty_block) = &for_block.empty {
        let ev_xref = job.allocate_view(view_xref);
        ingest_nodes(job, ev_xref, &empty_block.children);
        let e_tag =
            ingest_control_flow_insertion_point(job, view_xref, ev_xref, &empty_block.children);
        (Some(ev_xref), e_tag)
    } else {
        (None, None)
    };

    let var_names = ir::RepeaterVarNames {
        dollar_index: index_var_names,
        dollar_implicit: for_block.item.name.clone(),
    };

    if for_block.i18n.is_some()
        || for_block.empty.as_ref().is_some_and(|e| e.i18n.is_some())
    {
        job.features.has_i18n = true;
    }
    let i18n_placeholder = match &for_block.i18n {
        None => None,
        Some(i18n::I18nMeta::Node(n)) => match &**n {
            i18n::Node::BlockPlaceholder(bp) => Some(bp.clone()),
            _ => panic!("AssertionError: Unhandled i18n metadata type or @for"),
        },
        Some(_) => panic!("AssertionError: Unhandled i18n metadata type or @for"),
    };
    let empty_i18n_placeholder = match for_block.empty.as_ref().and_then(|e| e.i18n.as_ref()) {
        None => None,
        Some(i18n::I18nMeta::Node(n)) => match &**n {
            i18n::Node::BlockPlaceholder(bp) => Some(bp.clone()),
            _ => panic!("AssertionError: Unhandled i18n metadata type or @empty"),
        },
        Some(_) => panic!("AssertionError: Unhandled i18n metadata type or @empty"),
    };

    let tag_name = ingest_control_flow_insertion_point(
        job,
        view_xref,
        repeater_view_xref,
        &for_block.children,
    );
    let repeater_create = ir::create_repeater_create_op(
        repeater_view_xref,
        empty_view_xref,
        tag_name,
        track,
        var_names,
        empty_tag_name,
        i18n_placeholder,
        empty_i18n_placeholder,
        for_block.start_source_span.clone(),
        for_block.source_span.clone(),
    );
    let rep_xref = repeater_create.xref;
    let rep_handle = repeater_create.handle.clone();
    job.view_mut(view_xref)
        .expect("view must exist")
        .create
        .push(repeater_create);

    let expr_span = convert_source_span(for_block.expression.span, Some(&for_block.source_span));
    let collection_expr = convert_ast(&for_block.expression.ast, job, expr_span.as_ref());
    let repeater_op =
        ir::create_repeater_op(rep_xref, rep_handle, collection_expr, for_block.source_span.clone());
    job.view_mut(view_xref)
        .expect("view must exist")
        .update
        .push(repeater_op);
}

fn get_computed_for_loop_variable_expression(
    variable: &t::Variable,
    index_name: &str,
    count_name: &str,
) -> o::Expression {
    match variable.value.as_str() {
        "$index" => ir::LexicalReadExpr::new(index_name).into_expr(),
        "$count" => ir::LexicalReadExpr::new(count_name).into_expr(),
        "$first" => ir::LexicalReadExpr::new(index_name)
            .into_expr()
            .identical(o::literal(0)),
        "$last" => ir::LexicalReadExpr::new(index_name).into_expr().identical(
            ir::LexicalReadExpr::new(count_name)
                .into_expr()
                .minus(o::literal(1)),
        ),
        "$even" => ir::LexicalReadExpr::new(index_name)
            .into_expr()
            .modulo(o::literal(2))
            .identical(o::literal(0)),
        "$odd" => ir::LexicalReadExpr::new(index_name)
            .into_expr()
            .modulo(o::literal(2))
            .not_identical(o::literal(0)),
        other => panic!("AssertionError: unknown @for loop variable {other}"),
    }
}

fn ingest_let_declaration(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    node: &t::LetDeclaration,
) {
    job.features.has_let = true;
    let target = job.allocate_xref_id();
    let value_expr = convert_ast(&node.value.ast, job, Some(&node.value_span));
    let view = job.view_mut(view_xref).expect("view must exist");
    view.create.push(ir::create_declare_let_op(
        target,
        node.name.clone(),
        node.source_span.clone(),
    ));
    view.update.push(ir::create_store_let_op(
        target,
        node.name.clone(),
        value_expr,
        node.source_span.clone(),
    ));
}

// ============================================================================
// Expression AST Conversion
// ============================================================================

fn convert_ast(
    ast: &e::AST,
    job: &mut dyn CompilationJob,
    base_source_span: Option<&ParseSourceSpan>,
) -> o::Expression {
    match ast {
        e::AST::PropertyRead(prop) => {
            if matches!(*prop.receiver, e::AST::ImplicitReceiver(_)) {
                if prop.name == "$any" {
                    job.features_mut().has_any_cast = true;
                } else if prop.name == "$safeNavigationMigration" {
                    let f = job.features_mut();
                    f.has_safe_nav_migration = true;
                    f.has_safe_reads = true;
                }
                ir::LexicalReadExpr::new(prop.name.clone()).into_expr()
            } else {
                o::Expression::ReadProp(o::ReadPropExpr::new(
                    convert_ast(&prop.receiver, job, base_source_span),
                    prop.name.clone(),
                    None,
                    convert_source_span(prop.span, base_source_span),
                ))
            }
        }
        e::AST::Call(call) => {
            if matches!(*call.receiver, e::AST::ImplicitReceiver(_)) {
                panic!("Unexpected ImplicitReceiver");
            }
            let fn_expr = convert_ast(&call.receiver, job, base_source_span);
            let args = call
                .args
                .iter()
                .map(|arg| convert_ast(arg, job, base_source_span))
                .collect();
            o::Expression::InvokeFunction(o::InvokeFunctionExpr::new(
                fn_expr,
                args,
                None,
                convert_source_span(call.span, base_source_span),
                false,
            ))
        }
        e::AST::LiteralPrimitive(prim) => {
            let lit_val = match &prim.value {
                e::LiteralPrimitiveValue::String(s) => o::LiteralValue::String(s.clone()),
                e::LiteralPrimitiveValue::Number(n) => o::LiteralValue::Number(*n),
                e::LiteralPrimitiveValue::Boolean(b) => o::LiteralValue::Bool(*b),
                e::LiteralPrimitiveValue::Null => o::LiteralValue::Null,
                e::LiteralPrimitiveValue::Undefined => o::LiteralValue::Undefined,
            };
            o::literal_with_type(lit_val, None, convert_source_span(prim.span, base_source_span))
        }
        e::AST::Unary(unary) => {
            let op = unary_operator_for_str(&unary.operator).unwrap_or_else(|| {
                panic!("AssertionError: unknown unary operator {}", unary.operator)
            });
            o::Expression::UnaryOperator(o::UnaryOperatorExpr::new(
                op,
                convert_ast(&unary.expr, job, base_source_span),
                None,
                convert_source_span(unary.span, base_source_span),
                true,
                Vec::new(),
                unary.is_prefix,
            ))
        }
        e::AST::Binary(bin) => {
            let op = binary_operator_for_str(&bin.operation).unwrap_or_else(|| {
                panic!("AssertionError: unknown binary operator {}", bin.operation)
            });
            o::Expression::BinaryOperator(o::BinaryOperatorExpr::new(
                op,
                convert_ast(&bin.left, job, base_source_span),
                convert_ast(&bin.right, job, base_source_span),
                None,
                convert_source_span(bin.span, base_source_span),
                Vec::new(),
            ))
        }
        e::AST::ThisReceiver(_) => ir::ContextExpr::new(job.root_xref()).into_expr(),
        e::AST::KeyedRead(keyed) => o::Expression::ReadKey(o::ReadKeyExpr::new(
            convert_ast(&keyed.receiver, job, base_source_span),
            convert_ast(&keyed.key, job, base_source_span),
            None,
            convert_source_span(keyed.span, base_source_span),
        )),
        e::AST::Chain(_) => {
            panic!("AssertionError: Chain in unknown context");
        }
        e::AST::LiteralMap(map) => {
            let entries = map
                .keys
                .iter()
                .zip(map.values.iter())
                .map(|(key, val)| {
                    let value = convert_ast(val, job, base_source_span);
                    match key {
                        e::LiteralMapKey::Spread(_) => o::LiteralMapEntry::spread(value),
                        e::LiteralMapKey::Property(prop_key) => o::LiteralMapEntry::property(
                            prop_key.key.clone(),
                            value,
                            prop_key.quoted,
                        ),
                    }
                })
                .collect();
            o::Expression::LiteralMap(o::LiteralMapExpr::new(
                entries,
                None,
                convert_source_span(map.span, base_source_span),
            ))
        }
        e::AST::LiteralArray(arr) => {
            let entries = arr
                .expressions
                .iter()
                .map(|expr| convert_ast(expr, job, base_source_span))
                .collect();
            o::Expression::LiteralArray(o::LiteralArrayExpr::new(entries, None, None))
        }
        e::AST::Conditional(cond) => o::Expression::Conditional(o::ConditionalExpr::new(
            convert_ast(&cond.condition, job, base_source_span),
            convert_ast(&cond.true_exp, job, base_source_span),
            Some(convert_ast(&cond.false_exp, job, base_source_span)),
            None,
            convert_source_span(cond.span, base_source_span),
        )),
        e::AST::NonNullAssert(nna) => convert_ast(&nna.expression, job, base_source_span),
        e::AST::BindingPipe(pipe) => {
            {
                let f = job.features_mut();
                f.has_pipes = true;
                if pipe.args.len() + 1 > 4 {
                    f.has_variadic_pipes = true;
                }
            }
            let pipe_xref = job.allocate_xref_id();
            let mut pipe_args = Vec::with_capacity(pipe.args.len() + 1);
            pipe_args.push(convert_ast(&pipe.exp, job, base_source_span));
            for arg in &pipe.args {
                pipe_args.push(convert_ast(arg, job, base_source_span));
            }
            ir::PipeBindingExpr::new(
                pipe_xref,
                ir::SlotHandle::new(),
                pipe.name.clone(),
                pipe_args,
            )
            .into_expr()
        }
        e::AST::SafeKeyedRead(skr) => {
            job.features_mut().has_safe_reads = true;
            ir::SafeKeyedReadExpr::new(
                convert_ast(&skr.receiver, job, base_source_span),
                convert_ast(&skr.key, job, base_source_span),
                convert_source_span(skr.span, base_source_span),
            )
            .into_expr()
        }
        e::AST::SafePropertyRead(spr) => {
            job.features_mut().has_safe_reads = true;
            ir::SafePropertyReadExpr::new(
                convert_ast(&spr.receiver, job, base_source_span),
                spr.name.clone(),
            )
            .into_expr()
        }
        e::AST::SafeCall(sc) => {
            job.features_mut().has_safe_reads = true;
            let fn_expr = convert_ast(&sc.receiver, job, base_source_span);
            let args = sc
                .args
                .iter()
                .map(|a| convert_ast(a, job, base_source_span))
                .collect();
            o::Expression::InvokeFunction(o::InvokeFunctionExpr {
                fn_expr: Box::new(fn_expr),
                args,
                r#type: None,
                source_span: convert_source_span(sc.span, base_source_span),
                pure: false,
                leading_comments: Vec::new(),
                is_optional: true,
            })
        }
        e::AST::EmptyExpr(empty) => {
            ir::EmptyExpr::new(convert_source_span(empty.span, base_source_span)).into_expr()
        }
        e::AST::PrefixNot(not) => o::Expression::Not(o::NotExpr::new(
            convert_ast(&not.expression, job, base_source_span),
            convert_source_span(not.span, base_source_span),
        )),
        e::AST::TypeofExpression(to) => {
            o::typeof_expr(convert_ast(&to.expression, job, base_source_span))
        }
        e::AST::VoidExpression(ve) => {
            let mut v = o::VoidExpr::new(convert_ast(&ve.expression, job, base_source_span));
            v.source_span = convert_source_span(ve.span, base_source_span);
            o::Expression::Void(v)
        }
        e::AST::TemplateLiteral(tpl) => {
            o::Expression::TemplateLiteral(convert_template_literal(tpl, job, base_source_span))
        }
        e::AST::TaggedTemplateLiteral(tagged) => {
            o::Expression::TaggedTemplateLiteral(o::TaggedTemplateLiteralExpr::new(
                convert_ast(&tagged.tag, job, base_source_span),
                convert_template_literal(&tagged.template, job, base_source_span),
                None,
                convert_source_span(tagged.span, base_source_span),
            ))
        }
        e::AST::ParenthesizedExpression(paren) => {
            let mut p =
                o::ParenthesizedExpr::new(convert_ast(&paren.expression, job, base_source_span));
            p.source_span = convert_source_span(paren.span, base_source_span);
            o::Expression::Parenthesized(p)
        }
        e::AST::RegularExpressionLiteral(re) => {
            job.features_mut().has_regex = true;
            o::Expression::RegularExpressionLiteral(o::RegularExpressionLiteralExpr::new(
                re.body.clone(),
                re.flags.clone(),
                base_source_span.cloned(),
            ))
        }
        e::AST::SpreadElement(spread) => o::Expression::SpreadElement(o::SpreadElementExpr::new(
            convert_ast(&spread.expression, job, base_source_span),
            None,
        )),
        e::AST::ArrowFunction(arrow) => {
            job.features_mut().has_arrow_fn = true;
            let params: Vec<o::FnParam> = arrow
                .parameters
                .iter()
                .map(|arg| o::FnParam::new(arg.name.clone(), Some(o::DYNAMIC_TYPE)))
                .collect();
            let body = convert_ast(&arrow.body, job, base_source_span);
            let arrow_expr =
                o::ArrowFunctionExpr::new(params, body, Some(o::DYNAMIC_TYPE), None);
            o::Expression::ArrowFunction(update_parameter_references(arrow_expr))
        }
        e::AST::ImplicitReceiver(_)
        | e::AST::Interpolation(_)
        | e::AST::TemplateLiteralElement(_) => {
            let url = base_source_span.map_or("", |s| s.start.file.url.as_str());
            panic!(
                "Unhandled expression type {:?} in file \"{}\"",
                std::mem::discriminant(ast),
                url
            );
        }
    }
}

fn convert_template_literal(
    ast: &e::TemplateLiteral,
    job: &mut dyn CompilationJob,
    base_source_span: Option<&ParseSourceSpan>,
) -> o::TemplateLiteralExpr {
    let elements = ast
        .elements
        .iter()
        .map(|el| {
            o::TemplateLiteralElementExpr::new(
                el.text.clone(),
                convert_source_span(el.span, base_source_span),
                None,
            )
        })
        .collect();
    let expressions = ast
        .expressions
        .iter()
        .map(|expr| convert_ast(expr, job, base_source_span))
        .collect();
    let mut tpl = o::TemplateLiteralExpr::new(elements, expressions);
    tpl.source_span = convert_source_span(ast.span, base_source_span);
    tpl
}

#[derive(Clone, Copy)]
enum AstOrString<'a> {
    Ast(&'a e::AST),
    Str(&'a str),
}

fn convert_ast_with_interpolation(
    job: &mut dyn CompilationJob,
    value: AstOrString<'_>,
    i18n_meta: Option<&i18n::Message>,
    source_span: Option<&ParseSourceSpan>,
) -> ir::BindingExpression {
    match value {
        AstOrString::Ast(e::AST::Interpolation(interp)) => {
            let exprs = interp
                .expressions
                .iter()
                .map(|expr| convert_ast(expr, job, source_span))
                .collect();
            let placeholders = i18n_meta
                .map_or_default(|m| m.placeholders.keys().cloned().collect());
            ir::BindingExpression::Interpolation(ir::Interpolation::new(
                interp.strings.clone(),
                exprs,
                placeholders,
            ))
        }
        AstOrString::Ast(ast) => {
            ir::BindingExpression::Expression(convert_ast(ast, job, source_span))
        }
        AstOrString::Str(s) => ir::BindingExpression::Expression(o::literal(s)),
    }
}

const fn binding_kind_from_type(binding_type: e::BindingType) -> ir::BindingKind {
    match binding_type {
        e::BindingType::Property => ir::BindingKind::Property,
        e::BindingType::TwoWay => ir::BindingKind::TwoWayProperty,
        e::BindingType::Attribute => ir::BindingKind::Attribute,
        e::BindingType::Class => ir::BindingKind::ClassName,
        e::BindingType::Style => ir::BindingKind::StyleProperty,
        e::BindingType::LegacyAnimation => ir::BindingKind::LegacyAnimation,
        e::BindingType::Animation => ir::BindingKind::Animation,
    }
}

fn is_plain_template(tmpl: &t::Template) -> bool {
    split_ns_name(tmpl.tag_name.as_deref().unwrap_or(""), true).1 == NG_TEMPLATE_TAG_NAME
}

fn as_message(i18n_meta: Option<&i18n::I18nMeta>) -> Option<i18n::Message> {
    match i18n_meta {
        None => None,
        Some(i18n::I18nMeta::Message(msg)) => Some((**msg).clone()),
        Some(other) => panic!("Expected i18n meta to be a Message, but got: {other:?}"),
    }
}

#[allow(clippy::large_enum_variant)]
enum IngestedBinding {
    Binding(ir::BindingOp),
    Extracted(ir::ExtractedAttributeOp),
}

fn ingest_element_bindings(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    op_xref: ir::XrefId,
    op_handle: &ir::SlotHandle,
    op_tag: Option<&str>,
    op_namespace: ir::Namespace,
    element: &t::Element,
) {
    let dom_schema = DomElementSchemaRegistry::new();
    let mut bindings: Vec<IngestedBinding> = Vec::new();
    let mut i18n_attribute_binding_names: HashSet<String> = HashSet::new();

    let mut has_any_i18n_binding = false;

    for attr in &element.attributes {
        if attr.name.starts_with(ANIMATE_PREFIX) {
            job.features.has_animations = true;
        }
        if attr.name == "ngNonBindable" {
            job.features.has_non_bindable = true;
        }
        let (ns, element_name) = split_ns_name(&element.name, true);
        let namespace = ns.or(match op_namespace {
            ir::Namespace::SVG => Some(SVG_NAMESPACE),
            ir::Namespace::Math => Some(MATH_ML_NAMESPACE),
            ir::Namespace::HTML => None,
        });
        let schema_el_name = match namespace {
            Some(ns_str) => format!(":{ns_str}:{element_name}"),
            None => element_name.to_string(),
        };
        let security_context = dom_schema.security_context(&schema_el_name, &attr.name, true);
        let i18n_msg = as_message(attr.i18n.as_ref());
        if i18n_msg.is_some() {
            job.features.has_i18n = true;
            has_any_i18n_binding = true;
        }
        let expr =
            convert_ast_with_interpolation(job, AstOrString::Str(&attr.value), i18n_msg.as_ref(), None);
        bindings.push(IngestedBinding::Binding(ir::create_binding_op(
            op_xref,
            ir::BindingKind::Attribute,
            attr.name.clone(),
            expr,
            None,
            security_context,
            true,
            false,
            None,
            i18n_msg,
            attr.source_span.clone(),
        )));
        if attr.i18n.is_some() {
            i18n_attribute_binding_names.insert(attr.name.clone());
        }
    }

    for input in &element.inputs {
        if matches!(
            input.r#type,
            e::BindingType::Animation | e::BindingType::LegacyAnimation
        ) || (input.r#type == e::BindingType::Attribute && input.name.starts_with(ANIMATE_PREFIX))
        {
            job.features.has_animations = true;
        }
        if input.r#type == e::BindingType::Attribute && input.name == "ngNonBindable" {
            job.features.has_non_bindable = true;
        }
        let _ = i18n_attribute_binding_names.contains(&input.name);
        let i18n_msg = as_message(input.i18n.as_ref());
        if i18n_msg.is_some() {
            job.features.has_i18n = true;
            has_any_i18n_binding = true;
        }
        let expr = convert_ast_with_interpolation(
            job,
            AstOrString::Ast(&input.value.ast),
            i18n_msg.as_ref(),
            None,
        );
        bindings.push(IngestedBinding::Binding(ir::create_binding_op(
            op_xref,
            binding_kind_from_type(input.r#type),
            input.name.clone(),
            expr,
            input.unit.clone(),
            input.security_context,
            false,
            false,
            None,
            i18n_msg,
            input.source_span.clone(),
        )));
    }

    {
        let view = job.view_mut(view_xref).expect("view must exist");
        for b in bindings {
            match b {
                IngestedBinding::Extracted(ext) => {
                    view.create.push(ext);
                }
                IngestedBinding::Binding(bind) => {
                    view.update.push(bind);
                }
            }
        }
    }

    for output in &element.outputs {
        assert!(!(output.r#type == e::ParsedEventType::LegacyAnimation && output.phase.is_none()), "Animation listener should have a phase");
        if matches!(
            output.r#type,
            e::ParsedEventType::Animation | e::ParsedEventType::LegacyAnimation
        ) {
            job.features.has_animations = true;
        }

        let listener_create_op: ir::CreateOp = match output.r#type {
            e::ParsedEventType::TwoWay => {
                let handler_ops =
                    make_two_way_listener_handler_ops(job, &output.handler.ast, &output.handler_span);
                ir::CreateOp::from(ir::create_two_way_listener_op(
                    op_xref,
                    op_handle.clone(),
                    output.name.clone(),
                    op_tag.map(str::to_string),
                    handler_ops,
                    output.source_span.clone(),
                ))
            }
            e::ParsedEventType::Animation => {
                let handler_ops =
                    make_listener_handler_ops(job, &output.handler.ast, &output.handler_span);
                let anim_kind = if output.name.ends_with("enter") {
                    ir::AnimationKind::Enter
                } else {
                    ir::AnimationKind::Leave
                };
                ir::CreateOp::from(ir::create_animation_listener_op(
                    op_xref,
                    op_handle.clone(),
                    output.name.clone(),
                    op_tag.map(str::to_string),
                    handler_ops,
                    anim_kind,
                    output.target.clone(),
                    false,
                    output.source_span.clone(),
                ))
            }
            _ => {
                let handler_ops =
                    make_listener_handler_ops(job, &output.handler.ast, &output.handler_span);
                ir::CreateOp::from(ir::create_listener_op(
                    op_xref,
                    op_handle.clone(),
                    output.name.clone(),
                    op_tag.map(str::to_string),
                    handler_ops,
                    output.phase.clone(),
                    output.target.clone(),
                    false,
                    output.source_span.clone(),
                ))
            }
        };

        job.view_mut(view_xref)
            .expect("view must exist")
            .create
            .push(listener_create_op);
    }

    // Mirrors Angular's `if (bindings.some((b) => b?.i18nMessage) !== null)` in `ingest.ts:1679`,
    // which unconditionally allocates an `I18nAttributesOp` XrefId (later pruned if unused by
    // `remove_unused_i18n_attributes_ops`), keeping downstream XrefIds 1:1 with Angular.
    let i18n_attrs_xref = job.allocate_xref_id();
    if has_any_i18n_binding {
        job.view_mut(view_xref)
            .expect("view must exist")
            .create
            .push(ir::create_i18n_attributes_op(
                i18n_attrs_xref,
                ir::SlotHandle::new(),
                op_xref,
            ));
    }
}

fn ingest_template_bindings(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    op_xref: ir::XrefId,
    op_handle: &ir::SlotHandle,
    op_tag: Option<&str>,
    template: &t::Template,
    template_kind: Option<ir::TemplateKind>,
) {
    let dom_schema = DomElementSchemaRegistry::new();
    let mut bindings: Vec<IngestedBinding> = Vec::new();

    for attr in &template.template_attrs {
        match attr {
            t::TemplateAttr::Text(txt_attr) => {
                let security_context =
                    dom_schema.security_context(NG_TEMPLATE_TAG_NAME, &txt_attr.name, true);
                if let Some(b) = create_template_binding(
                    job,
                    op_xref,
                    e::BindingType::Attribute,
                    &txt_attr.name,
                    AstOrString::Str(&txt_attr.value),
                    None,
                    security_context,
                    true,
                    template_kind,
                    as_message(txt_attr.i18n.as_ref()),
                    &txt_attr.source_span,
                ) {
                    bindings.push(b);
                }
            }
            t::TemplateAttr::Bound(bound_attr) => {
                if let Some(b) = create_template_binding(
                    job,
                    op_xref,
                    bound_attr.r#type,
                    &bound_attr.name,
                    AstOrString::Ast(&bound_attr.value.ast),
                    bound_attr.unit.clone(),
                    bound_attr.security_context,
                    true,
                    template_kind,
                    as_message(bound_attr.i18n.as_ref()),
                    &bound_attr.source_span,
                ) {
                    bindings.push(b);
                }
            }
        }
    }

    for attr in &template.attributes {
        let security_context = dom_schema.security_context(NG_TEMPLATE_TAG_NAME, &attr.name, true);
        if let Some(b) = create_template_binding(
            job,
            op_xref,
            e::BindingType::Attribute,
            &attr.name,
            AstOrString::Str(&attr.value),
            None,
            security_context,
            false,
            template_kind,
            as_message(attr.i18n.as_ref()),
            &attr.source_span,
        ) {
            bindings.push(b);
        }
    }

    for input in &template.inputs {
        if let Some(b) = create_template_binding(
            job,
            op_xref,
            input.r#type,
            &input.name,
            AstOrString::Ast(&input.value.ast),
            input.unit.clone(),
            input.security_context,
            false,
            template_kind,
            as_message(input.i18n.as_ref()),
            &input.source_span,
        ) {
            bindings.push(b);
        }
    }

    {
        let view = job.view_mut(view_xref).expect("view must exist");
        for b in bindings {
            match b {
                IngestedBinding::Extracted(ext) => {
                    view.create.push(ext);
                }
                IngestedBinding::Binding(bind) => {
                    view.update.push(bind);
                }
            }
        }
    }

    for output in &template.outputs {
        assert!(!(output.r#type == e::ParsedEventType::LegacyAnimation && output.phase.is_none()), "Animation listener should have a phase");
        if matches!(
            output.r#type,
            e::ParsedEventType::Animation | e::ParsedEventType::LegacyAnimation
        ) {
            job.features.has_animations = true;
        }

        if template_kind == Some(ir::TemplateKind::NgTemplate) {
            let create_op: ir::CreateOp = if output.r#type == e::ParsedEventType::TwoWay {
                let handler_ops =
                    make_two_way_listener_handler_ops(job, &output.handler.ast, &output.handler_span);
                ir::CreateOp::from(ir::create_two_way_listener_op(
                    op_xref,
                    op_handle.clone(),
                    output.name.clone(),
                    op_tag.map(str::to_string),
                    handler_ops,
                    output.source_span.clone(),
                ))
            } else {
                let handler_ops =
                    make_listener_handler_ops(job, &output.handler.ast, &output.handler_span);
                ir::CreateOp::from(ir::create_listener_op(
                    op_xref,
                    op_handle.clone(),
                    output.name.clone(),
                    op_tag.map(str::to_string),
                    handler_ops,
                    output.phase.clone(),
                    output.target.clone(),
                    false,
                    output.source_span.clone(),
                ))
            };
            job.view_mut(view_xref)
                .expect("view must exist")
                .create
                .push(create_op);
        }

        if template_kind == Some(ir::TemplateKind::Structural)
            && output.r#type != e::ParsedEventType::LegacyAnimation
        {
            let security_context =
                dom_schema.security_context(NG_TEMPLATE_TAG_NAME, &output.name, false);
            job.view_mut(view_xref)
                .expect("view must exist")
                .create
                .push(ir::create_extracted_attribute_op(
                    op_xref,
                    ir::BindingKind::Property,
                    None,
                    output.name.clone(),
                    None,
                    None,
                    None,
                    security_context,
                ));
        }
    }

    // Mirrors Angular's `if (bindings.some((b) => b?.i18nMessage) !== null)` in `ingest.ts:1833`.
    let i18n_attrs_xref = job.allocate_xref_id();
    if job.features.has_i18n {
        job.view_mut(view_xref)
            .expect("view must exist")
            .create
            .push(ir::create_i18n_attributes_op(
                i18n_attrs_xref,
                ir::SlotHandle::new(),
                op_xref,
            ));
    }
}

#[allow(clippy::too_many_arguments)]
fn create_template_binding(
    job: &mut ComponentCompilationJob<'_>,
    xref: ir::XrefId,
    binding_type: e::BindingType,
    name: &str,
    value: AstOrString<'_>,
    unit: Option<String>,
    security_context: SecurityContext,
    is_structural_template_attribute: bool,
    template_kind: Option<ir::TemplateKind>,
    i18n_message: Option<i18n::Message>,
    source_span: &ParseSourceSpan,
) -> Option<IngestedBinding> {
    if i18n_message.is_some() {
        job.features.has_i18n = true;
    }
    if matches!(
        binding_type,
        e::BindingType::Animation | e::BindingType::LegacyAnimation
    ) || (binding_type == e::BindingType::Attribute && name.starts_with(ANIMATE_PREFIX))
    {
        job.features.has_animations = true;
    }
    if binding_type == e::BindingType::Attribute && name == "ngNonBindable" {
        job.features.has_non_bindable = true;
    }
    let is_text_binding = matches!(value, AstOrString::Str(_));

    if template_kind == Some(ir::TemplateKind::Structural) {
        if !is_structural_template_attribute {
            match binding_type {
                e::BindingType::Property | e::BindingType::Class | e::BindingType::Style => {
                    return Some(IngestedBinding::Extracted(ir::create_extracted_attribute_op(
                        xref,
                        ir::BindingKind::Property,
                        None,
                        name,
                        None,
                        None,
                        i18n_message,
                        security_context,
                    )));
                }
                e::BindingType::TwoWay => {
                    return Some(IngestedBinding::Extracted(ir::create_extracted_attribute_op(
                        xref,
                        ir::BindingKind::TwoWayProperty,
                        None,
                        name,
                        None,
                        None,
                        i18n_message,
                        security_context,
                    )));
                }
                _ => {}
            }
        }

        if !is_text_binding
            && matches!(
                binding_type,
                e::BindingType::Attribute
                    | e::BindingType::LegacyAnimation
                    | e::BindingType::Animation
            )
        {
            return None;
        }
    }

    let mut kind = binding_kind_from_type(binding_type);
    if template_kind == Some(ir::TemplateKind::NgTemplate)
        && (binding_type == e::BindingType::Class
            || binding_type == e::BindingType::Style
            || (binding_type == e::BindingType::Attribute && !is_text_binding))
    {
        kind = ir::BindingKind::Property;
    }

    let expr = convert_ast_with_interpolation(job, value, i18n_message.as_ref(), None);
    Some(IngestedBinding::Binding(ir::create_binding_op(
        xref,
        kind,
        name,
        expr,
        unit,
        security_context,
        is_text_binding,
        is_structural_template_attribute,
        template_kind,
        i18n_message,
        source_span.clone(),
    )))
}

fn make_listener_handler_ops(
    job: &mut dyn CompilationJob,
    handler: &e::AST,
    handler_span: &ParseSourceSpan,
) -> Vec<ir::UpdateOp> {
    let handler_exprs: Vec<&e::AST> = match handler {
        e::AST::Chain(chain) => chain.expressions.iter().collect(),
        other => vec![other],
    };
    assert!(
        !handler_exprs.is_empty(),
        "Expected listener to have non-empty expression list."
    );
    let mut expressions: Vec<o::Expression> = handler_exprs
        .into_iter()
        .map(|expr| convert_ast(expr, job, Some(handler_span)))
        .collect();
    let return_expr = expressions.pop().expect("expressions must be non-empty");
    let mut handler_ops: Vec<ir::UpdateOp> = expressions
        .into_iter()
        .map(|expr| {
            let span = expr.source_span().cloned();
            ir::UpdateOp::from(ir::create_statement_op(o::Statement::Expression(
                o::ExpressionStmt::new(expr, span, Vec::new()),
            )))
        })
        .collect();
    let ret_span = return_expr.source_span().cloned();
    handler_ops.push(ir::UpdateOp::from(ir::create_statement_op(
        o::Statement::Return(o::ReturnStmt::new(return_expr, ret_span, Vec::new())),
    )));
    handler_ops
}

fn make_two_way_listener_handler_ops(
    job: &mut dyn CompilationJob,
    handler: &e::AST,
    handler_span: &ParseSourceSpan,
) -> Vec<ir::UpdateOp> {
    job.features_mut().has_two_way = true;
    let single_handler = match handler {
        e::AST::Chain(chain) => {
            assert_eq!(
                chain.expressions.len(),
                1,
                "Expected two-way listener to have a single expression."
            );
            &chain.expressions[0]
        }
        other => other,
    };

    let handler_expr = convert_ast(single_handler, job, Some(handler_span));
    let event_reference = ir::LexicalReadExpr::new("$event").into_expr();
    let two_way_set_expr =
        ir::TwoWayBindingSetExpr::new(handler_expr, event_reference.clone()).into_expr();

    vec![
        ir::UpdateOp::from(ir::create_statement_op(o::Statement::Expression(
            o::ExpressionStmt::new(two_way_set_expr, None, Vec::new()),
        ))),
        ir::UpdateOp::from(ir::create_statement_op(o::Statement::Return(
            o::ReturnStmt::new(event_reference, None, Vec::new()),
        ))),
    ]
}

fn ingest_references(local_refs: &mut ir::LocalRefs, references: &[t::Reference]) {
    let refs_vec = local_refs
        .as_refs_mut()
        .expect("AssertionError: expected localRefs to be an array");
    for reference in references {
        refs_vec.push(ir::LocalRef::new(&reference.name, &reference.value));
    }
}

fn convert_source_span(
    span: e::ParseSpan,
    base_source_span: Option<&ParseSourceSpan>,
) -> Option<ParseSourceSpan> {
    let base = base_source_span?;
    let start = base.start.move_by(span.start as isize);
    let end = base.start.move_by(span.end as isize);
    let full_start = base.full_start.move_by(span.start as isize);
    Some(ParseSourceSpan::with_full_start(
        start, end, full_start, None,
    ))
}

enum ControlFlowRoot<'a> {
    Element(&'a t::Element),
    Template(&'a t::Template),
}

fn ingest_control_flow_insertion_point(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    xref: ir::XrefId,
    children: &[t::Node],
) -> Option<String> {
    let mut root: Option<ControlFlowRoot<'_>> = None;

    for child in children {
        if matches!(child, t::Node::Comment(_) | t::Node::LetDeclaration(_)) {
            continue;
        }
        if root.is_some() {
            return None;
        }
        match child {
            t::Node::Element(el) if job.get_foreign_component(el).is_none() => {
                root = Some(ControlFlowRoot::Element(el));
            }
            t::Node::Template(tmpl) if tmpl.tag_name.is_some() => {
                root = Some(ControlFlowRoot::Template(tmpl));
            }
            _ => return None,
        }
    }

    let root = root?;
    let (attributes, inputs, raw_tag_name): (
        &[t::TextAttribute],
        &[t::BoundAttribute],
        Option<&str>,
    ) = match root {
        ControlFlowRoot::Element(el) => (&el.attributes, &el.inputs, Some(el.name.as_str())),
        ControlFlowRoot::Template(tmpl) => {
            (&tmpl.attributes, &tmpl.inputs, tmpl.tag_name.as_deref())
        }
    };

    let dom_schema = DomElementSchemaRegistry::new();
    for attr in attributes {
        if attr.i18n.is_some() {
            job.features.has_i18n = true;
        }
        if attr.name == "ngNonBindable" {
            job.features.has_non_bindable = true;
        }
    }
    let view = job.view_mut(view_xref).expect("view must exist");

    for attr in attributes {
        if !attr.name.starts_with(ANIMATE_PREFIX) {
            let security_context =
                dom_schema.security_context(NG_TEMPLATE_TAG_NAME, &attr.name, true);
            view.update.push(ir::create_binding_op(
                xref,
                ir::BindingKind::Attribute,
                attr.name.clone(),
                o::literal(attr.value.as_str()),
                None,
                security_context,
                true,
                false,
                None,
                as_message(attr.i18n.as_ref()),
                attr.source_span.clone(),
            ));
        }
    }

    for attr in inputs {
        if attr.r#type != e::BindingType::LegacyAnimation
            && attr.r#type != e::BindingType::Animation
            && attr.r#type != e::BindingType::Attribute
        {
            let security_context =
                dom_schema.security_context(NG_TEMPLATE_TAG_NAME, &attr.name, true);
            view.create.push(ir::create_extracted_attribute_op(
                xref,
                ir::BindingKind::Property,
                None,
                attr.name.clone(),
                None,
                None,
                None,
                security_context,
            ));
        }
    }

    let tag_name = raw_tag_name.map(|raw| split_ns_name(raw, true).1);
    match tag_name {
        Some(t_name) if t_name != NG_TEMPLATE_TAG_NAME => Some(t_name.to_string()),
        _ => None,
    }
}

fn update_parameter_references(root: o::ArrowFunctionExpr) -> o::ArrowFunctionExpr {
    let mut parameter_names: HashSet<String> =
        root.params.iter().map(|p| p.name.clone()).collect();

    let transformed = ir::transform_expressions_in_expression(
        o::Expression::ArrowFunction(root),
        &mut |expr, _| {
            if let o::Expression::ArrowFunction(ref arrow) = expr {
                for param in &arrow.params {
                    parameter_names.insert(param.name.clone());
                }
            } else if let Some(ir::IrExpression::LexicalRead(lex)) = ir::as_ir_expression(&expr)
                && parameter_names.contains(&lex.name)
            {
                return o::variable(lex.name.clone());
            }
            expr
        },
        ir::VisitorContextFlag::None,
    );

    match transformed {
        o::Expression::ArrowFunction(arrow) => arrow,
        _ => unreachable!("root ArrowFunctionExpr must remain an ArrowFunctionExpr"),
    }
}
