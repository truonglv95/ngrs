//! Out-of-band template diagnostic recorder (`OutOfBandDiagnosticRecorderImpl`).
//!
//! Records template diagnostics that cannot be expressed purely as TypeScript type errors in a TCB
//! (`NG8003` missing `#ref` target, `NG8004` missing pipe, `NG8006` duplicate variable,
//! `NG8007` split two-way binding, `NG8008` missing required inputs, `NG8009` illegal `@for` track
//! access, `NG8010`–`NG8024` `@defer`/`@let`/projection/signal-form/host-directive errors, etc.).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/oob.ts`.

use std::fmt::Write as _;
use std::rc::Rc;

use ngrs_compiler::expression_parser::ast::{
    AST, AbsoluteSourceSpan, BindingPipe, BindingType, PropertyRead,
};
use ngrs_compiler::render3::r3_ast::{
    BoundAttribute, BoundEvent, Element, ForLoopBlock, LetDeclaration, Reference, Variable,
};
use ngrs_compiler::render3::view::t2_api::ConflictingBindingKind;
use ngrs_compiler::typecheck::api::TcbDirectiveMetadata;
use ngrs_compiler::typecheck::oob::{
    ControlFlowProjectionNode, ElementOrTemplate, FormFieldUnsupportedNode,
    OutOfBandDiagnosticCategory, OutOfBandDiagnosticRecorder, ReferenceDeferredTrigger,
    SplitTwoWayOutputConsumer, TcbDirectiveSummary,
};
use ngrs_compiler::util::ParseSourceSpan;
use rustc_hash::FxHashSet;
use tsrs_ast::SourceFile;
use tsrs_core::P;

use crate::diagnostics::{
    DOC_PAGE_BASE_URL, ErrorCode, NgDiagnosticCategory, ng_error_code,
};
use crate::util::get_source_file;

use super::api::{TemplateDiagnostic, TemplateRelatedMessage};
use super::diagnostics::make_template_diagnostic;
use super::source::TypeCheckSourceResolver;

fn common_pipe_suggestion(pipe_name: &str) -> Option<&'static str> {
    match pipe_name {
        "async" => Some("AsyncPipe"),
        "uppercase" => Some("UpperCasePipe"),
        "lowercase" => Some("LowerCasePipe"),
        "json" => Some("JsonPipe"),
        "slice" => Some("SlicePipe"),
        "number" => Some("DecimalPipe"),
        "percent" => Some("PercentPipe"),
        "titlecase" => Some("TitleCasePipe"),
        "currency" => Some("CurrencyPipe"),
        "date" => Some("DatePipe"),
        "i18nPlural" => Some("I18nPluralPipe"),
        "i18nSelect" => Some("I18nSelectPipe"),
        "keyvalue" => Some("KeyValuePipe"),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PipeSpanKey {
    id: String,
    span_start: usize,
    span_end: usize,
    source_start: usize,
    source_end: usize,
}

impl PipeSpanKey {
    fn new(id: &str, ast: &BindingPipe) -> Self {
        Self {
            id: id.to_owned(),
            span_start: ast.span.start,
            span_end: ast.span.end,
            source_start: ast.source_span.start,
            source_end: ast.source_span.end,
        }
    }
}

/// Lookup callback resolving TypeScript [`SourceFile`]s by path for cross-file related diagnostics.
pub type SourceFileLookupFn<'a> = Box<dyn Fn(&str) -> Option<P<SourceFile>> + 'a>;

/// Concrete [`OutOfBandDiagnosticRecorder`] recording [`TemplateDiagnostic`]s.
///
/// Mirrors `OutOfBandDiagnosticRecorderImpl` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/oob.ts`.
pub struct OutOfBandDiagnosticRecorderImpl<'a> {
    resolver: Rc<dyn TypeCheckSourceResolver>,
    get_source_file_fn: Option<SourceFileLookupFn<'a>>,
    recorded_pipes: FxHashSet<PipeSpanKey>,
    diagnostics: Vec<TemplateDiagnostic>,
}

impl<'a> OutOfBandDiagnosticRecorderImpl<'a> {
    /// Creates a new [`OutOfBandDiagnosticRecorderImpl`] without an external source-file lookup.
    pub fn new(resolver: Rc<dyn TypeCheckSourceResolver>) -> Self {
        Self {
            resolver,
            get_source_file_fn: None,
            recorded_pipes: FxHashSet::default(),
            diagnostics: Vec::new(),
        }
    }

    /// Creates a new [`OutOfBandDiagnosticRecorderImpl`] with a [`SourceFile`] lookup callback.
    pub fn with_source_file_lookup(
        resolver: Rc<dyn TypeCheckSourceResolver>,
        lookup: impl Fn(&str) -> Option<P<SourceFile>> + 'a,
    ) -> Self {
        Self {
            resolver,
            get_source_file_fn: Some(Box::new(lookup)),
            recorded_pipes: FxHashSet::default(),
            diagnostics: Vec::new(),
        }
    }

    /// Returns all out-of-band diagnostics recorded so far.
    pub fn diagnostics(&self) -> &[TemplateDiagnostic] {
        &self.diagnostics
    }

    /// Consumes the recorder and returns all recorded diagnostics.
    pub fn into_diagnostics(self) -> Vec<TemplateDiagnostic> {
        self.diagnostics
    }

    /// Records an `NG8115` (`ErrorCode::UninvokedTrackFunction`) diagnostic for an uninvoked
    /// `@for` track function expression.
    pub fn uninvoked_track_function(
        &mut self,
        id: &str,
        span: &ParseSourceSpan,
        fn_name: &str,
        category: NgDiagnosticCategory,
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let message = format!(
            "The track expression `{fn_name}` is a function and must be invoked in `@for` track: `{fn_name}($index, item)` or `{fn_name}()`."
        );
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            span,
            category,
            ng_error_code(ErrorCode::UninvokedTrackFunction),
            message,
            None,
            None,
        ));
    }

    /// Records an `NG2011` (`ErrorCode::ComponentImportNotStandalone`) diagnostic when a component
    /// or directive used in a `@defer` block is not standalone.
    pub fn deferred_component_not_standalone(
        &mut self,
        id: &str,
        element: &ElementOrTemplate,
        dir_meta: &TcbDirectiveMetadata,
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let span = tag_name_span(element);
        let kind = if dir_meta.is_component {
            "Component"
        } else {
            "Directive"
        };
        let message = format!(
            "{kind} '{}' can only be deferred when marked as `standalone: true`.",
            dir_meta.name
        );
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::ComponentImportNotStandalone),
            message,
            None,
            None,
        ));
    }

    fn lookup_sf(&self, path: &str) -> Option<P<SourceFile>> {
        self.get_source_file_fn.as_ref().and_then(|f| f(path))
    }
}

fn tag_name_span(node: &ElementOrTemplate) -> ParseSourceSpan {
    match node {
        ElementOrTemplate::Element(el) => {
            let start = el.start_source_span.start.move_by(1);
            let delta = (start.offset + el.name.len()) as isize
                - el.start_source_span.end.offset as isize;
            let end = el.start_source_span.end.move_by(delta);
            ParseSourceSpan::new(start, end)
        }
        ElementOrTemplate::Template(tpl) => tpl.start_source_span.clone(),
    }
}

fn start_source_span_of(node: &ElementOrTemplate) -> &ParseSourceSpan {
    match node {
        ElementOrTemplate::Element(el) => &el.start_source_span,
        ElementOrTemplate::Template(tpl) => &tpl.start_source_span,
    }
}

fn trigger_source_span(trigger: &ReferenceDeferredTrigger) -> &ParseSourceSpan {
    match trigger {
        ReferenceDeferredTrigger::Hover(t) => &t.source_span,
        ReferenceDeferredTrigger::Interaction(t) => &t.source_span,
        ReferenceDeferredTrigger::Viewport(t) => &t.source_span,
    }
}

fn control_flow_name_span(node: &ControlFlowProjectionNode) -> &ParseSourceSpan {
    match node {
        ControlFlowProjectionNode::IfBlockBranch(n) => &n.name_span,
        ControlFlowProjectionNode::SwitchBlockCase(n) => &n.name_span,
        ControlFlowProjectionNode::SwitchBlockCaseGroup(n) => &n.name_span,
        ControlFlowProjectionNode::ForLoopBlock(n) => &n.name_span,
        ControlFlowProjectionNode::ForLoopBlockEmpty(n) => &n.name_span,
        ControlFlowProjectionNode::BoundaryBlock(n) => &n.name_span,
    }
}

fn translate_oob_category(category: OutOfBandDiagnosticCategory) -> NgDiagnosticCategory {
    match category {
        OutOfBandDiagnosticCategory::Error => NgDiagnosticCategory::Error,
        OutOfBandDiagnosticCategory::Warning => NgDiagnosticCategory::Warning,
    }
}

impl OutOfBandDiagnosticRecorder for OutOfBandDiagnosticRecorderImpl<'_> {
    fn missing_reference_target(&mut self, id: &str, r#ref: &Reference) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let value = r#ref.value.trim();
        let error_msg = format!("No directive found with exportAs '{value}'.");
        let span = r#ref.value_span.as_ref().unwrap_or(&r#ref.source_span);
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::MissingReferenceTarget),
            error_msg,
            None,
            None,
        ));
    }

    fn missing_pipe(&mut self, id: &str, ast: &BindingPipe, is_standalone: bool) {
        let key = PipeSpanKey::new(id, ast);
        if self.recorded_pipes.contains(&key) {
            return;
        }
        let Some(source_span) = self.resolver.to_template_parse_source_span(id, ast.name_span)
        else {
            return;
        };
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };

        let mut error_msg = format!("No pipe found with name '{}'.", ast.name);
        if let Some(suggested_class_name) = common_pipe_suggestion(&ast.name) {
            let suggested_import = "@angular/common";
            if is_standalone {
                let _ = write!(
                    error_msg,
                    "\nTo fix this, import the \"{suggested_class_name}\" class from \"{suggested_import}\" and add it to the \"imports\" array of the component."
                );
            } else {
                let _ = write!(
                    error_msg,
                    "\nTo fix this, import the \"{suggested_class_name}\" class from \"{suggested_import}\" and add it to the \"imports\" array of the module declaring the component."
                );
            }
        }

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &source_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::MissingPipe),
            error_msg,
            None,
            None,
        ));
        self.recorded_pipes.insert(key);
    }

    fn deferred_pipe_used_eagerly(
        &mut self,
        id: &str,
        ast: &BindingPipe,
        current_block_name: Option<&str>,
        declared_blocks: Option<&[String]>,
    ) {
        let key = PipeSpanKey::new(id, ast);
        if self.recorded_pipes.contains(&key) {
            return;
        }
        let Some(source_span) = self.resolver.to_template_parse_source_span(id, ast.name_span)
        else {
            return;
        };
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };

        let error_msg = match (current_block_name, declared_blocks) {
            (Some(curr), Some(blocks)) if !blocks.is_empty() => format!(
                "Pipe '{name}' was imported via `@Component.deferredImports` under block '{joined}', \
                 but is used in a `@defer` block configured for '{curr}'. \
                 To fix this, add '{name}' to 'deferredImports.{curr}'.",
                name = ast.name,
                joined = blocks.join(", "),
            ),
            _ => format!(
                "Pipe '{name}' was imported via `@Component.deferredImports`, \
                 but was used outside of a `@defer` block in a template. To fix this, either \
                 use the '{name}' pipe inside of a `@defer` block or import this dependency \
                 using the `@Component.imports` field.",
                name = ast.name,
            ),
        };

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &source_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::DeferredPipeUsedEagerly),
            error_msg,
            None,
            None,
        ));
        self.recorded_pipes.insert(key);
    }

    fn deferred_component_used_eagerly(
        &mut self,
        id: &str,
        element: &ElementOrTemplate,
        dir_meta: &TcbDirectiveMetadata,
        current_block_name: Option<&str>,
        declared_blocks: Option<&[String]>,
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let element_name = match element {
            ElementOrTemplate::Element(el) => el.name.as_str(),
            ElementOrTemplate::Template(tpl) => tpl.tag_name.as_deref().unwrap_or("ng-template"),
        };
        let kind = if dir_meta.is_component {
            "Component"
        } else {
            "Directive"
        };
        let usage = if dir_meta.is_component {
            format!("used as element '{element_name}'")
        } else {
            format!("used on element '{element_name}'")
        };

        let error_msg = match (current_block_name, declared_blocks) {
            (Some(curr), Some(blocks)) if !blocks.is_empty() => format!(
                "{kind} '{name}' ({usage}) was imported via `@Component.deferredImports` \
                 under block '{joined}', but is used in a `@defer` block configured for '{curr}'. \
                 To fix this, add '{name}' to 'deferredImports.{curr}'.",
                name = dir_meta.name,
                joined = blocks.join(", "),
            ),
            _ => format!(
                "{kind} '{name}' ({usage}) was imported via `@Component.deferredImports`, \
                 but was used outside of a `@defer` block in a template. To fix this, either \
                 use the '{element_name}' element inside of a `@defer` block or \
                 import '{name}' using the `@Component.imports` field.",
                name = dir_meta.name,
            ),
        };

        let start_span = start_source_span_of(element);
        let abs_span = AbsoluteSourceSpan::new(start_span.start.offset, start_span.end.offset);
        let Some(source_span) = self.resolver.to_template_parse_source_span(id, abs_span) else {
            return;
        };
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &source_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::DeferredDirectiveUsedEagerly),
            error_msg,
            None,
            None,
        ));
    }

    fn duplicate_template_var(&mut self, id: &str, variable: &Variable, first_decl: &Variable) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let error_msg = format!(
            "Cannot redeclare variable '{}' as it was previously declared elsewhere for the same template.",
            variable.name
        );
        let related = [TemplateRelatedMessage {
            text: format!("The variable '{}' was first declared here.", first_decl.name),
            start: first_decl.source_span.start.offset as u32,
            end: first_decl.source_span.end.offset as u32,
            source_file: get_source_file(mapping.node()),
        }];
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &variable.source_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::DuplicateVariableDeclaration),
            error_msg,
            Some(&related),
            None,
        ));
    }

    fn suboptimal_type_inference(&mut self, id: &str, variables: &[Variable]) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let mut diagnostic_var: Option<&Variable> = None;
        for variable in variables {
            if diagnostic_var.is_none()
                || variable.value.is_empty()
                || variable.value == "$implicit"
            {
                diagnostic_var = Some(variable);
            }
        }
        let Some(diagnostic_var) = diagnostic_var else {
            return;
        };

        let mut var_identification = format!("'{}'", diagnostic_var.name);
        if variables.len() == 2 {
            var_identification.push_str(" (and 1 other)");
        } else if variables.len() > 2 {
            let _ = write!(var_identification, " (and {} others)", variables.len() - 1);
        }
        let message = format!(
            "This structural directive supports advanced type inference, but the current compiler configuration prevents its usage. \
             The variable {var_identification} will have type 'any' as a result.\n\n\
             Consider enabling the 'strictTemplates' option in your tsconfig.json for better type inference within this template."
        );

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &diagnostic_var.key_span,
            NgDiagnosticCategory::Suggestion,
            ng_error_code(ErrorCode::SuggestSuboptimalTypeInference),
            message,
            None,
            None,
        ));
    }

    fn split_two_way_binding(
        &mut self,
        id: &str,
        input: &BoundAttribute,
        output: &BoundEvent,
        input_consumer: &TcbDirectiveSummary,
        output_consumer: &SplitTwoWayOutputConsumer,
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let error_msg = format!(
            "The property and event halves of the two-way binding '{}' are not bound to the same target.\n            Find more at {DOC_PAGE_BASE_URL}/guide/templates/two-way-binding",
            input.name
        );

        let mut related_messages: Vec<TemplateRelatedMessage> = Vec::new();
        if let (Some(span), Some(path)) = (
            input_consumer.r#ref.node_name_span,
            input_consumer.r#ref.node_file_path.as_deref(),
        ) && let Some(sf) = self.lookup_sf(path)
        {
            let kind = if input_consumer.is_component {
                "component"
            } else {
                "directive"
            };
            related_messages.push(TemplateRelatedMessage {
                text: format!(
                    "The property half of the binding is to the '{}' {kind}.",
                    input_consumer.name
                ),
                start: span.start as u32,
                end: span.end as u32,
                source_file: Some(sf),
            });
        }

        match output_consumer {
            SplitTwoWayOutputConsumer::Element(el) => {
                let mut message = format!(
                    "The event half of the binding is to a native event called '{}' on the <{}> DOM element.",
                    input.name, el.name
                );
                let is_dts = get_source_file(mapping.node()).is_some_and(|sf| sf.is_declaration_file());
                if !is_dts {
                    let _ = write!(
                        message,
                        "\n \n Are you missing an output declaration called '{}'?",
                        output.name
                    );
                }
                let start = (el.source_span.start.offset + 1) as u32;
                let end = (el.source_span.start.offset + el.name.len() + 1) as u32;
                related_messages.push(TemplateRelatedMessage {
                    text: message,
                    start,
                    end,
                    source_file: None,
                });
            }
            SplitTwoWayOutputConsumer::Directive(dir_summary) => {
                if let (Some(span), Some(path)) = (
                    dir_summary.r#ref.node_name_span,
                    dir_summary.r#ref.node_file_path.as_deref(),
                ) && let Some(sf) = self.lookup_sf(path)
                {
                    let kind = if dir_summary.is_component {
                        "component"
                    } else {
                        "directive"
                    };
                    related_messages.push(TemplateRelatedMessage {
                        text: format!(
                            "The event half of the binding is to the '{}' {kind}.",
                            dir_summary.name
                        ),
                        start: span.start as u32,
                        end: span.end as u32,
                        source_file: Some(sf),
                    });
                }
            }
        }

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &input.key_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::SplitTwoWayBinding),
            error_msg,
            Some(&related_messages),
            None,
        ));
    }

    fn missing_required_inputs(
        &mut self,
        id: &str,
        element: &ElementOrTemplate,
        directive_name: &str,
        is_component: bool,
        input_aliases: &[String],
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let plural = if input_aliases.len() == 1 { "" } else { "s" };
        let aliases = input_aliases
            .iter()
            .map(|n| format!("'{n}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let kind = if is_component {
            "component"
        } else {
            "directive"
        };
        let message =
            format!("Required input{plural} {aliases} from {kind} {directive_name} must be specified.");
        let span = tag_name_span(element);

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::MissingRequiredInputs),
            message,
            None,
            None,
        ));
    }

    fn illegal_for_loop_track_access(
        &mut self,
        id: &str,
        block: &ForLoopBlock,
        access: &PropertyRead,
    ) {
        let Some(source_span) = self
            .resolver
            .to_template_parse_source_span(id, access.source_span)
        else {
            return;
        };
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };

        let mut vars = vec![format!("'{}'", block.item.name)];
        for v in &block.context_variables {
            if v.value == "$index" {
                vars.push(format!("'{}'", v.name));
            }
        }
        let message = format!(
            "Cannot access '{}' inside of a track expression. \
             Only {} and properties on the containing component are available to this expression.",
            access.name,
            vars.join(", ")
        );

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &source_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::IllegalForLoopTrackAccess),
            message,
            None,
            None,
        ));
    }

    fn inaccessible_deferred_trigger_element(
        &mut self,
        id: &str,
        trigger: &ReferenceDeferredTrigger,
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let message = match trigger.reference() {
            None => "Trigger cannot find reference. Make sure that the @defer block has a \
                     @placeholder with at least one root element node."
                .to_owned(),
            Some(ref_name) => format!(
                "Trigger cannot find reference \"{ref_name}\".\n\
                 Check that an element with #{ref_name} exists in the same template and it's accessible from the \
                 @defer block.\nDeferred blocks can only access triggers in same view, a parent \
                 embedded view or the root view of the @placeholder block."
            ),
        };
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            trigger_source_span(trigger),
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::InaccessibleDeferredTriggerElement),
            message,
            None,
            None,
        ));
    }

    fn control_flow_preventing_content_projection(
        &mut self,
        id: &str,
        category: OutOfBandDiagnosticCategory,
        projection_node: &ElementOrTemplate,
        component_name: &str,
        slot_selector: &str,
        control_flow_node: &ControlFlowProjectionNode,
        preserves_whitespaces: bool,
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let name_span = control_flow_name_span(control_flow_node);
        let content = &name_span.start.file.content;
        let start = name_span.start.offset.min(content.len());
        let end = name_span.end.offset.min(content.len());
        let block_name = content.get(start..end).unwrap_or("@block").trim();

        let mut lines = vec![
            format!(
                "Node matches the \"{slot_selector}\" slot of the \"{component_name}\" component, but will not be projected into the specific slot because the surrounding {block_name} has more than one node at its root. To project the node in the right slot, you can:\n"
            ),
            format!(
                "1. Wrap the content of the {block_name} block in an <ng-container ngProjectAs=\"{slot_selector}\"> to explicitly target the \"{slot_selector}\" slot. Use this when all nodes in the block should be projected into the same slot."
            ),
            format!(
                "2. Split the content of the {block_name} block across multiple {block_name} blocks such that each one only has a single projectable node at its root. Use this when nodes in the block target different slots."
            ),
            format!(
                "3. Remove all content from the {block_name} block, except for the node being projected."
            ),
        ];

        if preserves_whitespaces {
            lines.push(
                "Note: the host component has `preserveWhitespaces: true` which may cause whitespace to affect content projection.".to_owned(),
            );
        }
        lines.push(String::new());
        lines.push(
            "This check can be disabled using the `extendedDiagnostics.checks.controlFlowPreventingContentProjection = \"suppress\" compiler option.`".to_owned(),
        );

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            start_source_span_of(projection_node),
            translate_oob_category(category),
            ng_error_code(ErrorCode::ControlFlowPreventingContentProjection),
            lines.join("\n"),
            None,
            None,
        ));
    }

    fn illegal_write_to_let_declaration(
        &mut self,
        id: &str,
        node: &AST,
        target: &LetDeclaration,
    ) {
        let Some(source_span) = self
            .resolver
            .to_template_parse_source_span(id, node.source_span())
        else {
            return;
        };
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &source_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::IllegalLetWrite),
            format!("Cannot assign to @let declaration '{}'.", target.name),
            None,
            None,
        ));
    }

    fn let_used_before_definition(
        &mut self,
        id: &str,
        node: &PropertyRead,
        target: &LetDeclaration,
    ) {
        let Some(source_span) = self
            .resolver
            .to_template_parse_source_span(id, node.source_span)
        else {
            return;
        };
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &source_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::LetUsedBeforeDefinition),
            format!(
                "Cannot read @let declaration '{}' before it has been defined.",
                target.name
            ),
            None,
            None,
        ));
    }

    fn conflicting_declaration(&mut self, id: &str, current: &LetDeclaration) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &current.source_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::ConflictingLetDeclaration),
            format!(
                "Cannot declare @let called '{}' as there is another symbol in the template with the same name.",
                current.name
            ),
            None,
            None,
        ));
    }

    fn defer_implicit_trigger_missing_placeholder(
        &mut self,
        id: &str,
        trigger: &ReferenceDeferredTrigger,
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            trigger_source_span(trigger),
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::DeferImplicitTriggerMissingPlaceholder),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block",
            None,
            None,
        ));
    }

    fn defer_implicit_trigger_invalid_placeholder(
        &mut self,
        id: &str,
        trigger: &ReferenceDeferredTrigger,
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            trigger_source_span(trigger),
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::DeferImplicitTriggerInvalidPlaceholder),
            "Trigger with no target can only be placed on an @defer that has a @placeholder block with exactly one root element node",
            None,
            None,
        ));
    }

    fn form_field_unsupported_binding(&mut self, id: &str, node: &FormFieldUnsupportedNode) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let (span, message) = match node {
            FormFieldUnsupportedNode::BoundAttribute(attr) => {
                let formatted_name = match attr.r#type {
                    BindingType::Property => format!("[{}]", attr.name),
                    BindingType::Attribute => format!("[attr.{}]", attr.name),
                    BindingType::TwoWay => format!("[({})]", attr.name),
                    _ => attr.name.clone(),
                };
                (
                    &attr.source_span,
                    format!(
                        "Binding to '{formatted_name}' is not allowed on nodes using the '[formField]' directive"
                    ),
                )
            }
            FormFieldUnsupportedNode::TextAttribute(attr) => (
                &attr.source_span,
                format!(
                    "Setting the '{}' attribute is not allowed on nodes using the '[formField]' directive",
                    attr.name
                ),
            ),
        };

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::FormFieldUnsupportedBinding),
            message,
            None,
            None,
        ));
    }

    fn multiple_matching_components(
        &mut self,
        id: &str,
        element: &Element,
        component_names: &[String],
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let start = element.start_source_span.start.move_by(1);
        let delta = (start.offset + element.name.len()) as isize
            - element.start_source_span.end.offset as isize;
        let end = element.start_source_span.end.move_by(delta);
        let span = ParseSourceSpan::new(start, end);
        let names = component_names
            .iter()
            .map(|n| format!("'{n}'"))
            .collect::<Vec<_>>()
            .join(", ");

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::MultipleMatchingComponents),
            format!("Multiple components match node with tagname {}: {names}.", element.name),
            None,
            None,
        ));
    }

    fn conflicting_host_directive_binding(
        &mut self,
        id: &str,
        node: &ElementOrTemplate,
        directive_name: &str,
        kind: ConflictingBindingKind,
        class_property_name: &str,
        aliases: &[String],
    ) {
        let Some(mapping) = self.resolver.get_template_source_mapping(id) else {
            return;
        };
        let (cap_kind, low_kind) = match kind {
            ConflictingBindingKind::Input => ("Input", "input"),
            ConflictingBindingKind::Output => ("Output", "output"),
        };
        let quoted_aliases = aliases
            .iter()
            .map(|a| format!("\"{a}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let message = format!(
            "{cap_kind} declared in {directive_name}.{class_property_name} \
             is exposed under the following conflicting names: {quoted_aliases}. \
             An {low_kind} can only be exposed under a single name."
        );
        let span = tag_name_span(node);

        self.diagnostics.push(make_template_diagnostic(
            id,
            &mapping,
            &span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::ConflictingHostDirectiveBinding),
            message,
            None,
            None,
        ));
    }
}
