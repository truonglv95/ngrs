//! Template feature validation for foreign components (`@Component.foreignImports` and `@content`
//! blocks).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/src/foreign_component.ts`.

use std::collections::HashMap;

use ngrs_compiler::directive_matching::SelectorlessMatcher;
use ngrs_compiler::expression_parser::ast::BindingType;
use ngrs_compiler::render3::r3_ast::{
    Content, ContentBlock, DeferredBlock, DeferredBlockError, DeferredBlockLoading,
    DeferredBlockPlaceholder, Element, ForLoopBlock, ForLoopBlockEmpty, IfBlock, IfBlockBranch,
    Node, RecursiveVisitor, SwitchBlock, SwitchBlockCaseGroup, Template, walk_deferred_block,
    walk_element, walk_nodes, walk_template,
};

use super::resources::{
    ParsedTemplateWithSource, SourceMapping, TemplateRelatedMessage, make_template_diagnostic,
};
use crate::diagnostics::{ErrorCode, NgDiagnostic, NgDiagnosticCategory, ng_error_code};
use crate::metadata::ForeignComponentMeta;

/// The intrinsic property name used to project children into a foreign component.
const CHILDREN: &str = "children";

/// Analyzes `template` for invalid uses of foreign component features (`@content` placement,
/// duplicate `@content` declarations, property/content collisions, and unsupported bindings).
///
/// Mirrors `analyzeForeignComponentFeatures` in
/// `@angular/compiler-cli/src/ngtsc/annotations/component/src/foreign_component.ts`.
pub fn analyze_foreign_component_features(
    template: &ParsedTemplateWithSource,
    foreign_matcher: Option<&SelectorlessMatcher<ForeignComponentMeta>>,
) -> Vec<NgDiagnostic> {
    let mut analyzer = ForeignComponentFeatureAnalyzer {
        foreign_matcher,
        source_mapping: &template.source_mapping,
        current_parent_element: None,
        has_any_parent: false,
        diagnostics: Vec::new(),
        seen_content_blocks: HashMap::new(),
    };
    walk_nodes(&mut analyzer, template.nodes());
    analyzer.diagnostics
}

struct ForeignComponentFeatureAnalyzer<'a> {
    foreign_matcher: Option<&'a SelectorlessMatcher<ForeignComponentMeta>>,
    source_mapping: &'a SourceMapping,
    /// `Some(&Element)` iff the immediate AST parent is an `Element`; `None` for root or any
    /// non-`Element` container (`Template`, `@if`, `@for`, `@switch`, `@defer`, `@content`, etc.).
    current_parent_element: Option<ParentElementSnapshot>,
    has_any_parent: bool,
    diagnostics: Vec<NgDiagnostic>,
    /// Tracks named `@content` blocks seen per foreign-component parent element (keyed by element
    /// start/end source offsets).
    seen_content_blocks: HashMap<(usize, usize), HashMap<String, (u32, u32)>>,
}

#[derive(Clone)]
struct ParentElementSnapshot {
    name: String,
    key: (usize, usize),
    inputs: Vec<(String, BindingType, u32, u32)>,
    attributes: Vec<(String, u32, u32)>,
}

impl ParentElementSnapshot {
    fn from_element(element: &Element) -> Self {
        Self {
            name: element.name.clone(),
            key: (
                element.source_span.start.offset,
                element.source_span.end.offset,
            ),
            inputs: element
                .inputs
                .iter()
                .map(|inp| {
                    (
                        inp.name.clone(),
                        inp.r#type,
                        inp.source_span.start.offset as u32,
                        inp.source_span.end.offset as u32,
                    )
                })
                .collect(),
            attributes: element
                .attributes
                .iter()
                .map(|attr| {
                    (
                        attr.name.clone(),
                        attr.source_span.start.offset as u32,
                        attr.source_span.end.offset as u32,
                    )
                })
                .collect(),
        }
    }
}

impl ForeignComponentFeatureAnalyzer<'_> {
    fn element_is_foreign_component(&self, tag_name: &str) -> bool {
        self.foreign_matcher
            .is_some_and(|matcher| !matcher.match_name(tag_name).is_empty())
    }

    fn parent_node_is_foreign_component(&self) -> bool {
        self.current_parent_element
            .as_ref()
            .is_some_and(|el| self.element_is_foreign_component(&el.name))
    }

    fn validate_foreign_component(&mut self, element: &Element) {
        if !element.outputs.is_empty() {
            self.diagnostics.push(make_template_diagnostic(
                self.source_mapping,
                &element.source_span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding),
                "Foreign components do not support event bindings.",
                &[],
            ));
        }

        if !element.references.is_empty() {
            self.diagnostics.push(make_template_diagnostic(
                self.source_mapping,
                &element.source_span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding),
                "Foreign components do not support references.",
                &[],
            ));
        }

        if element
            .inputs
            .iter()
            .any(|inp| inp.r#type != BindingType::Property)
        {
            self.diagnostics.push(make_template_diagnostic(
                self.source_mapping,
                &element.source_span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding),
                "Foreign components only support static attributes and property bindings.",
                &[],
            ));
        }

        let children_input_span = element
            .inputs
            .iter()
            .find(|inp| inp.r#type == BindingType::Property && inp.name == CHILDREN)
            .map(|inp| &inp.source_span);
        let children_attr_span = element
            .attributes
            .iter()
            .find(|attr| attr.name == CHILDREN)
            .map(|attr| &attr.source_span);
        let Some(conflicting_span) = children_input_span.or(children_attr_span) else {
            return;
        };

        let Some(first_child) = element
            .children
            .iter()
            .find(|child| !matches!(child, Node::ContentBlock(_)))
        else {
            return;
        };
        let first_child_span = first_child.source_span();

        self.diagnostics.push(make_template_diagnostic(
            self.source_mapping,
            conflicting_span,
            NgDiagnosticCategory::Error,
            ng_error_code(ErrorCode::ConflictingContentAndProperty),
            format!("A foreign component cannot have both a '{CHILDREN}' property and child nodes."),
            &[TemplateRelatedMessage {
                text: "Child nodes are defined here.".to_owned(),
                start: first_child_span.start.offset as u32,
                end: first_child_span.end.offset as u32,
                source_file: None,
            }],
        ));
    }

    fn validate_content_block(&mut self, block: &ContentBlock) {
        let Some(parent) = self.current_parent_element.clone() else {
            return;
        };

        let seen = self.seen_content_blocks.entry(parent.key).or_default();
        if let Some(&(first_start, first_end)) = seen.get(&block.name) {
            self.diagnostics.push(make_template_diagnostic(
                self.source_mapping,
                &block.source_span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::ConflictingContentDeclaration),
                format!(
                    "A @content block with the name '{}' has already been defined for this component.",
                    block.name
                ),
                &[TemplateRelatedMessage {
                    text: format!(
                        "The @content block '{}' was first defined here.",
                        block.name
                    ),
                    start: first_start,
                    end: first_end,
                    source_file: None,
                }],
            ));
        } else {
            seen.insert(
                block.name.clone(),
                (
                    block.source_span.start.offset as u32,
                    block.source_span.end.offset as u32,
                ),
            );
        }

        let conflict_input = parent
            .inputs
            .iter()
            .find(|(name, ty, _, _)| *ty == BindingType::Property && name == &block.name)
            .map(|(_, _, start, end)| (*start, *end));
        let conflict_attr = parent
            .attributes
            .iter()
            .find(|(name, _, _)| name == &block.name)
            .map(|(_, start, end)| (*start, *end));

        if let Some((conf_start, conf_end)) = conflict_input.or(conflict_attr) {
            self.diagnostics.push(make_template_diagnostic(
                self.source_mapping,
                &block.source_span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::ConflictingContentAndProperty),
                format!(
                    "A @content block with the name '{}' conflicts with a property on the parent component.",
                    block.name
                ),
                &[TemplateRelatedMessage {
                    text: format!("The property '{}' is defined here.", block.name),
                    start: conf_start,
                    end: conf_end,
                    source_file: None,
                }],
            ));
        }

        if block.name == CHILDREN && block.variables.is_empty() {
            self.diagnostics.push(make_template_diagnostic(
                self.source_mapping,
                &block.source_span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::ForeignComponentContentUnnecessaryForChildren),
                format!(
                    "Defining a @content ({CHILDREN}) block with no parameters is unnecessary. \
                     Pass children as direct nested content of the foreign component instead."
                ),
                &[],
            ));
        }
    }

    fn with_non_element_parent(&mut self, f: impl FnOnce(&mut Self)) {
        let prev_el = self.current_parent_element.take();
        let prev_any = self.has_any_parent;
        self.has_any_parent = true;
        f(self);
        self.current_parent_element = prev_el;
        self.has_any_parent = prev_any;
    }
}

impl RecursiveVisitor for ForeignComponentFeatureAnalyzer<'_> {
    fn visit_element(&mut self, element: &Element) {
        if self.element_is_foreign_component(&element.name) {
            self.validate_foreign_component(element);
        }

        let prev_el = self
            .current_parent_element
            .replace(ParentElementSnapshot::from_element(element));
        let prev_any = self.has_any_parent;
        self.has_any_parent = true;
        walk_element(self, element);
        self.current_parent_element = prev_el;
        self.has_any_parent = prev_any;
    }

    fn visit_template(&mut self, template: &Template) {
        self.with_non_element_parent(|this| walk_template(this, template));
    }

    fn visit_deferred_block(&mut self, deferred: &DeferredBlock) {
        self.with_non_element_parent(|this| walk_deferred_block(this, deferred));
    }

    fn visit_deferred_block_placeholder(&mut self, block: &DeferredBlockPlaceholder) {
        self.with_non_element_parent(|this| walk_nodes(this, &block.children));
    }

    fn visit_deferred_block_error(&mut self, block: &DeferredBlockError) {
        self.with_non_element_parent(|this| walk_nodes(this, &block.children));
    }

    fn visit_deferred_block_loading(&mut self, block: &DeferredBlockLoading) {
        self.with_non_element_parent(|this| walk_nodes(this, &block.children));
    }

    fn visit_switch_block(&mut self, block: &SwitchBlock) {
        self.with_non_element_parent(|this| {
            for group in &block.groups {
                this.visit_switch_block_case_group(group);
            }
        });
    }

    fn visit_switch_block_case_group(&mut self, block: &SwitchBlockCaseGroup) {
        self.with_non_element_parent(|this| {
            for case_node in &block.cases {
                this.visit_switch_block_case(case_node);
            }
            walk_nodes(this, &block.children);
        });
    }

    fn visit_for_loop_block(&mut self, block: &ForLoopBlock) {
        self.with_non_element_parent(|this| {
            this.visit_variable(&block.item);
            for var in &block.context_variables {
                this.visit_variable(var);
            }
            walk_nodes(this, &block.children);
            if let Some(empty) = &block.empty {
                this.visit_for_loop_block_empty(empty);
            }
        });
    }

    fn visit_for_loop_block_empty(&mut self, block: &ForLoopBlockEmpty) {
        self.with_non_element_parent(|this| walk_nodes(this, &block.children));
    }

    fn visit_if_block(&mut self, block: &IfBlock) {
        self.with_non_element_parent(|this| {
            for branch in &block.branches {
                this.visit_if_block_branch(branch);
            }
        });
    }

    fn visit_if_block_branch(&mut self, block: &IfBlockBranch) {
        self.with_non_element_parent(|this| {
            walk_nodes(this, &block.children);
            if let Some(alias) = &block.expression_alias {
                this.visit_variable(alias);
            }
        });
    }

    fn visit_content(&mut self, content: &Content) {
        self.with_non_element_parent(|this| walk_nodes(this, &content.children));
    }

    fn visit_content_block(&mut self, block: &ContentBlock) {
        if self.parent_node_is_foreign_component() {
            self.validate_content_block(block);
        } else {
            self.diagnostics.push(make_template_diagnostic(
                self.source_mapping,
                &block.source_span,
                NgDiagnosticCategory::Error,
                ng_error_code(ErrorCode::InvalidContentPlacement),
                "@content blocks are only valid as direct children of foreign components.",
                &[],
            ));
        }

        self.with_non_element_parent(|this| walk_nodes(this, &block.children));
    }
}
