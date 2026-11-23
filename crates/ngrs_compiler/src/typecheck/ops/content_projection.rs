//! Port of `@angular/compiler/src/typecheck/ops/content_projection.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/content_projection.ts`

use crate::directive_matching::{CssSelector, SelectorMatcher};
use crate::render3::r3_ast::{Element, Node};
use crate::render3::view::util::create_css_selector_from_node;

use crate::typecheck::api::TcbDiagnosticBehavior;
use crate::typecheck::oob::{
    ControlFlowProjectionNode, ElementOrTemplate, OutOfBandDiagnosticCategory,
};

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;

/// A [`TcbOp`] that finds and flags control flow nodes (`@if`, `@for`, `@switch`, `@boundary`)
/// that interfere with named `<ng-content>` content projection slots.
pub struct TcbControlFlowContentProjectionOp {
    element: Element,
    ng_content_selectors: Vec<String>,
    component_name: String,
    category: OutOfBandDiagnosticCategory,
}

impl TcbControlFlowContentProjectionOp {
    pub fn new(
        behavior: TcbDiagnosticBehavior,
        element: Element,
        ng_content_selectors: Vec<String>,
        component_name: String,
    ) -> Self {
        let category = if behavior == TcbDiagnosticBehavior::Error {
            OutOfBandDiagnosticCategory::Error
        } else {
            OutOfBandDiagnosticCategory::Warning
        };
        Self {
            element,
            ng_content_selectors,
            component_name,
            category,
        }
    }

    fn find_potential_control_flow_nodes(
        &self,
        host_preserve_whitespaces: bool,
    ) -> Vec<(ControlFlowProjectionNode, Vec<Node>)> {
        let mut result = Vec::new();

        for child in &self.element.children {
            match child {
                Node::ForLoopBlock(for_block) => {
                    if Self::should_check(&for_block.children, host_preserve_whitespaces) {
                        result.push((
                            ControlFlowProjectionNode::ForLoopBlock(for_block.clone()),
                            for_block.children.clone(),
                        ));
                    }
                    if let Some(empty) = &for_block.empty
                        && Self::should_check(&empty.children, host_preserve_whitespaces)
                    {
                        result.push((
                            ControlFlowProjectionNode::ForLoopBlockEmpty(empty.clone()),
                            empty.children.clone(),
                        ));
                    }
                }
                Node::IfBlock(if_block) => {
                    for branch in &if_block.branches {
                        if Self::should_check(&branch.children, host_preserve_whitespaces) {
                            result.push((
                                ControlFlowProjectionNode::IfBlockBranch(branch.clone()),
                                branch.children.clone(),
                            ));
                        }
                    }
                }
                Node::SwitchBlock(switch_block) => {
                    for current in &switch_block.groups {
                        if Self::should_check(&current.children, host_preserve_whitespaces) {
                            result.push((
                                ControlFlowProjectionNode::SwitchBlockCaseGroup(current.clone()),
                                current.children.clone(),
                            ));
                        }
                    }
                }
                Node::BoundaryBlock(boundary_block)
                    if Self::should_check(&boundary_block.children, host_preserve_whitespaces) => {
                        result.push((
                            ControlFlowProjectionNode::BoundaryBlock(boundary_block.clone()),
                            boundary_block.children.clone(),
                        ));
                    }
                _ => {}
            }
        }

        result
    }

    fn should_check(children: &[Node], host_preserve_whitespaces: bool) -> bool {
        if children.len() < 2 {
            return false;
        }

        let mut has_seen_root_node = false;
        for child in children {
            if matches!(child, Node::LetDeclaration(_)) {
                continue;
            }
            let is_non_empty = match child {
                Node::Text(text) => host_preserve_whitespaces || !text.value.trim().is_empty(),
                _ => true,
            };
            if is_non_empty {
                if has_seen_root_node {
                    return true;
                }
                has_seen_root_node = true;
            }
        }
        false
    }
}

impl TcbOp for TcbControlFlowContentProjectionOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let control_flow_to_check =
            self.find_potential_control_flow_nodes(tcb.host_preserve_whitespaces);
        if control_flow_to_check.is_empty() {
            return None;
        }

        let mut matcher: SelectorMatcher<String> = SelectorMatcher::new();
        for selector in &self.ng_content_selectors {
            if selector != "*"
                && let Ok(parsed) = CssSelector::parse(selector)
            {
                matcher.add_selectables(&parsed, selector.clone());
            }
        }

        for (root, children) in &control_flow_to_check {
            for child in children {
                match child {
                    Node::Element(el) => {
                        let css_sel = create_css_selector_from_node(el);
                        let proj = ElementOrTemplate::Element(el.clone());
                        matcher.match_selector(&css_sel, |_, original_selector| {
                            tcb.oob_recorder.control_flow_preventing_content_projection(
                                &tcb.id,
                                self.category,
                                &proj,
                                &self.component_name,
                                original_selector,
                                root,
                                tcb.host_preserve_whitespaces,
                            );
                        });
                    }
                    Node::Template(tpl) => {
                        let css_sel = create_css_selector_from_node(tpl);
                        let proj = ElementOrTemplate::Template(tpl.clone());
                        matcher.match_selector(&css_sel, |_, original_selector| {
                            tcb.oob_recorder.control_flow_preventing_content_projection(
                                &tcb.id,
                                self.category,
                                &proj,
                                &self.component_name,
                                original_selector,
                                root,
                                tcb.host_preserve_whitespaces,
                            );
                        });
                    }
                    _ => {}
                }
            }
        }

        None
    }
}
