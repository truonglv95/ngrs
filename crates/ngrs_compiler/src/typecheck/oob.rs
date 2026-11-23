//! Port of `@angular/compiler/src/typecheck/oob.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/oob.ts`

use crate::expression_parser::ast::{AST, BindingPipe, PropertyRead};
use crate::render3::r3_ast::{
    BoundaryBlock, BoundAttribute, BoundEvent, Element, ForLoopBlock, ForLoopBlockEmpty,
    HoverDeferredTrigger, IfBlockBranch, InteractionDeferredTrigger, LetDeclaration, Reference,
    SwitchBlockCase, SwitchBlockCaseGroup, Template, TextAttribute, Variable,
    ViewportDeferredTrigger,
};
use crate::render3::view::t2_api::ConflictingBindingKind;

use crate::typecheck::api::{TcbDirectiveMetadata, TcbReferenceMetadata};

/// Categories of diagnostics that can be reported by an [`OutOfBandDiagnosticRecorder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutOfBandDiagnosticCategory {
    Error,
    Warning,
}

/// Template element or `<ng-template>` node (`Element | Template` in TypeScript).
#[derive(Debug, Clone, PartialEq)]
pub enum ElementOrTemplate {
    Element(Element),
    Template(Template),
}

impl From<Element> for ElementOrTemplate {
    fn from(el: Element) -> Self {
        Self::Element(el)
    }
}

impl From<Template> for ElementOrTemplate {
    fn from(tpl: Template) -> Self {
        Self::Template(tpl)
    }
}

/// Summary of directive identity (`Pick<TcbDirectiveMetadata, 'name' | 'isComponent' | 'ref'>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcbDirectiveSummary {
    pub name: String,
    pub is_component: bool,
    pub r#ref: TcbReferenceMetadata,
}

impl From<&TcbDirectiveMetadata> for TcbDirectiveSummary {
    fn from(meta: &TcbDirectiveMetadata) -> Self {
        Self {
            name: meta.name.clone(),
            is_component: meta.is_component,
            r#ref: meta.r#ref.clone(),
        }
    }
}

/// Consumer of the output side of a split two-way binding.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum SplitTwoWayOutputConsumer {
    Directive(TcbDirectiveSummary),
    Element(Element),
}

/// Reference-based `@defer` trigger (`HoverDeferredTrigger | InteractionDeferredTrigger | ViewportDeferredTrigger`).
#[derive(Debug, Clone, PartialEq)]
pub enum ReferenceDeferredTrigger {
    Hover(HoverDeferredTrigger),
    Interaction(InteractionDeferredTrigger),
    Viewport(ViewportDeferredTrigger),
}

impl ReferenceDeferredTrigger {
    pub fn reference(&self) -> Option<&str> {
        match self {
            Self::Hover(t) => t.reference.as_deref(),
            Self::Interaction(t) => t.reference.as_deref(),
            Self::Viewport(t) => t.reference.as_deref(),
        }
    }
}

/// Control flow node reported when control flow prevents content projection.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum ControlFlowProjectionNode {
    IfBlockBranch(IfBlockBranch),
    SwitchBlockCase(SwitchBlockCase),
    SwitchBlockCaseGroup(SwitchBlockCaseGroup),
    ForLoopBlock(ForLoopBlock),
    ForLoopBlockEmpty(ForLoopBlockEmpty),
    BoundaryBlock(BoundaryBlock),
}

/// Binding node reported for unsupported bindings on a signal `FormField`.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum FormFieldUnsupportedNode {
    BoundAttribute(BoundAttribute),
    TextAttribute(TextAttribute),
}

/// Collects diagnostics on problems in a template that aren't directly sourced from TypeScript
/// diagnostics on type-check blocks.
pub trait OutOfBandDiagnosticRecorder {
    fn missing_reference_target(&mut self, id: &str, r#ref: &Reference);

    fn missing_pipe(&mut self, id: &str, ast: &BindingPipe, is_standalone: bool);

    fn deferred_pipe_used_eagerly(
        &mut self,
        id: &str,
        ast: &BindingPipe,
        current_block_name: Option<&str>,
        declared_blocks: Option<&[String]>,
    );

    fn deferred_component_used_eagerly(
        &mut self,
        id: &str,
        element: &ElementOrTemplate,
        dir_meta: &TcbDirectiveMetadata,
        current_block_name: Option<&str>,
        declared_blocks: Option<&[String]>,
    );

    fn duplicate_template_var(&mut self, id: &str, variable: &Variable, first_decl: &Variable);

    fn suboptimal_type_inference(&mut self, id: &str, variables: &[Variable]);

    fn split_two_way_binding(
        &mut self,
        id: &str,
        input: &BoundAttribute,
        output: &BoundEvent,
        input_consumer: &TcbDirectiveSummary,
        output_consumer: &SplitTwoWayOutputConsumer,
    );

    fn missing_required_inputs(
        &mut self,
        id: &str,
        element: &ElementOrTemplate,
        directive_name: &str,
        is_component: bool,
        input_aliases: &[String],
    );

    fn illegal_for_loop_track_access(
        &mut self,
        id: &str,
        block: &ForLoopBlock,
        access: &PropertyRead,
    );

    fn inaccessible_deferred_trigger_element(
        &mut self,
        id: &str,
        trigger: &ReferenceDeferredTrigger,
    );

    #[allow(clippy::too_many_arguments)]
    fn control_flow_preventing_content_projection(
        &mut self,
        id: &str,
        category: OutOfBandDiagnosticCategory,
        projection_node: &ElementOrTemplate,
        component_name: &str,
        slot_selector: &str,
        control_flow_node: &ControlFlowProjectionNode,
        preserves_whitespaces: bool,
    );

    fn illegal_write_to_let_declaration(
        &mut self,
        id: &str,
        node: &AST,
        target: &LetDeclaration,
    );

    fn let_used_before_definition(
        &mut self,
        id: &str,
        node: &PropertyRead,
        target: &LetDeclaration,
    );

    fn conflicting_declaration(&mut self, id: &str, current: &LetDeclaration);

    fn defer_implicit_trigger_missing_placeholder(
        &mut self,
        id: &str,
        trigger: &ReferenceDeferredTrigger,
    );

    fn defer_implicit_trigger_invalid_placeholder(
        &mut self,
        id: &str,
        trigger: &ReferenceDeferredTrigger,
    );

    fn form_field_unsupported_binding(&mut self, id: &str, node: &FormFieldUnsupportedNode);

    fn multiple_matching_components(
        &mut self,
        id: &str,
        element: &Element,
        component_names: &[String],
    );

    fn conflicting_host_directive_binding(
        &mut self,
        id: &str,
        node: &ElementOrTemplate,
        directive_name: &str,
        kind: ConflictingBindingKind,
        class_property_name: &str,
        aliases: &[String],
    );
}

/// No-op [`OutOfBandDiagnosticRecorder`] implementation that discards all out-of-band diagnostics.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopOutOfBandDiagnosticRecorder;

impl OutOfBandDiagnosticRecorder for NoopOutOfBandDiagnosticRecorder {
    fn missing_reference_target(&mut self, _id: &str, _ref: &Reference) {}
    fn missing_pipe(&mut self, _id: &str, _ast: &BindingPipe, _is_standalone: bool) {}
    fn deferred_pipe_used_eagerly(
        &mut self,
        _id: &str,
        _ast: &BindingPipe,
        _current_block_name: Option<&str>,
        _declared_blocks: Option<&[String]>,
    ) {
    }
    fn deferred_component_used_eagerly(
        &mut self,
        _id: &str,
        _element: &ElementOrTemplate,
        _dir_meta: &TcbDirectiveMetadata,
        _current_block_name: Option<&str>,
        _declared_blocks: Option<&[String]>,
    ) {
    }
    fn duplicate_template_var(&mut self, _id: &str, _variable: &Variable, _first_decl: &Variable) {}
    fn suboptimal_type_inference(&mut self, _id: &str, _variables: &[Variable]) {}
    fn split_two_way_binding(
        &mut self,
        _id: &str,
        _input: &BoundAttribute,
        _output: &BoundEvent,
        _input_consumer: &TcbDirectiveSummary,
        _output_consumer: &SplitTwoWayOutputConsumer,
    ) {
    }
    fn missing_required_inputs(
        &mut self,
        _id: &str,
        _element: &ElementOrTemplate,
        _directive_name: &str,
        _is_component: bool,
        _input_aliases: &[String],
    ) {
    }
    fn illegal_for_loop_track_access(
        &mut self,
        _id: &str,
        _block: &ForLoopBlock,
        _access: &PropertyRead,
    ) {
    }
    fn inaccessible_deferred_trigger_element(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
    }
    fn control_flow_preventing_content_projection(
        &mut self,
        _id: &str,
        _category: OutOfBandDiagnosticCategory,
        _projection_node: &ElementOrTemplate,
        _component_name: &str,
        _slot_selector: &str,
        _control_flow_node: &ControlFlowProjectionNode,
        _preserves_whitespaces: bool,
    ) {
    }
    fn illegal_write_to_let_declaration(
        &mut self,
        _id: &str,
        _node: &AST,
        _target: &LetDeclaration,
    ) {
    }
    fn let_used_before_definition(
        &mut self,
        _id: &str,
        _node: &PropertyRead,
        _target: &LetDeclaration,
    ) {
    }
    fn conflicting_declaration(&mut self, _id: &str, _current: &LetDeclaration) {}
    fn defer_implicit_trigger_missing_placeholder(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
    }
    fn defer_implicit_trigger_invalid_placeholder(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
    }
    fn form_field_unsupported_binding(&mut self, _id: &str, _node: &FormFieldUnsupportedNode) {}
    fn multiple_matching_components(
        &mut self,
        _id: &str,
        _element: &Element,
        _component_names: &[String],
    ) {
    }
    fn conflicting_host_directive_binding(
        &mut self,
        _id: &str,
        _node: &ElementOrTemplate,
        _directive_name: &str,
        _kind: ConflictingBindingKind,
        _class_property_name: &str,
        _aliases: &[String],
    ) {
    }
}
