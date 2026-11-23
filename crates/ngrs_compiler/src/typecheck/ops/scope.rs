//! Port of `@angular/compiler/src/typecheck/ops/scope.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/scope.ts`

use indexmap::{IndexMap, IndexSet};
use rustc_hash::FxHashMap;

use crate::directive_matching::CssSelector;
use crate::expression_parser::ast::AST;
use crate::ml_parser::tags::{is_ng_template, split_ns_name};
use crate::render3::r3_ast::{
    BoundaryErrorBlock, BoundAttribute, BoundEvent, DeferredBlock, DeferredBlockTriggers,
    DeferredTrigger, Element, ForLoopBlock, HostElement, HoverDeferredTrigger, Icu,
    IcuPlaceholderValue, IfBlockBranch, InteractionDeferredTrigger, LetDeclaration, Node,
    Reference, Template, Variable, ViewportDeferredTrigger,
};
use crate::render3::view::t2_api::{
    DirectiveOwner, MatchSource, ReferenceTarget, TemplateEntity,
};
use crate::util::ParseSourceSpan;

use crate::typecheck::api::{TcbDiagnosticBehavior, TcbDirectiveMetadata};
use crate::typecheck::oob::{ElementOrTemplate, ReferenceDeferredTrigger};

use super::base::{CircularFallback, TcbOp};
use super::boundary::TcbBoundaryOp;
use super::codegen::TcbExpr;
use super::completions::TcbComponentContextCompletionOp;
use super::content_projection::TcbControlFlowContentProjectionOp;
use super::context::Context;
use super::directive_constructor::TcbDirectiveCtorOp;
use super::directive_type::{
    TcbGenericDirectiveTypeWithAnyParamsOp, TcbNonGenericDirectiveTypeOp,
};
use super::element::TcbElementOp;
use super::events::{TcbDirectiveOutputsOp, TcbUnclaimedOutputsOp};
use super::expression::{TcbConditionOp, TcbExpressionOp, tcb_expression};
use super::for_block::TcbForOfOp;
use super::host::TcbHostElementOp;
use super::if_block::TcbIfBlockOp;
use super::inputs::{TcbDirectiveInputsOp, TcbUnclaimedInputsOp};
use super::intersection_observer::TcbIntersectionObserverOp;
use super::let_decl::TcbLetDeclarationOp;
use super::references::{
    LocalSymbol, TcbInvalidReferenceOp, TcbReferenceOp, TcbReferenceTarget,
};
use super::schema::TcbDomSchemaCheckerOp;
use super::signal_forms::{
    CustomFormControlType, TcbNativeFieldOp, TcbNativeRadioButtonFieldOp,
    get_custom_field_directive_type, is_form_control, is_native_field,
};
use super::switch_block::TcbSwitchOp;
use super::template::{TcbTemplateBodyOp, TcbTemplateContextOp};
use super::variables::{
    TcbBlockImplicitVariableOp, TcbBlockVariableOp, TcbTemplateVariableOp,
};

/// Node that provides a lexical variable/host scope around child nodes in [`Scope::for_nodes`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum TcbScopedNode {
    Template(Template),
    IfBlockBranch(IfBlockBranch),
    ForLoopBlock(ForLoopBlock),
    HostElement(HostElement),
    BoundaryErrorBlock(BoundaryErrorBlock),
}

enum OpSlot {
    Op(Box<dyn TcbOp>),
    Expr(TcbExpr),
    Null,
}

#[derive(Clone)]
enum VarEntry {
    OpIndex(usize),
    Expr(TcbExpr),
}

struct BucketList<H, K, V> {
    buckets: FxHashMap<H, Vec<(K, V)>>,
    keys_in_order: Vec<K>,
}

impl<H, K, V> Default for BucketList<H, K, V> {
    fn default() -> Self {
        Self {
            buckets: FxHashMap::default(),
            keys_in_order: Vec::new(),
        }
    }
}

impl<H: std::hash::Hash + Eq, K: PartialEq + Clone, V> BucketList<H, K, V> {
    fn insert(&mut self, hash: H, key: K, value: V) {
        let bucket = self.buckets.entry(hash).or_default();
        if let Some(existing) = bucket.iter_mut().find(|(k, _)| *k == key) {
            existing.1 = value;
        } else {
            self.keys_in_order.push(key.clone());
            bucket.push((key, value));
        }
    }

    fn get(&self, hash: &H, key: &K) -> Option<&V> {
        self.buckets
            .get(hash)?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    #[allow(dead_code)]
    fn contains(&self, hash: &H, key: &K) -> bool {
        self.get(hash, key).is_some()
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct OwnerHashKey(u8, ParseSourceSpan);

impl OwnerHashKey {
    fn from_owner(owner: &DirectiveOwner) -> Self {
        Self(owner.kind_tag(), owner.source_span().clone())
    }
}

struct ScopeData {
    parent: Option<Scope>,
    guard: Option<TcbExpr>,
    op_queue: Vec<OpSlot>,
    element_op_map: BucketList<ParseSourceSpan, Element, usize>,
    host_element_op_map: BucketList<ParseSourceSpan, HostElement, usize>,
    directive_op_map: BucketList<OwnerHashKey, DirectiveOwner, Vec<(TcbDirectiveMetadata, usize)>>,
    reference_op_map: IndexMap<Reference, usize>,
    template_ctx_op_map: BucketList<ParseSourceSpan, Template, usize>,
    var_map: IndexMap<Variable, VarEntry>,
    let_decl_op_map: IndexMap<String, (usize, LetDeclaration)>,
    statements: Vec<TcbExpr>,
}

impl ScopeData {
    fn new(parent: Option<Scope>, guard: Option<TcbExpr>) -> Self {
        Self {
            parent,
            guard,
            op_queue: Vec::new(),
            element_op_map: BucketList::default(),
            host_element_op_map: BucketList::default(),
            directive_op_map: BucketList::default(),
            reference_op_map: IndexMap::new(),
            template_ctx_op_map: BucketList::default(),
            var_map: IndexMap::new(),
            let_decl_op_map: IndexMap::new(),
            statements: Vec::new(),
        }
    }
}

/// Arena storing all [`Scope`] instances created for a single [`Context`].
#[derive(Default)]
pub(crate) struct ScopeStore(Vec<ScopeData>);

/// Local scope within a type check block for a template or control-flow block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Scope(pub(crate) usize);

fn for_loop_context_variable_type(name: &str) -> Option<&'static str> {
    match name {
        "$first" | "$last" | "$even" | "$odd" => Some("boolean"),
        "$index" | "$count" => Some("number"),
        _ => None,
    }
}

impl Scope {
    fn alloc(tcb: &mut Context<'_>, parent: Option<Scope>, guard: Option<TcbExpr>) -> Self {
        let id = Scope(tcb.scopes.0.len());
        tcb.scopes.0.push(ScopeData::new(parent, guard));
        id
    }

    fn push_op(self, tcb: &mut Context<'_>, op: Box<dyn TcbOp>) -> usize {
        let queue = &mut tcb.scopes.0[self.0].op_queue;
        let idx = queue.len();
        queue.push(OpSlot::Op(op));
        idx
    }

    fn register_variable(self, tcb: &mut Context<'_>, variable: Variable, op: Box<dyn TcbOp>) {
        let op_index = self.push_op(tcb, op);
        tcb.scopes.0[self.0]
            .var_map
            .insert(variable, VarEntry::OpIndex(op_index));
    }

    /// Constructs a [`Scope`] given a scoped node and/or a slice of child [`Node`]s.
    pub fn for_nodes(
        tcb: &mut Context<'_>,
        parent_scope: Option<Scope>,
        scoped_node: Option<TcbScopedNode>,
        children: Option<&[Node]>,
        guard: Option<TcbExpr>,
    ) -> Self {
        let scope = Self::alloc(tcb, parent_scope, guard);

        if parent_scope.is_none() && tcb.env.config().enable_template_type_checker {
            scope.push_op(tcb, Box::new(TcbComponentContextCompletionOp::new(scope)));
        }

        match scoped_node {
            Some(TcbScopedNode::Template(tpl)) => {
                let mut seen_vars: IndexMap<String, Variable> = IndexMap::new();
                for v in &tpl.variables {
                    if let Some(first_decl) = seen_vars.get(&v.name) {
                        tcb.oob_recorder
                            .duplicate_template_var(&tcb.id, v, first_decl);
                    } else {
                        seen_vars.insert(v.name.clone(), v.clone());
                    }
                    scope.register_variable(
                        tcb,
                        v.clone(),
                        Box::new(TcbTemplateVariableOp::new(scope, tpl.clone(), v.clone())),
                    );
                }
            }
            Some(TcbScopedNode::IfBlockBranch(branch)) => {
                if let (Some(expression), Some(expression_alias)) =
                    (&branch.expression, &branch.expression_alias)
                {
                    let init_expr = tcb_expression(expression, tcb, scope);
                    scope.register_variable(
                        tcb,
                        expression_alias.clone(),
                        Box::new(TcbBlockVariableOp::new(
                            scope,
                            init_expr,
                            expression_alias.clone(),
                        )),
                    );
                }
            }
            Some(TcbScopedNode::BoundaryErrorBlock(error_block)) => {
                for variable in &error_block.context_variables {
                    let type_expr = match variable.value.as_str() {
                        "$error" => TcbExpr::new("(err as Error)"),
                        "$reset" => TcbExpr::new("(() => {})"),
                        other => panic!("Unrecognized context variable {other}"),
                    };
                    scope.register_variable(
                        tcb,
                        variable.clone(),
                        Box::new(TcbBlockVariableOp::new(scope, type_expr, variable.clone())),
                    );
                }
            }
            Some(TcbScopedNode::ForLoopBlock(for_block)) => {
                let loop_initializer =
                    TcbExpr::new(tcb.allocate_id()).with_parse_span_info(&for_block.item.source_span);
                tcb.scopes.0[scope.0]
                    .var_map
                    .insert(for_block.item.clone(), VarEntry::Expr(loop_initializer));

                for variable in &for_block.context_variables {
                    let Some(type_str) = for_loop_context_variable_type(&variable.value) else {
                        panic!("Unrecognized for loop context variable {}", variable.name);
                    };
                    let r#type = TcbExpr::new(type_str);
                    scope.register_variable(
                        tcb,
                        variable.clone(),
                        Box::new(TcbBlockImplicitVariableOp::new(
                            scope,
                            r#type,
                            variable.clone(),
                        )),
                    );
                }
            }
            Some(TcbScopedNode::HostElement(host_el)) => {
                scope.append_host_element(tcb, &host_el);
            }
            None => {}
        }

        if let Some(nodes) = children {
            for node in nodes {
                scope.append_node(tcb, node);
            }
        }

        let var_names: Vec<String> = tcb.scopes.0[scope.0]
            .var_map
            .keys()
            .map(|v| v.name.clone())
            .collect();
        let ref_names: Vec<String> = tcb.scopes.0[scope.0]
            .reference_op_map
            .keys()
            .map(|r| r.name.clone())
            .collect();

        for name in var_names.into_iter().chain(ref_names) {
            Self::check_conflicting_let_by_name(tcb, scope, &name);
        }

        scope
    }

    /// Creates a child [`Scope`] inheriting from `parent_scope`.
    #[must_use]
    pub fn create_child_scope(
        self,
        tcb: &mut Context<'_>,
        parent_scope: Scope,
        scoped_node: Option<TcbScopedNode>,
        children: Option<&[Node]>,
        guard: Option<TcbExpr>,
    ) -> Scope {
        let _ = self;
        Self::for_nodes(tcb, Some(parent_scope), scoped_node, children, guard)
    }

    /// Resolves a [`LocalSymbol`] in `self` or any ancestor [`Scope`].
    pub fn resolve(self, tcb: &mut Context<'_>, node: &LocalSymbol) -> TcbExpr {
        if let Some(res) = self.resolve_local(tcb, node, None) {
            return res;
        }
        if let Some(parent) = tcb.scopes.0[self.0].parent {
            return parent.resolve(tcb, node);
        }
        panic!("Could not resolve {node:?}");
    }

    /// Resolves a [`TcbDirectiveMetadata`] instance on an element, template, or host element in
    /// `self` or any ancestor [`Scope`].
    pub fn resolve_directive(
        self,
        tcb: &mut Context<'_>,
        node: &DirectiveOwner,
        directive: &TcbDirectiveMetadata,
    ) -> TcbExpr {
        let local_sym = match node {
            DirectiveOwner::Element(el) => LocalSymbol::Element(el.clone()),
            DirectiveOwner::Template(tpl) => LocalSymbol::Template(tpl.clone()),
            DirectiveOwner::HostElement(h) => LocalSymbol::HostElement(h.clone()),
        };
        if let Some(res) = self.resolve_local(tcb, &local_sym, Some(directive)) {
            return res;
        }
        if let Some(parent) = tcb.scopes.0[self.0].parent {
            return parent.resolve_directive(tcb, node, directive);
        }
        panic!("Could not resolve directive {} on {node:?}", directive.name);
    }

    /// Appends a statement to this [`Scope`].
    pub fn add_statement(self, tcb: &mut Context<'_>, stmt: TcbExpr) {
        tcb.scopes.0[self.0].statements.push(stmt);
    }

    /// Executes all non-optional operations in this [`Scope`] and returns the resulting statements.
    pub fn render(self, tcb: &mut Context<'_>) -> Vec<TcbExpr> {
        let len = tcb.scopes.0[self.0].op_queue.len();
        for i in 0..len {
            let skip_optional = !tcb.env.config().enable_template_type_checker;
            self.execute_op(tcb, i, skip_optional);
        }
        tcb.scopes.0[self.0].statements.clone()
    }

    /// Returns the combined guard expression applying to `self` and all ancestor scopes, if any.
    pub fn guards(self, tcb: &Context<'_>) -> Option<TcbExpr> {
        let parent_guards = tcb.scopes.0[self.0]
            .parent
            .and_then(|parent| parent.guards(tcb));
        let own_guard = tcb.scopes.0[self.0].guard.clone();

        match (parent_guards, own_guard) {
            (parent, None) => parent,
            (None, Some(g)) => Some(g),
            (Some(pg), Some(g)) => Some(TcbExpr::new(format!("({}) && ({})", pg.print(), g.print()))),
        }
    }

    /// Returns `true` if `node` is declared locally within `self` (not in a parent scope).
    pub fn is_local(self, tcb: &Context<'_>, node: &TemplateEntity) -> bool {
        let data = &tcb.scopes.0[self.0];
        match node {
            TemplateEntity::Variable(v) => data.var_map.contains_key(v),
            TemplateEntity::LetDeclaration(l) => data.let_decl_op_map.contains_key(&l.name),
            TemplateEntity::Reference(r) => data.reference_op_map.contains_key(r),
        }
    }

    fn resolve_local(
        self,
        tcb: &mut Context<'_>,
        r#ref: &LocalSymbol,
        directive: Option<&TcbDirectiveMetadata>,
    ) -> Option<TcbExpr> {
        if let Some(dir) = directive {
            let owner = match r#ref {
                LocalSymbol::Element(el) => DirectiveOwner::Element(el.clone()),
                LocalSymbol::Template(tpl) => DirectiveOwner::Template(tpl.clone()),
                LocalSymbol::HostElement(h) => DirectiveOwner::HostElement(h.clone()),
                _ => return None,
            };
            let hash_key = OwnerHashKey::from_owner(&owner);
            let op_idx = tcb.scopes.0[self.0]
                .directive_op_map
                .get(&hash_key, &owner)?
                .iter()
                .find_map(|(d, idx)| if d == dir { Some(*idx) } else { None })?;
            return Some(self.resolve_op(tcb, op_idx));
        }

        match r#ref {
            LocalSymbol::Reference(r) => {
                let op_idx = *tcb.scopes.0[self.0].reference_op_map.get(r)?;
                Some(self.resolve_op(tcb, op_idx))
            }
            LocalSymbol::LetDeclaration(l) => {
                let op_idx = tcb.scopes.0[self.0].let_decl_op_map.get(&l.name)?.0;
                Some(self.resolve_op(tcb, op_idx))
            }
            LocalSymbol::Variable(v) => {
                let entry = tcb.scopes.0[self.0].var_map.get(v)?.clone();
                match entry {
                    VarEntry::OpIndex(idx) => Some(self.resolve_op(tcb, idx)),
                    VarEntry::Expr(e) => Some(TcbExpr::new(e.print_with_options(true))),
                }
            }
            LocalSymbol::Template(tpl) => {
                let op_idx = *tcb.scopes.0[self.0]
                    .template_ctx_op_map
                    .get(&tpl.source_span, tpl)?;
                Some(self.resolve_op(tcb, op_idx))
            }
            LocalSymbol::Element(el) => {
                let op_idx = *tcb.scopes.0[self.0]
                    .element_op_map
                    .get(&el.source_span, el)?;
                Some(self.resolve_op(tcb, op_idx))
            }
            LocalSymbol::HostElement(host) => {
                let op_idx = *tcb.scopes.0[self.0]
                    .host_element_op_map
                    .get(&host.source_span, host)?;
                Some(self.resolve_op(tcb, op_idx))
            }
        }
    }

    fn resolve_op(self, tcb: &mut Context<'_>, op_index: usize) -> TcbExpr {
        self.execute_op(tcb, op_index, false)
            .expect("Error resolving operation, got None")
    }

    fn execute_op(
        self,
        tcb: &mut Context<'_>,
        op_index: usize,
        skip_optional: bool,
    ) -> Option<TcbExpr> {
        let is_op = matches!(tcb.scopes.0[self.0].op_queue[op_index], OpSlot::Op(_));
        if !is_op {
            return match &tcb.scopes.0[self.0].op_queue[op_index] {
                OpSlot::Expr(e) => Some(TcbExpr::new(e.print_with_options(true))),
                OpSlot::Null => None,
                OpSlot::Op(_) => unreachable!(),
            };
        }

        if skip_optional
            && let OpSlot::Op(op) = &tcb.scopes.0[self.0].op_queue[op_index]
            && op.optional()
        {
            return None;
        }

        let fallback = match &tcb.scopes.0[self.0].op_queue[op_index] {
            OpSlot::Op(op) => match op.circular_fallback() {
                CircularFallback::Expr(e) => OpSlot::Expr(e),
                CircularFallback::Op(fallback_op) => OpSlot::Op(fallback_op),
            },
            _ => unreachable!(),
        };

        let OpSlot::Op(mut op) =
            std::mem::replace(&mut tcb.scopes.0[self.0].op_queue[op_index], fallback)
        else {
            unreachable!()
        };

        let res = op
            .execute(tcb)
            .map(|e| TcbExpr::new(e.print_with_options(true)));

        tcb.scopes.0[self.0].op_queue[op_index] = match &res {
            Some(e) => OpSlot::Expr(e.clone()),
            None => OpSlot::Null,
        };
        res
    }

    fn append_node(self, tcb: &mut Context<'_>, node: &Node) {
        match node {
            Node::Element(el) => {
                let op_index = self.push_op(tcb, Box::new(TcbElementOp::new(self, el.clone())));
                tcb.scopes.0[self.0].element_op_map.insert(
                    el.source_span.clone(),
                    el.clone(),
                    op_index,
                );
                let cf_behavior = tcb.env.config().control_flow_preventing_content_projection;
                if cf_behavior != TcbDiagnosticBehavior::Suppress {
                    self.append_content_projection_check_op(tcb, el, cf_behavior);
                }
                let el_or_tpl = ElementOrTemplate::Element(el.clone());
                self.append_directives_and_inputs_of_element_like_node(tcb, &el_or_tpl);
                self.append_outputs_of_element_like_node(
                    tcb,
                    &DirectiveOwner::Element(el.clone()),
                    Some(&el.inputs),
                    &el.outputs,
                );
                self.append_children(tcb, &el.children);
                self.check_and_append_references_of_node(tcb, &el_or_tpl, &el.references);
            }
            Node::Template(tpl) => {
                let el_or_tpl = ElementOrTemplate::Template(tpl.clone());
                self.append_directives_and_inputs_of_element_like_node(tcb, &el_or_tpl);
                self.append_outputs_of_element_like_node(
                    tcb,
                    &DirectiveOwner::Template(tpl.clone()),
                    Some(&tpl.inputs),
                    &tpl.outputs,
                );
                let ctx_index = self.push_op(tcb, Box::new(TcbTemplateContextOp::new(self)));
                tcb.scopes.0[self.0].template_ctx_op_map.insert(
                    tpl.source_span.clone(),
                    tpl.clone(),
                    ctx_index,
                );
                if tcb.env.config().check_template_bodies {
                    self.push_op(tcb, Box::new(TcbTemplateBodyOp::new(self, tpl.clone())));
                } else if tcb.env.config().always_check_schema_in_template_bodies {
                    self.append_deep_schema_checks(tcb, &tpl.children);
                }
                self.check_and_append_references_of_node(tcb, &el_or_tpl, &tpl.references);
            }
            Node::DeferredBlock(block) => {
                self.append_deferred_block(tcb, block);
            }
            Node::IfBlock(block) => {
                self.push_op(tcb, Box::new(TcbIfBlockOp::new(self, block.clone())));
            }
            Node::BoundaryBlock(block) => {
                self.push_op(tcb, Box::new(TcbBoundaryOp::new(self, block.clone())));
            }
            Node::SwitchBlock(block) => {
                self.push_op(tcb, Box::new(TcbSwitchOp::new(self, block.clone())));
            }
            Node::ForLoopBlock(block) => {
                self.push_op(tcb, Box::new(TcbForOfOp::new(self, block.clone())));
                if let Some(empty) = &block.empty
                    && tcb.env.config().check_control_flow_bodies
                {
                    self.append_children(tcb, &empty.children);
                }
            }
            Node::BoundText(text) => {
                self.push_op(
                    tcb,
                    Box::new(TcbExpressionOp::new(self, text.value.ast.clone())),
                );
            }
            Node::Icu(icu) => {
                self.append_icu_expressions(tcb, icu);
            }
            Node::Content(content) => {
                self.append_children(tcb, &content.children);
            }
            Node::LetDeclaration(decl) => {
                let op_index =
                    self.push_op(tcb, Box::new(TcbLetDeclarationOp::new(self, decl.clone())));
                if self.is_local(tcb, &TemplateEntity::LetDeclaration(decl.clone())) {
                    tcb.oob_recorder.conflicting_declaration(&tcb.id, decl);
                } else {
                    tcb.scopes.0[self.0]
                        .let_decl_op_map
                        .insert(decl.name.clone(), (op_index, decl.clone()));
                }
            }
            Node::HostElement(host) => {
                self.append_host_element(tcb, host);
            }
            _ => {}
        }
    }

    fn append_children(self, tcb: &mut Context<'_>, children: &[Node]) {
        for child in children {
            self.append_node(tcb, child);
        }
    }

    fn check_and_append_references_of_node(
        self,
        tcb: &mut Context<'_>,
        host: &ElementOrTemplate,
        references: &[Reference],
    ) {
        for r in references {
            let target = tcb.bound_target.get_reference_target(r).cloned();
            let ctx_index = match target {
                None => {
                    tcb.oob_recorder.missing_reference_target(&tcb.id, r);
                    self.push_op(tcb, Box::new(TcbInvalidReferenceOp::new(self)))
                }
                Some(ReferenceTarget::Template(tpl)) => self.push_op(
                    tcb,
                    Box::new(TcbReferenceOp::new(
                        self,
                        r.clone(),
                        host.clone(),
                        TcbReferenceTarget::Template(tpl),
                    )),
                ),
                Some(ReferenceTarget::Element(el)) => self.push_op(
                    tcb,
                    Box::new(TcbReferenceOp::new(
                        self,
                        r.clone(),
                        host.clone(),
                        TcbReferenceTarget::Element(el),
                    )),
                ),
                Some(ReferenceTarget::Directive { directive, .. }) => self.push_op(
                    tcb,
                    Box::new(TcbReferenceOp::new(
                        self,
                        r.clone(),
                        host.clone(),
                        TcbReferenceTarget::Directive(directive),
                    )),
                ),
            };
            tcb.scopes.0[self.0]
                .reference_op_map
                .insert(r.clone(), ctx_index);
        }
    }

    fn append_directives_and_inputs_of_element_like_node(
        self,
        tcb: &mut Context<'_>,
        node: &ElementOrTemplate,
    ) {
        let owner = match node {
            ElementOrTemplate::Element(el) => DirectiveOwner::Element(el.clone()),
            ElementOrTemplate::Template(tpl) => DirectiveOwner::Template(tpl.clone()),
        };

        let mut claimed_inputs: IndexSet<String> = IndexSet::new();
        let directives = tcb
            .bound_target
            .get_directives_of_node(&owner)
            .map_or_default(<[TcbDirectiveMetadata]>::to_vec);

        if directives.is_empty() {
            match node {
                ElementOrTemplate::Element(el) => {
                    self.push_op(
                        tcb,
                        Box::new(TcbUnclaimedInputsOp::new(
                            self,
                            el.inputs.clone(),
                            LocalSymbol::Element(el.clone()),
                            Some(claimed_inputs.clone()),
                        )),
                    );
                    let is_foreign = tcb.bound_target.get_foreign_component(el).is_some();
                    if !is_foreign {
                        self.push_op(
                            tcb,
                            Box::new(TcbDomSchemaCheckerOp::new(
                                DirectiveOwner::Element(el.clone()),
                                true,
                                Some(claimed_inputs),
                            )),
                        );
                    }
                }
                ElementOrTemplate::Template(tpl)
                    if is_explicit_ng_template(tpl)
                        && tcb.env.config().check_type_of_ng_template_bindings =>
                {
                    self.push_op(
                        tcb,
                        Box::new(TcbUnclaimedInputsOp::new(
                            self,
                            tpl.inputs.clone(),
                            LocalSymbol::Template(tpl.clone()),
                            Some(claimed_inputs.clone()),
                        )),
                    );
                    self.push_op(
                        tcb,
                        Box::new(TcbDomSchemaCheckerOp::new(
                            DirectiveOwner::Template(tpl.clone()),
                            false,
                            Some(claimed_inputs),
                        )),
                    );
                }
                ElementOrTemplate::Template(_) => {}
            }
            return;
        }

        self.report_conflicting_bindings(tcb, node, &owner);

        let enclosing_blocks = tcb.bound_target.get_defer_blocks_of_node(&owner);
        let is_deferred = !enclosing_blocks.is_empty();

        for dir_meta in &directives {
            if !dir_meta.is_explicitly_deferred {
                continue;
            }
            if !is_deferred {
                tcb.oob_recorder.deferred_component_used_eagerly(
                    &tcb.id,
                    node,
                    dir_meta,
                    None,
                    None,
                );
            } else if let Some(allowed_blocks) = &dir_meta.deferred_blocks {
                let is_allowed = enclosing_blocks.iter().any(|b| {
                    b.defined_name
                        .as_deref()
                        .is_some_and(|n| allowed_blocks.contains(n))
                });
                if !is_allowed {
                    let current_block_name = enclosing_blocks
                        .last()
                        .and_then(|b| b.defined_name.as_deref())
                        .unwrap_or("unnamed");
                    let declared: Vec<String> = allowed_blocks.iter().cloned().collect();
                    tcb.oob_recorder.deferred_component_used_eagerly(
                        &tcb.id,
                        node,
                        dir_meta,
                        Some(current_block_name),
                        Some(&declared),
                    );
                }
            }
        }

        if let ElementOrTemplate::Element(el) = node {
            let matched_components: Vec<String> = directives
                .iter()
                .filter(|d| d.is_component)
                .map(|d| d.name.clone())
                .collect();
            if matched_components.len() > 1 {
                tcb.oob_recorder
                    .multiple_matching_components(&tcb.id, el, &matched_components);
            }
        }

        let mut dir_map: Vec<(TcbDirectiveMetadata, usize)> = Vec::with_capacity(directives.len());
        for (i, dir) in directives.iter().enumerate() {
            self.append_directive_inputs(tcb, dir, node, &owner, &mut dir_map, &directives, Some(i));
        }
        tcb.scopes.0[self.0]
            .directive_op_map
            .insert(OwnerHashKey::from_owner(&owner), owner.clone(), dir_map);

        let explicit_ng_template = match node {
            ElementOrTemplate::Element(_) => false,
            ElementOrTemplate::Template(tpl) => is_explicit_ng_template(tpl),
        };

        if matches!(node, ElementOrTemplate::Element(_))
            || (explicit_ng_template && tcb.env.config().check_type_of_ng_template_bindings)
        {
            for dir in &directives {
                for prop_name in dir.inputs.property_names() {
                    claimed_inputs.insert(prop_name);
                }
            }

            let inputs = match node {
                ElementOrTemplate::Element(el) => el.inputs.clone(),
                ElementOrTemplate::Template(tpl) => tpl.inputs.clone(),
            };
            self.push_op(
                tcb,
                Box::new(TcbUnclaimedInputsOp::new(
                    self,
                    inputs,
                    LocalSymbol::from(node),
                    Some(claimed_inputs.clone()),
                )),
            );

            let mut schema_claimed_inputs = claimed_inputs;
            if explicit_ng_template {
                for dir in &directives {
                    if dir.match_source == MatchSource::Selector
                        && let Some(sel_str) = &dir.selector
                        && let Ok(selectors) = CssSelector::parse(sel_str)
                    {
                        for sel in selectors {
                            for i in (0..sel.attrs.len()).step_by(2) {
                                schema_claimed_inputs.insert(sel.attrs[i].clone());
                            }
                        }
                    }
                }
            }

            let check_element = match node {
                ElementOrTemplate::Element(el) => {
                    self.requires_unknown_element_check(tcb, el, Some(&directives))
                }
                ElementOrTemplate::Template(_) => false,
            };
            self.push_op(
                tcb,
                Box::new(TcbDomSchemaCheckerOp::new(
                    owner,
                    check_element,
                    Some(schema_claimed_inputs),
                )),
            );
        }
    }

    fn append_outputs_of_element_like_node(
        self,
        tcb: &mut Context<'_>,
        node: &DirectiveOwner,
        bindings: Option<&[BoundAttribute]>,
        events: &[BoundEvent],
    ) {
        let mut claimed_outputs: IndexSet<String> = IndexSet::new();
        let directives = tcb
            .bound_target
            .get_directives_of_node(node)
            .map_or_default(<[TcbDirectiveMetadata]>::to_vec);

        if directives.is_empty() {
            if let DirectiveOwner::Element(el) = node {
                self.push_op(
                    tcb,
                    Box::new(TcbUnclaimedOutputsOp::new(
                        self,
                        LocalSymbol::Element(el.clone()),
                        events.to_vec(),
                        bindings.map(<[BoundAttribute]>::to_vec),
                        Some(claimed_outputs),
                        false,
                        false,
                    )),
                );
            }
            return;
        }

        for dir in &directives {
            self.push_op(
                tcb,
                Box::new(TcbDirectiveOutputsOp::new(
                    self,
                    node.clone(),
                    bindings.map(<[BoundAttribute]>::to_vec),
                    events.to_vec(),
                    dir.clone(),
                )),
            );
        }

        let target_sym = match node {
            DirectiveOwner::Element(el) => Some(LocalSymbol::Element(el.clone())),
            DirectiveOwner::HostElement(h) => Some(LocalSymbol::HostElement(h.clone())),
            DirectiveOwner::Template(_) => None,
        };

        if let Some(target) = target_sym {
            for dir in &directives {
                for out_prop in dir.outputs.property_names() {
                    claimed_outputs.insert(out_prop);
                }
            }
            let has_component = directives.iter().any(|d| d.is_component);
            self.push_op(
                tcb,
                Box::new(TcbUnclaimedOutputsOp::new(
                    self,
                    target,
                    events.to_vec(),
                    bindings.map(<[BoundAttribute]>::to_vec),
                    Some(claimed_outputs),
                    true,
                    has_component,
                )),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn append_directive_inputs(
        self,
        tcb: &mut Context<'_>,
        dir: &TcbDirectiveMetadata,
        node: &ElementOrTemplate,
        owner: &DirectiveOwner,
        dir_map: &mut Vec<(TcbDirectiveMetadata, usize)>,
        all_directive_matches: &[TcbDirectiveMetadata],
        directive_index: Option<usize>,
    ) {
        let node_is_form_control = is_form_control(all_directive_matches);
        let custom_form_control_type = if node_is_form_control {
            get_custom_field_directive_type(dir)
        } else {
            None
        };

        let directive_op =
            self.get_directive_op(tcb, dir, owner, custom_form_control_type, directive_index);
        let dir_index = self.push_op(tcb, directive_op);
        dir_map.push((dir.clone(), dir_index));

        if let Some(native_el) = is_native_field(dir, node, all_directive_matches) {
            let input_type = if native_el.name == "input" {
                native_el
                    .attributes
                    .iter()
                    .find(|attr| attr.name == "type")
                    .map(|attr| attr.value.clone())
                    .filter(|v| !v.is_empty())
            } else {
                None
            };

            if input_type.as_deref() == Some("radio") {
                self.push_op(
                    tcb,
                    Box::new(TcbNativeRadioButtonFieldOp::new(self, native_el.clone())),
                );
            } else {
                self.push_op(
                    tcb,
                    Box::new(TcbNativeFieldOp::new(self, native_el.clone(), input_type)),
                );
            }
        }

        self.push_op(
            tcb,
            Box::new(TcbDirectiveInputsOp::new(
                self,
                node.clone(),
                dir.clone(),
                node_is_form_control,
                custom_form_control_type,
            )),
        );
    }

    fn get_directive_op(
        self,
        tcb: &Context<'_>,
        dir: &TcbDirectiveMetadata,
        node: &DirectiveOwner,
        custom_field_type: Option<CustomFormControlType>,
        directive_index: Option<usize>,
    ) -> Box<dyn TcbOp> {
        if !dir.is_generic {
            Box::new(TcbNonGenericDirectiveTypeOp::new(
                self,
                node.clone(),
                dir.clone(),
                directive_index,
            ))
        } else if !dir.requires_inline_type_ctor || tcb.env.config().use_inline_type_constructors {
            Box::new(TcbDirectiveCtorOp::new(
                self,
                node.clone(),
                dir.clone(),
                custom_field_type,
                directive_index,
            ))
        } else {
            Box::new(TcbGenericDirectiveTypeWithAnyParamsOp::new(
                self,
                node.clone(),
                dir.clone(),
                directive_index,
            ))
        }
    }

    fn append_deep_schema_checks(self, tcb: &mut Context<'_>, nodes: &[Node]) {
        for node in nodes {
            match node {
                Node::Element(el) => {
                    let owner = DirectiveOwner::Element(el.clone());
                    let mut claimed_inputs: IndexSet<String> = IndexSet::new();
                    let directives = tcb
                        .bound_target
                        .get_directives_of_node(&owner)
                        .map(<[TcbDirectiveMetadata]>::to_vec);
                    if let Some(dirs) = &directives {
                        for dir in dirs {
                            for prop_name in dir.inputs.property_names() {
                                claimed_inputs.insert(prop_name);
                            }
                        }
                    }
                    let is_foreign = tcb.bound_target.get_foreign_component(el).is_some();
                    if !is_foreign {
                        let check_element =
                            self.requires_unknown_element_check(tcb, el, directives.as_deref());
                        self.push_op(
                            tcb,
                            Box::new(TcbDomSchemaCheckerOp::new(
                                owner,
                                check_element,
                                Some(claimed_inputs),
                            )),
                        );
                    }
                    self.append_deep_schema_checks(tcb, &el.children);
                }
                Node::Template(tpl) => {
                    if is_explicit_ng_template(tpl)
                        && tcb.env.config().check_type_of_ng_template_bindings
                    {
                        let owner = DirectiveOwner::Template(tpl.clone());
                        let mut schema_claimed_inputs: IndexSet<String> = IndexSet::new();
                        if let Some(dirs) = tcb.bound_target.get_directives_of_node(&owner) {
                            for dir in dirs {
                                for prop_name in dir.inputs.property_names() {
                                    schema_claimed_inputs.insert(prop_name);
                                }
                                if dir.match_source == MatchSource::Selector
                                    && let Some(sel_str) = &dir.selector
                                    && let Ok(selectors) = CssSelector::parse(sel_str)
                                {
                                    for sel in selectors {
                                        for i in (0..sel.attrs.len()).step_by(2) {
                                            schema_claimed_inputs.insert(sel.attrs[i].clone());
                                        }
                                    }
                                }
                            }
                        }
                        self.push_op(
                            tcb,
                            Box::new(TcbDomSchemaCheckerOp::new(
                                owner,
                                false,
                                Some(schema_claimed_inputs),
                            )),
                        );
                    }
                    self.append_deep_schema_checks(tcb, &tpl.children);
                }
                _ => {}
            }
        }
    }

    fn append_icu_expressions(self, tcb: &mut Context<'_>, node: &Icu) {
        for variable in node.vars.values() {
            self.push_op(
                tcb,
                Box::new(TcbExpressionOp::new(self, variable.value.ast.clone())),
            );
        }
        for placeholder in node.placeholders.values() {
            if let IcuPlaceholderValue::BoundText(bt) = placeholder {
                self.push_op(
                    tcb,
                    Box::new(TcbExpressionOp::new(self, bt.value.ast.clone())),
                );
            }
        }
    }

    fn append_content_projection_check_op(
        self,
        tcb: &mut Context<'_>,
        root: &Element,
        behavior: TcbDiagnosticBehavior,
    ) {
        let owner = DirectiveOwner::Element(root.clone());
        let component_meta = tcb
            .bound_target
            .get_directives_of_node(&owner)
            .and_then(|dirs| dirs.iter().find(|m| m.is_component))
            .cloned();

        if let Some(meta) = component_meta
            && let Some(selectors) = meta.ng_content_selectors
            && (selectors.len() > 1 || (selectors.len() == 1 && selectors[0] != "*"))
        {
            self.push_op(
                tcb,
                Box::new(TcbControlFlowContentProjectionOp::new(
                    behavior,
                    root.clone(),
                    selectors,
                    meta.name,
                )),
            );
        }
    }

    fn append_deferred_block(self, tcb: &mut Context<'_>, block: &DeferredBlock) {
        self.append_deferred_triggers(tcb, block, &block.triggers);
        self.append_deferred_triggers(tcb, block, &block.prefetch_triggers);

        if let Some(when_trigger) = &block.hydrate_triggers.when {
            self.push_op(
                tcb,
                Box::new(TcbConditionOp::new(self, when_trigger.value.ast.clone())),
            );
        }

        self.append_children(tcb, &block.children);

        if let Some(placeholder) = &block.placeholder {
            self.append_children(tcb, &placeholder.children);
        }
        if let Some(loading) = &block.loading {
            self.append_children(tcb, &loading.children);
        }
        if let Some(error) = &block.error {
            self.append_children(tcb, &error.children);
        }
    }

    fn append_deferred_triggers(
        self,
        tcb: &mut Context<'_>,
        block: &DeferredBlock,
        triggers: &DeferredBlockTriggers,
    ) {
        if let Some(when_trigger) = &triggers.when {
            self.push_op(
                tcb,
                Box::new(TcbConditionOp::new(self, when_trigger.value.ast.clone())),
            );
        }
        if let Some(viewport) = &triggers.viewport
            && let Some(options) = &viewport.options
        {
            self.push_op(
                tcb,
                Box::new(TcbIntersectionObserverOp::new(
                    self,
                    AST::LiteralMap(options.clone()),
                )),
            );
        }
        if let Some(hover) = &triggers.hover {
            self.validate_hover_trigger(tcb, block, hover);
        }
        if let Some(interaction) = &triggers.interaction {
            self.validate_interaction_trigger(tcb, block, interaction);
        }
        if let Some(viewport) = &triggers.viewport {
            self.validate_viewport_trigger(tcb, block, viewport);
        }
    }

    fn validate_hover_trigger(
        self,
        tcb: &mut Context<'_>,
        block: &DeferredBlock,
        trigger: &HoverDeferredTrigger,
    ) {
        self.validate_reference_based_deferred_trigger(
            tcb,
            block,
            &ReferenceDeferredTrigger::Hover(trigger.clone()),
            &DeferredTrigger::Hover(trigger.clone()),
        );
    }

    fn validate_interaction_trigger(
        self,
        tcb: &mut Context<'_>,
        block: &DeferredBlock,
        trigger: &InteractionDeferredTrigger,
    ) {
        self.validate_reference_based_deferred_trigger(
            tcb,
            block,
            &ReferenceDeferredTrigger::Interaction(trigger.clone()),
            &DeferredTrigger::Interaction(trigger.clone()),
        );
    }

    fn validate_viewport_trigger(
        self,
        tcb: &mut Context<'_>,
        block: &DeferredBlock,
        trigger: &ViewportDeferredTrigger,
    ) {
        self.validate_reference_based_deferred_trigger(
            tcb,
            block,
            &ReferenceDeferredTrigger::Viewport(trigger.clone()),
            &DeferredTrigger::Viewport(trigger.clone()),
        );
    }

    fn validate_reference_based_deferred_trigger(
        self,
        tcb: &mut Context<'_>,
        block: &DeferredBlock,
        ref_trigger: &ReferenceDeferredTrigger,
        raw_trigger: &DeferredTrigger,
    ) {
        let _ = self;
        if ref_trigger.reference().is_none() {
            let Some(placeholder) = &block.placeholder else {
                tcb.oob_recorder
                    .defer_implicit_trigger_missing_placeholder(&tcb.id, ref_trigger);
                return;
            };

            let mut root_node: Option<&Node> = None;
            for child in &placeholder.children {
                if !tcb.host_preserve_whitespaces
                    && let Node::Text(text) = child
                    && text.value.trim().is_empty()
                {
                    continue;
                }
                if root_node.is_none() {
                    root_node = Some(child);
                } else {
                    root_node = None;
                    break;
                }
            }

            if !matches!(root_node, Some(Node::Element(_))) {
                tcb.oob_recorder
                    .defer_implicit_trigger_invalid_placeholder(&tcb.id, ref_trigger);
            }
            return;
        }

        if tcb
            .bound_target
            .get_deferred_trigger_target(block, raw_trigger)
            .is_none()
        {
            tcb.oob_recorder
                .inaccessible_deferred_trigger_element(&tcb.id, ref_trigger);
        }
    }

    fn append_host_element(self, tcb: &mut Context<'_>, node: &HostElement) {
        let op_index = self.push_op(tcb, Box::new(TcbHostElementOp::new(self, node.clone())));
        let owner = DirectiveOwner::HostElement(node.clone());
        let directives = tcb
            .bound_target
            .get_directives_of_node(&owner)
            .map_or_default(<[TcbDirectiveMetadata]>::to_vec);

        if !directives.is_empty() {
            let mut dir_map = Vec::with_capacity(directives.len());
            for directive in &directives {
                let dir_op = self.get_directive_op(tcb, directive, &owner, None, None);
                let idx = self.push_op(tcb, dir_op);
                dir_map.push((directive.clone(), idx));
            }
            tcb.scopes.0[self.0].directive_op_map.insert(
                OwnerHashKey::from_owner(&owner),
                owner.clone(),
                dir_map,
            );
        }

        tcb.scopes.0[self.0].host_element_op_map.insert(
            node.source_span.clone(),
            node.clone(),
            op_index,
        );
        self.push_op(
            tcb,
            Box::new(TcbUnclaimedInputsOp::new(
                self,
                node.bindings.clone(),
                LocalSymbol::HostElement(node.clone()),
                None,
            )),
        );
        self.push_op(tcb, Box::new(TcbDomSchemaCheckerOp::new(owner.clone(), false, None)));
        self.append_outputs_of_element_like_node(tcb, &owner, None, &node.listeners);
    }

    fn check_conflicting_let_by_name(tcb: &mut Context<'_>, scope: Scope, name: &str) {
        if let Some((_, let_node)) = tcb.scopes.0[scope.0].let_decl_op_map.get(name).cloned() {
            tcb.oob_recorder
                .conflicting_declaration(&tcb.id, &let_node);
        }
    }

    fn report_conflicting_bindings(
        self,
        tcb: &mut Context<'_>,
        node: &ElementOrTemplate,
        owner: &DirectiveOwner,
    ) {
        let _ = self;
        let conflicts = tcb
            .bound_target
            .get_conflicting_host_directive_bindings(owner)
            .map(
                <[crate::render3::view::t2_api::ConflictingHostDirectiveBinding<
                    TcbDirectiveMetadata,
                >]>::to_vec,
            );

        if let Some(conflicts) = conflicts {
            for binding in conflicts {
                let aliases: Vec<String> = binding.conflicting_aliases.into_iter().collect();
                tcb.oob_recorder.conflicting_host_directive_binding(
                    &tcb.id,
                    node,
                    &binding.directive.name,
                    binding.kind,
                    &binding.class_property_name,
                    &aliases,
                );
            }
        }
    }

    fn requires_unknown_element_check(
        self,
        tcb: &Context<'_>,
        node: &Element,
        directives: Option<&[TcbDirectiveMetadata]>,
    ) -> bool {
        let _ = self;
        let Some(dirs) = directives else {
            return true;
        };
        if dirs.is_empty() {
            return true;
        }
        if !tcb.env.config().check_unknown_elements {
            return false;
        }
        let has_component = dirs.iter().any(|d| d.is_component);
        let has_directive_matching_tag = dirs
            .iter()
            .any(|d| matches_tag_name(d.selector.as_deref(), &node.name));
        !has_component && !has_directive_matching_tag
    }
}

fn matches_tag_name(selector: Option<&str>, tag_name: &str) -> bool {
    let Some(selector) = selector else {
        return false;
    };
    let lower_tag = split_ns_name(tag_name, false).1.to_lowercase();
    CssSelector::parse(selector).is_ok_and(|sels| {
        sels.iter()
            .any(|sel| sel.element.as_deref().is_some_and(|e| e.to_lowercase() == lower_tag))
    })
}

fn is_explicit_ng_template(node: &Template) -> bool {
    node.tag_name.as_deref().is_some_and(is_ng_template)
}
