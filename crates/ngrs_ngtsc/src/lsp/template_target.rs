//! 1:1 Rust port of `@angular/language-service/src/template_target.ts`.
//!
//! Traverses both `ngrs_compiler::render3::r3_ast::Node` (including `HostElement`, `@if`/`@for`/
//! `@switch`/`@defer`/`@let`, and `TwoWayBindingContext`) and the full
//! `ngrs_compiler::expression_parser::ast::AST` expression tree, plus maps template nodes to their
//! generated TypeScript nodes in `.ngtypecheck.ts` (`get_tcb_nodes_of_template_at_position`).

use ngrs_compiler::expression_parser::ast::{
    AST, AbsoluteSourceSpan, ParsedEventType,
};
use ngrs_compiler::render3::r3_ast::{self as t, Node};
use ngrs_compiler::render3::view::template::{ParseTemplateOptions, ParsedTemplate, parse_template};
use ngrs_compiler::util::ParseSourceSpan;
use tsrs_ast::{Node as TsNode, is_property_access_expression};
use tsrs_core::P;

use crate::typecheck::{FindOptions, find_first_matching_node};

// ============================================================================
// Upstream 1:1 `TemplateAstTarget` & `TargetContext` (`template_target.ts`)
// ============================================================================

/// Union of a template AST node or an expression AST node in a traversal path.
#[derive(Debug, Clone, PartialEq)]
pub enum AstOrTemplateNode {
    Template(Node),
    Expression(AST),
}

impl AstOrTemplateNode {
    /// Returns the `[start, end)` byte span of the key/name/source of this node
    /// (mirrors `getTextSpanOfNode` in `utils/index.ts`).
    pub fn key_or_name_span(&self) -> (usize, usize) {
        match self {
            Self::Template(node) => match node {
                Node::BoundAttribute(a) => (a.key_span.start.offset, a.key_span.end.offset),
                Node::BoundEvent(e) => (e.key_span.start.offset, e.key_span.end.offset),
                Node::TextAttribute(a) => a
                    .key_span
                    .as_ref()
                    .map(|s| (s.start.offset, s.end.offset))
                    .unwrap_or((a.source_span.start.offset, a.source_span.end.offset)),
                Node::Variable(v) => (v.key_span.start.offset, v.key_span.end.offset),
                Node::Reference(r) => (r.key_span.start.offset, r.key_span.end.offset),
                Node::LetDeclaration(l) => (l.name_span.start.offset, l.name_span.end.offset),
                Node::Element(el) => {
                    let s = el.start_source_span.start.offset + 1;
                    (s, s + el.name.len())
                }
                _ => {
                    let sp = node.source_span();
                    (sp.start.offset, sp.end.offset)
                }
            },
            Self::Expression(ast) => match ast {
                AST::PropertyRead(p) => (p.name_span.start, p.name_span.end),
                AST::SafePropertyRead(p) => (p.name_span.start, p.name_span.end),
                AST::BindingPipe(p) => (p.name_span.start, p.name_span.end),
                _ => {
                    let sp = ast.source_span();
                    (sp.start, sp.end)
                }
            },
        }
    }

    pub fn full_span(&self) -> (usize, usize) {
        match self {
            Self::Template(n) => get_span_including_end_tag(n),
            Self::Expression(a) => {
                let sp = a.source_span();
                (sp.start, sp.end)
            }
        }
    }
}

/// Specific contextual target at a cursor position inside a template or host binding.
///
/// Mirrors `TargetContext` in `@angular/language-service/src/template_target.ts`.
#[derive(Debug, Clone, PartialEq)]
pub enum TargetContext {
    RawExpression {
        node: AST,
        parents: Vec<AST>,
    },
    CallExpressionInArgContext {
        node: AST, // `AST::Call` or `AST::SafeCall`
    },
    RawTemplateNode {
        node: Node,
    },
    ElementInTagContext {
        node: Node, // `Node::Element` or `Node::Template`
    },
    ElementInBodyContext {
        node: Node, // `Node::Element` or `Node::Template`
    },
    AttributeInKeyContext {
        node: Node, // `TextAttribute` | `BoundAttribute` | `BoundEvent`
    },
    AttributeInValueContext {
        node: Node, // `TextAttribute` | `BoundAttribute` | `BoundEvent`
    },
    TwoWayBindingContext {
        attr: t::BoundAttribute,
        event: t::BoundEvent,
    },
}

impl TargetContext {
    /// Primary `AstOrTemplateNode` targeted at the cursor (uses `BoundAttribute` for two-way bindings,
    /// matching `QuickInfoBuilder` / `CompletionBuilder` in upstream Angular LS).
    pub fn primary_node(&self) -> AstOrTemplateNode {
        match self {
            Self::RawExpression { node, .. } | Self::CallExpressionInArgContext { node } => {
                AstOrTemplateNode::Expression(node.clone())
            }
            Self::RawTemplateNode { node }
            | Self::ElementInTagContext { node }
            | Self::ElementInBodyContext { node }
            | Self::AttributeInKeyContext { node }
            | Self::AttributeInValueContext { node } => AstOrTemplateNode::Template(node.clone()),
            Self::TwoWayBindingContext { attr, .. } => {
                AstOrTemplateNode::Template(Node::BoundAttribute(attr.clone()))
            }
        }
    }
}

/// Contextual information for a target position within a template or host element.
///
/// Mirrors `TemplateTarget` in `@angular/language-service/src/template_target.ts`.
#[derive(Debug, Clone)]
pub struct TemplateAstTarget {
    pub position: usize,
    pub context: TargetContext,
    pub template: Option<t::Template>,
    pub parent: Option<AstOrTemplateNode>,
    /// Full ancestor chain from root down to targeted node (used by Smart Selection, SignatureHelp, etc.).
    pub path: Vec<AstOrTemplateNode>,
}

#[derive(Debug, Clone, PartialEq)]
enum PathEntry {
    Node(AstOrTemplateNode),
    OutsideKeyValueMarker,
}

/// Resolves the exact `TemplateAstTarget` at `position` (`0`-based absolute byte offset in the file).
///
/// 1:1 port of `getTargetAtPosition` in `@angular/language-service/src/template_target.ts`.
pub fn get_target_at_position(nodes: &[Node], position: usize) -> Option<TemplateAstTarget> {
    let strict_path = visit_template_path(nodes, position);
    let candidate = strict_path.last()?.clone();

    let mut enclosing_template: Option<t::Template> = None;
    for item in strict_path.iter().rev().skip(1) {
        if let AstOrTemplateNode::Template(Node::Template(tpl)) = item {
            enclosing_template = Some(tpl.clone());
            break;
        }
    }

    let context = match &candidate {
        AstOrTemplateNode::Expression(ast) => match ast {
            AST::Call(call) if is_within_abs(position, call.argument_span) => {
                TargetContext::CallExpressionInArgContext { node: ast.clone() }
            }
            AST::SafeCall(call) if is_within_abs(position, call.argument_span) => {
                TargetContext::CallExpressionInArgContext { node: ast.clone() }
            }
            _ => {
                let mut parents: Vec<AST> = strict_path
                    .iter()
                    .filter_map(|p| match p {
                        AstOrTemplateNode::Expression(e) => Some(e.clone()),
                        AstOrTemplateNode::Template(_) => None,
                    })
                    .collect();
                let _ = parents.pop();
                TargetContext::RawExpression {
                    node: ast.clone(),
                    parents,
                }
            }
        },
        AstOrTemplateNode::Template(tmpl_node) => match tmpl_node {
            Node::Element(el) => {
                if is_within_tag_body(position, el) {
                    TargetContext::ElementInBodyContext {
                        node: tmpl_node.clone(),
                    }
                } else {
                    TargetContext::ElementInTagContext {
                        node: tmpl_node.clone(),
                    }
                }
            }
            Node::BoundAttribute(attr) => {
                if is_within_parse_span(position, &attr.key_span) {
                    TargetContext::AttributeInKeyContext {
                        node: tmpl_node.clone(),
                    }
                } else {
                    TargetContext::AttributeInValueContext {
                        node: tmpl_node.clone(),
                    }
                }
            }
            Node::BoundEvent(ev) => {
                if strict_path.len() >= 2
                    && let AstOrTemplateNode::Template(Node::BoundAttribute(prev_attr)) =
                        &strict_path[strict_path.len() - 2]
                    && ev.name == format!("{}Change", prev_attr.name)
                {
                    TargetContext::TwoWayBindingContext {
                        attr: prev_attr.clone(),
                        event: ev.clone(),
                    }
                } else if is_within_parse_span(position, &ev.key_span) {
                    TargetContext::AttributeInKeyContext {
                        node: tmpl_node.clone(),
                    }
                } else {
                    TargetContext::AttributeInValueContext {
                        node: tmpl_node.clone(),
                    }
                }
            }
            Node::TextAttribute(attr) => {
                if let Some(ks) = &attr.key_span {
                    if is_within_parse_span(position, ks) {
                        TargetContext::AttributeInKeyContext {
                            node: tmpl_node.clone(),
                        }
                    } else {
                        TargetContext::AttributeInValueContext {
                            node: tmpl_node.clone(),
                        }
                    }
                } else {
                    TargetContext::RawTemplateNode {
                        node: tmpl_node.clone(),
                    }
                }
            }
            _ => TargetContext::RawTemplateNode {
                node: tmpl_node.clone(),
            },
        },
    };

    let parent = if matches!(context, TargetContext::TwoWayBindingContext { .. }) {
        strict_path.len().checked_sub(3).map(|i| strict_path[i].clone())
    } else {
        strict_path.len().checked_sub(2).map(|i| strict_path[i].clone())
    };

    Some(TemplateAstTarget {
        position,
        context,
        template: enclosing_template,
        parent,
        path: strict_path,
    })
}

/// Maps `position` in `template_nodes` to the corresponding generated TypeScript AST nodes in `tcb`.
///
/// 1:1 port of `getTcbNodesOfTemplateAtPosition` in `@angular/language-service/src/template_target.ts`.
pub fn get_tcb_nodes_of_template_at_position(
    template_nodes: &[Node],
    position: usize,
    tcb: P<TsNode>,
) -> Option<Vec<P<TsNode>>> {
    let target = get_target_at_position(template_nodes, position)?;
    let mut tcb_nodes = Vec::new();
    let any_node = |_: P<TsNode>| true;

    match &target.context {
        TargetContext::RawExpression { node, .. } => match node {
            AST::PropertyRead(pr) => {
                if let Some(pa) = find_first_matching_node(
                    tcb,
                    &FindOptions::new(is_property_access_expression).with_span(pr.name_span),
                ) {
                    tcb_nodes.push(pa.as_property_access_expression().name());
                } else if let Some(n) =
                    find_first_matching_node(tcb, &FindOptions::new(any_node).with_span(pr.source_span))
                {
                    tcb_nodes.push(n);
                }
            }
            AST::SafePropertyRead(pr) => {
                if let Some(pa) = find_first_matching_node(
                    tcb,
                    &FindOptions::new(is_property_access_expression).with_span(pr.name_span),
                ) {
                    tcb_nodes.push(pa.as_property_access_expression().name());
                } else if let Some(n) =
                    find_first_matching_node(tcb, &FindOptions::new(any_node).with_span(pr.source_span))
                {
                    tcb_nodes.push(n);
                }
            }
            other => {
                if let Some(n) = find_first_matching_node(
                    tcb,
                    &FindOptions::new(any_node).with_span(other.source_span()),
                ) {
                    tcb_nodes.push(n);
                }
            }
        },
        TargetContext::CallExpressionInArgContext { node } => {
            if let Some(n) = find_first_matching_node(
                tcb,
                &FindOptions::new(any_node).with_span(node.source_span()),
            ) {
                tcb_nodes.push(n);
            }
        }
        TargetContext::TwoWayBindingContext { attr, event } => {
            if let Some(n1) = find_first_matching_node(
                tcb,
                &FindOptions::new(any_node).with_span(&attr.source_span),
            ) {
                tcb_nodes.push(n1);
            }
            if let Some(n2) = find_first_matching_node(
                tcb,
                &FindOptions::new(any_node).with_span(&event.source_span),
            ) {
                tcb_nodes.push(n2);
            }
        }
        TargetContext::RawTemplateNode { node }
        | TargetContext::ElementInTagContext { node }
        | TargetContext::ElementInBodyContext { node }
        | TargetContext::AttributeInKeyContext { node }
        | TargetContext::AttributeInValueContext { node } => {
            if let Some(n) = find_first_matching_node(
                tcb,
                &FindOptions::new(any_node).with_span(node.source_span()),
            ) {
                tcb_nodes.push(n);
            }
        }
    }

    Some(tcb_nodes)
}

fn visit_template_path(nodes: &[Node], position: usize) -> Vec<AstOrTemplateNode> {
    let mut path: Vec<PathEntry> = Vec::new();
    for node in nodes {
        visit_tmpl_node(node, position, &mut path);
    }

    let matched_outside_kv = path
        .iter()
        .any(|p| matches!(p, PathEntry::OutsideKeyValueMarker));
    let strict_path: Vec<AstOrTemplateNode> = path
        .into_iter()
        .filter_map(|p| match p {
            PathEntry::Node(n) => Some(n),
            PathEntry::OutsideKeyValueMarker => None,
        })
        .collect();

    if matched_outside_kv
        && matches!(
            strict_path.last(),
            Some(AstOrTemplateNode::Template(
                Node::Element(_) | Node::Template(_)
            ))
        )
    {
        return Vec::new();
    }
    strict_path
}

fn visit_tmpl_node(node: &Node, position: usize, path: &mut Vec<PathEntry>) {
    if !is_within_node(position, node) {
        return;
    }

    let within_key_of_last = path.last().is_some_and(|entry| match entry {
        PathEntry::Node(AstOrTemplateNode::Template(last_node)) => {
            node_key_span(last_node).is_some_and(|ks| is_within_parse_span(position, ks))
        }
        _ => false,
    });
    let within_key_of_curr = node_key_span(node).is_some_and(|ks| is_within_parse_span(position, ks));
    if within_key_of_last && !within_key_of_curr {
        return;
    }

    if let Some(PathEntry::Node(AstOrTemplateNode::Template(Node::UnknownBlock(ub)))) = path.last()
        && is_within_parse_span(position, &ub.name_span)
    {
        return;
    }

    if has_key_and_value_spans(node) && !is_within_key_or_value(position, node) {
        path.push(PathEntry::OutsideKeyValueMarker);
        return;
    }

    if let Node::HostElement(host) = node {
        path.push(PathEntry::Node(AstOrTemplateNode::Template(node.clone())));
        for b in &host.bindings {
            visit_tmpl_node(&Node::BoundAttribute(b.clone()), position, path);
        }
        for l in &host.listeners {
            visit_tmpl_node(&Node::BoundEvent(l.clone()), position, path);
        }
        return;
    }

    path.push(PathEntry::Node(AstOrTemplateNode::Template(node.clone())));

    match node {
        Node::Element(el) => {
            let self_entry = PathEntry::Node(AstOrTemplateNode::Template(node.clone()));
            for a in &el.attributes {
                visit_tmpl_node(&Node::TextAttribute(a.clone()), position, path);
            }
            for i in &el.inputs {
                visit_tmpl_node(&Node::BoundAttribute(i.clone()), position, path);
            }
            if path.last() != Some(&self_entry)
                && !matches!(
                    path.last(),
                    Some(PathEntry::Node(AstOrTemplateNode::Template(
                        Node::BoundAttribute(_)
                    )))
                )
            {
                return;
            }
            for o in &el.outputs {
                visit_tmpl_node(&Node::BoundEvent(o.clone()), position, path);
            }
            for r in &el.references {
                visit_tmpl_node(&Node::Reference(r.clone()), position, path);
            }
            if path.last() != Some(&self_entry) {
                return;
            }
            for c in &el.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::Template(tpl) => {
            let self_entry = PathEntry::Node(AstOrTemplateNode::Template(node.clone()));
            for a in &tpl.attributes {
                visit_tmpl_node(&Node::TextAttribute(a.clone()), position, path);
            }
            for i in &tpl.inputs {
                visit_tmpl_node(&Node::BoundAttribute(i.clone()), position, path);
            }
            if path.last() != Some(&self_entry)
                && !matches!(
                    path.last(),
                    Some(PathEntry::Node(AstOrTemplateNode::Template(
                        Node::BoundAttribute(_)
                    )))
                )
            {
                return;
            }
            for o in &tpl.outputs {
                visit_tmpl_node(&Node::BoundEvent(o.clone()), position, path);
            }
            for ta in &tpl.template_attrs {
                match ta {
                    t::TemplateAttr::Text(a) => {
                        visit_tmpl_node(&Node::TextAttribute(a.clone()), position, path);
                    }
                    t::TemplateAttr::Bound(a) => {
                        visit_tmpl_node(&Node::BoundAttribute(a.clone()), position, path);
                    }
                }
            }
            for r in &tpl.references {
                visit_tmpl_node(&Node::Reference(r.clone()), position, path);
            }
            for v in &tpl.variables {
                visit_tmpl_node(&Node::Variable(v.clone()), position, path);
            }
            if path.last() != Some(&self_entry) {
                return;
            }
            for c in &tpl.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::Content(content) => {
            for a in &content.attributes {
                visit_tmpl_node(&Node::TextAttribute(a.clone()), position, path);
            }
            for c in &content.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::ContentBlock(cb) => {
            for v in &cb.variables {
                visit_tmpl_node(&Node::Variable(v.clone()), position, path);
            }
            for c in &cb.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::BoundAttribute(attr) => {
            if attr.value_span.is_some() {
                visit_expr(&attr.value.ast, position, path);
            }
        }
        Node::BoundEvent(ev) => {
            if ev.r#type != ParsedEventType::TwoWay {
                visit_expr(&ev.handler.ast, position, path);
            }
        }
        Node::BoundText(bt) => {
            visit_expr(&bt.value.ast, position, path);
        }
        Node::Icu(icu) => {
            for bt in icu.vars.values() {
                visit_tmpl_node(&Node::BoundText(bt.clone()), position, path);
            }
            for ph in icu.placeholders.values() {
                match ph {
                    t::IcuPlaceholderValue::Text(tx) => {
                        visit_tmpl_node(&Node::Text(tx.clone()), position, path);
                    }
                    t::IcuPlaceholderValue::BoundText(bt) => {
                        visit_tmpl_node(&Node::BoundText(bt.clone()), position, path);
                    }
                }
            }
        }
        Node::DeferredBlock(def) => {
            for tr in def.hydrate_triggers.ordered_triggers() {
                visit_tmpl_node(&Node::DeferredTrigger(tr), position, path);
            }
            for tr in def.triggers.ordered_triggers() {
                visit_tmpl_node(&Node::DeferredTrigger(tr), position, path);
            }
            for tr in def.prefetch_triggers.ordered_triggers() {
                visit_tmpl_node(&Node::DeferredTrigger(tr), position, path);
            }
            for c in &def.children {
                visit_tmpl_node(c, position, path);
            }
            if let Some(p) = &def.placeholder {
                visit_tmpl_node(&Node::DeferredBlockPlaceholder(p.clone()), position, path);
            }
            if let Some(l) = &def.loading {
                visit_tmpl_node(&Node::DeferredBlockLoading(l.clone()), position, path);
            }
            if let Some(e) = &def.error {
                visit_tmpl_node(&Node::DeferredBlockError(e.clone()), position, path);
            }
        }
        Node::DeferredBlockPlaceholder(b) => {
            for c in &b.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::DeferredBlockLoading(b) => {
            for c in &b.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::DeferredBlockError(b) => {
            for c in &b.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::DeferredTrigger(tr) => match tr {
            t::DeferredTrigger::Bound(bt) => visit_expr(&bt.value.ast, position, path),
            t::DeferredTrigger::Viewport(vt) => {
                if let Some(opts) = &vt.options {
                    visit_expr(&AST::LiteralMap(opts.clone()), position, path);
                }
            }
            _ => {}
        },
        Node::SwitchBlock(sw) => {
            visit_expr(&sw.expression.ast, position, path);
            for g in &sw.groups {
                visit_tmpl_node(&Node::SwitchBlockCaseGroup(g.clone()), position, path);
            }
            for ub in &sw.unknown_blocks {
                visit_tmpl_node(&Node::UnknownBlock(ub.clone()), position, path);
            }
            if let Some(ec) = &sw.exhaustive_check {
                visit_tmpl_node(&Node::SwitchExhaustiveCheck(ec.clone()), position, path);
            }
        }
        Node::SwitchBlockCaseGroup(grp) => {
            for cs in &grp.cases {
                visit_tmpl_node(&Node::SwitchBlockCase(cs.clone()), position, path);
            }
            for c in &grp.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::SwitchBlockCase(cs) => {
            if let Some(expr) = &cs.expression {
                visit_expr(&expr.ast, position, path);
            }
        }
        Node::SwitchExhaustiveCheck(ec) => {
            if let Some(expr) = &ec.expression {
                visit_expr(&expr.ast, position, path);
            }
        }
        Node::ForLoopBlock(fl) => {
            visit_tmpl_node(&Node::Variable(fl.item.clone()), position, path);
            for cv in &fl.context_variables {
                visit_tmpl_node(&Node::Variable(cv.clone()), position, path);
            }
            visit_expr(&fl.expression.ast, position, path);
            if let Some(tb) = &fl.track_by {
                visit_expr(&tb.ast, position, path);
            }
            for c in &fl.children {
                visit_tmpl_node(c, position, path);
            }
            if let Some(emp) = &fl.empty {
                visit_tmpl_node(&Node::ForLoopBlockEmpty(emp.clone()), position, path);
            }
        }
        Node::ForLoopBlockEmpty(emp) => {
            for c in &emp.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::IfBlock(ifb) => {
            for br in &ifb.branches {
                visit_tmpl_node(&Node::IfBlockBranch(br.clone()), position, path);
            }
        }
        Node::IfBlockBranch(br) => {
            if let Some(expr) = &br.expression {
                visit_expr(&expr.ast, position, path);
            }
            if let Some(alias) = &br.expression_alias {
                visit_tmpl_node(&Node::Variable(alias.clone()), position, path);
            }
            for c in &br.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::BoundaryBlock(bb) => {
            for c in &bb.children {
                visit_tmpl_node(c, position, path);
            }
            for eb in &bb.error_blocks {
                visit_tmpl_node(&Node::BoundaryErrorBlock(eb.clone()), position, path);
            }
        }
        Node::BoundaryErrorBlock(eb) => {
            for cv in &eb.context_variables {
                visit_tmpl_node(&Node::Variable(cv.clone()), position, path);
            }
            if let Some(expr) = &eb.expression {
                visit_expr(expr, position, path);
            }
            for c in &eb.children {
                visit_tmpl_node(c, position, path);
            }
        }
        Node::LetDeclaration(ld) => {
            visit_expr(&ld.value.ast, position, path);
        }
        Node::Comment(_)
        | Node::Text(_)
        | Node::TextAttribute(_)
        | Node::Variable(_)
        | Node::Reference(_)
        | Node::UnknownBlock(_)
        | Node::HostElement(_) => {}
    }
}

/// Recursively traverses all `ngrs_compiler::expression_parser::ast::AST` nodes containing `position`.
fn visit_expr(expr: &AST, position: usize, path: &mut Vec<PathEntry>) {
    if matches!(expr, AST::ImplicitReceiver(_) | AST::ThisReceiver(_)) {
        return;
    }
    if !is_within_abs(position, expr.source_span()) {
        return;
    }
    path.push(PathEntry::Node(AstOrTemplateNode::Expression(expr.clone())));

    match expr {
        AST::Chain(c) => {
            for e in &c.expressions {
                visit_expr(e, position, path);
            }
        }
        AST::Conditional(c) => {
            visit_expr(&c.condition, position, path);
            visit_expr(&c.true_exp, position, path);
            visit_expr(&c.false_exp, position, path);
        }
        AST::PropertyRead(p) => {
            visit_expr(&p.receiver, position, path);
        }
        AST::SafePropertyRead(p) => {
            visit_expr(&p.receiver, position, path);
        }
        AST::KeyedRead(k) => {
            visit_expr(&k.receiver, position, path);
            visit_expr(&k.key, position, path);
        }
        AST::SafeKeyedRead(k) => {
            visit_expr(&k.receiver, position, path);
            visit_expr(&k.key, position, path);
        }
        AST::BindingPipe(bp) => {
            visit_expr(&bp.exp, position, path);
            for arg in &bp.args {
                visit_expr(arg, position, path);
            }
        }
        AST::LiteralArray(arr) => {
            for e in &arr.expressions {
                visit_expr(e, position, path);
            }
        }
        AST::SpreadElement(sp) => {
            visit_expr(&sp.expression, position, path);
        }
        AST::LiteralMap(map) => {
            for v in &map.values {
                visit_expr(v, position, path);
            }
        }
        AST::Interpolation(interp) => {
            for e in &interp.expressions {
                visit_expr(e, position, path);
            }
        }
        AST::Binary(bin) => {
            visit_expr(&bin.left, position, path);
            visit_expr(&bin.right, position, path);
        }
        AST::Unary(un) => {
            visit_expr(&un.expr, position, path);
        }
        AST::PrefixNot(pn) => {
            visit_expr(&pn.expression, position, path);
        }
        AST::TypeofExpression(te) => {
            visit_expr(&te.expression, position, path);
        }
        AST::VoidExpression(ve) => {
            visit_expr(&ve.expression, position, path);
        }
        AST::NonNullAssert(nn) => {
            visit_expr(&nn.expression, position, path);
        }
        AST::Call(call) => {
            visit_expr(&call.receiver, position, path);
            for arg in &call.args {
                visit_expr(arg, position, path);
            }
        }
        AST::SafeCall(call) => {
            visit_expr(&call.receiver, position, path);
            for arg in &call.args {
                visit_expr(arg, position, path);
            }
        }
        AST::TaggedTemplateLiteral(tt) => {
            visit_expr(&tt.tag, position, path);
            for e in &tt.template.expressions {
                visit_expr(e, position, path);
            }
        }
        AST::TemplateLiteral(tl) => {
            for e in &tl.expressions {
                visit_expr(e, position, path);
            }
        }
        AST::ParenthesizedExpression(pe) => {
            visit_expr(&pe.expression, position, path);
        }
        AST::ArrowFunction(af) => {
            visit_expr(&af.body, position, path);
        }
        AST::EmptyExpr(_)
        | AST::ImplicitReceiver(_)
        | AST::ThisReceiver(_)
        | AST::LiteralPrimitive(_)
        | AST::TemplateLiteralElement(_)
        | AST::RegularExpressionLiteral(_) => {}
    }
}

#[inline]
pub fn is_within_abs(position: usize, span: AbsoluteSourceSpan) -> bool {
    position >= span.start && position <= span.end
}

#[inline]
pub fn is_within_parse_span(position: usize, span: &ParseSourceSpan) -> bool {
    position >= span.start.offset && position <= span.end.offset
}

pub fn get_span_including_end_tag(node: &Node) -> (usize, usize) {
    let sp = node.source_span();
    let start = sp.start.offset;
    let mut end = sp.end.offset;
    match node {
        Node::Element(el) => {
            if let Some(end_sp) = &el.end_source_span {
                end = end_sp.end.offset;
            } else if let Some(last_child) = el.children.last() {
                end = get_span_including_end_tag(last_child).1;
            }
        }
        Node::Template(tpl) => {
            if let Some(end_sp) = &tpl.end_source_span {
                end = end_sp.end.offset;
            } else if let Some(last_child) = tpl.children.last() {
                end = get_span_including_end_tag(last_child).1;
            }
        }
        _ => {}
    }
    (start, end)
}

fn is_within_node(position: usize, node: &Node) -> bool {
    if let Node::HostElement(host) = node {
        return host
            .bindings
            .iter()
            .any(|b| is_within_parse_span(position, &b.source_span))
            || host
                .listeners
                .iter()
                .any(|l| is_within_parse_span(position, &l.source_span));
    }
    let (start, end) = get_span_including_end_tag(node);
    position >= start && position <= end
}

fn is_within_tag_body(position: usize, el: &t::Element) -> bool {
    let tag_end_pos = el.source_span.start.offset + 1 + el.name.len();
    position > tag_end_pos
}

fn node_key_span(node: &Node) -> Option<&ParseSourceSpan> {
    match node {
        Node::BoundAttribute(a) => Some(&a.key_span),
        Node::BoundEvent(e) => Some(&e.key_span),
        Node::TextAttribute(a) => a.key_span.as_ref(),
        Node::Variable(v) => Some(&v.key_span),
        Node::Reference(r) => Some(&r.key_span),
        _ => None,
    }
}

fn has_key_and_value_spans(node: &Node) -> bool {
    node_key_span(node).is_some()
}

fn is_within_key_or_value(position: usize, node: &Node) -> bool {
    match node {
        Node::BoundAttribute(a) => {
            is_within_parse_span(position, &a.key_span)
                || a.value_span
                    .as_ref()
                    .is_some_and(|vs| is_within_parse_span(position, vs))
        }
        Node::BoundEvent(e) => {
            is_within_parse_span(position, &e.key_span)
                || is_within_parse_span(position, &e.handler_span)
        }
        Node::TextAttribute(a) => {
            a.key_span
                .as_ref()
                .is_some_and(|ks| is_within_parse_span(position, ks))
                || a.value_span
                    .as_ref()
                    .is_some_and(|vs| is_within_parse_span(position, vs))
        }
        Node::Variable(v) => {
            is_within_parse_span(position, &v.key_span)
                || v.value_span
                    .as_ref()
                    .is_some_and(|vs| is_within_parse_span(position, vs))
        }
        Node::Reference(r) => {
            is_within_parse_span(position, &r.key_span)
                || r.value_span
                    .as_ref()
                    .is_some_and(|vs| is_within_parse_span(position, vs))
        }
        _ => true,
    }
}

// ============================================================================
// Standalone / Syntax-Only Template Helpers (Fallback & Editor Features)
// ============================================================================

#[derive(Debug, Clone)]
pub struct TemplateRegion {
    pub template_text: String,
    /// Byte offset of `template_text` inside the host document (`0` for `.html`, >0 for inline `.ts`).
    pub host_offset: usize,
    pub is_inline_ts: bool,
}

#[derive(Debug, Clone)]
pub struct LocalTemplateVar {
    pub name: String,
    pub kind_label: String,
    pub offset_in_template: usize,
}

#[derive(Debug, Clone)]
pub enum TargetKind {
    ElementTag { tag_name: String },
    BoundAttributeName { element_tag: String, attr_name: String },
    BoundEventName { element_tag: String, event_name: String },
    TextAttributeName { element_tag: String, attr_name: String },
    PipeName { pipe_name: String },
    Expression {
        ident: String,
        receiver: Option<String>,
        enclosing_tag: Option<String>,
    },
    ControlFlow,
    Generic { enclosing_tag: Option<String> },
}

#[derive(Debug, Clone)]
pub struct TemplateTarget {
    pub region: TemplateRegion,
    pub parsed: ParsedTemplate,
    pub offset_in_template: usize,
    pub kind: TargetKind,
    pub locals_in_scope: Vec<LocalTemplateVar>,
}

/// Extracts the active Angular template region containing `doc_offset` (works for both `.html`
/// files and inline `template: \`...\`` / `template: '...'` inside `.ts` component files).
pub fn find_template_region(
    abs_path: &str,
    doc_text: &str,
    doc_offset: usize,
) -> Option<TemplateRegion> {
    let ext = std::path::Path::new(abs_path).extension();
    if ext.is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm")) {
        return Some(TemplateRegion {
            template_text: doc_text.to_owned(),
            host_offset: 0,
            is_inline_ts: false,
        });
    }
    if !ext.is_some_and(|e| e.eq_ignore_ascii_case("ts")) || !doc_text.contains("template") {
        return None;
    }

    let bytes = doc_text.as_bytes();
    let mut search_from = 0usize;
    while let Some(rel_idx) = doc_text[search_from..].find("template") {
        let idx = search_from + rel_idx;
        search_from = idx + 8;
        if doc_text[idx..].starts_with("templateUrl") {
            continue;
        }
        let after = &doc_text[idx + 8..];
        let trimmed = after.trim_start();
        let Some(after_colon) = trimmed.strip_prefix(':') else {
            continue;
        };
        let after_ws = after_colon.trim_start();
        let Some(quote_ch) = after_ws.chars().next() else {
            continue;
        };
        if quote_ch != '`' && quote_ch != '\'' && quote_ch != '"' {
            continue;
        }
        let content_start = doc_text.len() - after_ws.len() + quote_ch.len_utf8();
        let mut i = content_start;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == quote_ch as u8 {
                if doc_offset >= content_start && doc_offset <= i {
                    return Some(TemplateRegion {
                        template_text: doc_text[content_start..i].to_owned(),
                        host_offset: content_start,
                        is_inline_ts: true,
                    });
                }
                search_from = i + 1;
                break;
            }
            i += 1;
        }
    }
    None
}

/// Extracts all inline `template: \`...\`` regions in a `.ts` file (supporting multiple `@Component`s).
pub fn find_all_template_regions(abs_path: &str, doc_text: &str) -> Vec<TemplateRegion> {
    let ext = std::path::Path::new(abs_path).extension();
    if ext.is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm")) {
        return vec![TemplateRegion {
            template_text: doc_text.to_owned(),
            host_offset: 0,
            is_inline_ts: false,
        }];
    }
    let mut regions = Vec::new();
    if !ext.is_some_and(|e| e.eq_ignore_ascii_case("ts")) || !doc_text.contains("template") {
        return regions;
    }

    let bytes = doc_text.as_bytes();
    let mut search_from = 0usize;
    while let Some(rel_idx) = doc_text[search_from..].find("template") {
        let idx = search_from + rel_idx;
        search_from = idx + 8;
        if doc_text[idx..].starts_with("templateUrl") {
            continue;
        }
        let after = &doc_text[idx + 8..];
        let trimmed = after.trim_start();
        let Some(after_colon) = trimmed.strip_prefix(':') else {
            continue;
        };
        let after_ws = after_colon.trim_start();
        let Some(quote_ch) = after_ws.chars().next() else {
            continue;
        };
        if quote_ch != '`' && quote_ch != '\'' && quote_ch != '"' {
            continue;
        }
        let content_start = doc_text.len() - after_ws.len() + quote_ch.len_utf8();
        let mut i = content_start;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == quote_ch as u8 {
                regions.push(TemplateRegion {
                    template_text: doc_text[content_start..i].to_owned(),
                    host_offset: content_start,
                    is_inline_ts: true,
                });
                search_from = i + 1;
                break;
            }
            i += 1;
        }
    }
    regions
}

pub fn parse_lsp_template(template_text: &str, url: &str) -> ParsedTemplate {
    parse_template(
        template_text,
        url,
        ParseTemplateOptions {
            always_attempt_html_to_r3_ast_conversion: Some(true),
            enable_block_syntax: Some(true),
            enable_let_syntax: Some(true),
            collect_comment_nodes: Some(true),
            ..Default::default()
        },
    )
}

pub fn resolve_template_target(
    abs_path: &str,
    doc_text: &str,
    doc_offset: usize,
) -> Option<TemplateTarget> {
    let region = find_template_region(abs_path, doc_text, doc_offset)?;
    let offset = doc_offset
        .saturating_sub(region.host_offset)
        .min(region.template_text.len());
    let parsed = parse_lsp_template(&region.template_text, abs_path);
    let ast_target = get_target_at_position(&parsed.nodes, offset);

    let mut locals = Vec::new();
    let mut enclosing_tag: Option<String> = None;
    collect_locals_and_enclosing_tag(&parsed.nodes, offset, &mut locals, &mut enclosing_tag);

    let kind = if let Some(t) = &ast_target {
        match &t.context {
            TargetContext::ElementInTagContext {
                node: Node::Element(el),
            } => Some(TargetKind::ElementTag {
                tag_name: el.name.clone(),
            }),
            TargetContext::AttributeInKeyContext { node } => match node {
                Node::BoundAttribute(inp) => Some(TargetKind::BoundAttributeName {
                    element_tag: enclosing_tag.clone().unwrap_or_default(),
                    attr_name: inp.name.clone(),
                }),
                Node::BoundEvent(ev) => Some(TargetKind::BoundEventName {
                    element_tag: enclosing_tag.clone().unwrap_or_default(),
                    event_name: ev.name.clone(),
                }),
                Node::TextAttribute(ta) => Some(TargetKind::TextAttributeName {
                    element_tag: enclosing_tag.clone().unwrap_or_default(),
                    attr_name: ta.name.clone(),
                }),
                _ => None,
            },
            TargetContext::TwoWayBindingContext { attr, .. } => {
                Some(TargetKind::BoundAttributeName {
                    element_tag: enclosing_tag.clone().unwrap_or_default(),
                    attr_name: attr.name.clone(),
                })
            }
            TargetContext::RawExpression {
                node: AST::BindingPipe(bp),
                ..
            } if is_within_abs(offset, bp.name_span) => Some(TargetKind::PipeName {
                pipe_name: bp.name.clone(),
            }),
            TargetContext::RawTemplateNode {
                node: Node::UnknownBlock(_),
            } => Some(TargetKind::ControlFlow),
            _ => None,
        }
    } else {
        None
    }
    .unwrap_or_else(|| classify_from_text(&region.template_text, offset, enclosing_tag));

    Some(TemplateTarget {
        region,
        parsed,
        offset_in_template: offset,
        kind,
        locals_in_scope: locals,
    })
}

fn collect_locals_and_enclosing_tag(
    nodes: &[Node],
    offset: usize,
    locals: &mut Vec<LocalTemplateVar>,
    enclosing_tag: &mut Option<String>,
) {
    for node in nodes {
        match node {
            Node::LetDeclaration(ld) => {
                if ld.source_span.start.offset <= offset {
                    locals.push(LocalTemplateVar {
                        name: ld.name.clone(),
                        kind_label: "@let variable".to_owned(),
                        offset_in_template: ld.name_span.start.offset,
                    });
                }
            }
            Node::Reference(r) => {
                locals.push(LocalTemplateVar {
                    name: r.name.clone(),
                    kind_label: format!("#{} template ref", r.name),
                    offset_in_template: r.source_span.start.offset,
                });
            }
            Node::Element(el) => {
                for r in &el.references {
                    locals.push(LocalTemplateVar {
                        name: r.name.clone(),
                        kind_label: format!("#{} ({})", r.name, el.name),
                        offset_in_template: r.source_span.start.offset,
                    });
                }
                let (s, e) = get_span_including_end_tag(node);
                if offset >= s && offset <= e {
                    *enclosing_tag = Some(el.name.clone());
                    collect_locals_and_enclosing_tag(&el.children, offset, locals, enclosing_tag);
                }
            }
            Node::ForLoopBlock(fl) => {
                if is_within_parse_span(offset, &fl.source_span) {
                    locals.push(LocalTemplateVar {
                        name: fl.item.name.clone(),
                        kind_label: "@for item".to_owned(),
                        offset_in_template: fl.item.source_span.start.offset,
                    });
                    for v in &fl.context_variables {
                        locals.push(LocalTemplateVar {
                            name: v.name.clone(),
                            kind_label: format!("@for {}", v.value),
                            offset_in_template: v.source_span.start.offset,
                        });
                    }
                    collect_locals_and_enclosing_tag(&fl.children, offset, locals, enclosing_tag);
                    if let Some(empty) = &fl.empty {
                        collect_locals_and_enclosing_tag(
                            &empty.children,
                            offset,
                            locals,
                            enclosing_tag,
                        );
                    }
                }
            }
            Node::IfBlock(ifb) => {
                if is_within_parse_span(offset, &ifb.source_span) {
                    for br in &ifb.branches {
                        if is_within_parse_span(offset, &br.source_span) {
                            if let Some(alias) = &br.expression_alias {
                                locals.push(LocalTemplateVar {
                                    name: alias.name.clone(),
                                    kind_label: "@if alias".to_owned(),
                                    offset_in_template: alias.source_span.start.offset,
                                });
                            }
                            collect_locals_and_enclosing_tag(
                                &br.children,
                                offset,
                                locals,
                                enclosing_tag,
                            );
                        }
                    }
                }
            }
            Node::SwitchBlock(sw) => {
                if is_within_parse_span(offset, &sw.source_span) {
                    for grp in &sw.groups {
                        collect_locals_and_enclosing_tag(
                            &grp.children,
                            offset,
                            locals,
                            enclosing_tag,
                        );
                    }
                }
            }
            Node::DeferredBlock(def) => {
                if is_within_parse_span(offset, &def.source_span) {
                    collect_locals_and_enclosing_tag(&def.children, offset, locals, enclosing_tag);
                    if let Some(p) = &def.placeholder {
                        collect_locals_and_enclosing_tag(
                            &p.children,
                            offset,
                            locals,
                            enclosing_tag,
                        );
                    }
                    if let Some(l) = &def.loading {
                        collect_locals_and_enclosing_tag(
                            &l.children,
                            offset,
                            locals,
                            enclosing_tag,
                        );
                    }
                    if let Some(e) = &def.error {
                        collect_locals_and_enclosing_tag(
                            &e.children,
                            offset,
                            locals,
                            enclosing_tag,
                        );
                    }
                }
            }
            Node::Template(tpl) => {
                let (s, e) = get_span_including_end_tag(node);
                if offset >= s && offset <= e {
                    for v in &tpl.variables {
                        locals.push(LocalTemplateVar {
                            name: v.name.clone(),
                            kind_label: "let variable".to_owned(),
                            offset_in_template: v.source_span.start.offset,
                        });
                    }
                    collect_locals_and_enclosing_tag(&tpl.children, offset, locals, enclosing_tag);
                }
            }
            _ => {}
        }
    }
}

fn classify_from_text(text: &str, offset: usize, enclosing_tag: Option<String>) -> TargetKind {
    let prefix = &text[..offset.min(text.len())];
    let trimmed = prefix.trim_end();
    if trimmed.ends_with('@') {
        return TargetKind::ControlFlow;
    }

    if let Some((ident, receiver)) = extract_ident_and_receiver_at(text, offset) {
        let before_ident = prefix
            .trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            .trim_end();
        if before_ident.ends_with('|') && !before_ident.ends_with("||") {
            return TargetKind::PipeName { pipe_name: ident };
        }
        return TargetKind::Expression {
            ident,
            receiver,
            enclosing_tag,
        };
    }

    TargetKind::Generic { enclosing_tag }
}

pub fn extract_ident_and_receiver_at(
    text: &str,
    offset: usize,
) -> Option<(String, Option<String>)> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut pos = offset.min(bytes.len().saturating_sub(1));
    let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'-';
    if !is_id(bytes[pos]) {
        if pos > 0 && is_id(bytes[pos - 1]) {
            pos -= 1;
        } else {
            return None;
        }
    }
    let mut start = pos;
    while start > 0 && is_id(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = pos;
    while end + 1 < bytes.len() && is_id(bytes[end + 1]) {
        end += 1;
    }
    let ident = text[start..=end].to_owned();

    let before = text[..start].trim_end();
    let receiver = if let Some(before_dot) = before.strip_suffix('.') {
        let b2 = before_dot.trim_end_matches(['?', '!', ')', '(']);
        let r_start = b2
            .rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$')
            .map(|i| i + 1)
            .unwrap_or(0);
        let rec = &b2[r_start..];
        if rec.is_empty() {
            None
        } else {
            Some(rec.to_owned())
        }
    } else {
        None
    };

    Some((ident, receiver))
}

/// Helper for callers walking `r3_ast::Node` children.
pub fn element_children(el: &t::Element) -> &[Node] {
    &el.children
}
