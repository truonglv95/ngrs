//! Port of `@angular/compiler/src/render3/view/t2_binder.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/t2_binder.ts`

use indexmap::{IndexMap, IndexSet};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::directive_matching::{CssSelector, SelectorMatcher, SelectorlessMatcher};
use crate::expression_parser::ast::{
    AST, BindingPipe, PropertyRead, RecursiveAstVisitor, SafePropertyRead,
};
use crate::expression_parser::{Lexer, Parser};
use crate::ml_parser::html_parser::HtmlParser;
use crate::ml_parser::html_whitespaces::remove_whitespaces;
use crate::ml_parser::lexer::TokenizeOptions;
use crate::property_mapping::{ClassPropertyMapping, InputOrOutput};
use crate::render3::r3_ast::{
    BoundaryBlock, BoundaryErrorBlock, BoundAttribute, BoundEvent, BoundText, Content,
    ContentBlock, DeferredBlock, DeferredBlockError, DeferredBlockLoading,
    DeferredBlockPlaceholder, DeferredTrigger, Element, ForLoopBlock, ForLoopBlockEmpty, Icu,
    IcuPlaceholderValue, IfBlock, IfBlockBranch, LetDeclaration, Node, Reference, SwitchBlock,
    SwitchBlockCase, SwitchBlockCaseGroup, SwitchExhaustiveCheck, Template, TemplateAttr, Text,
    TextAttribute, UnknownBlock, Variable, Visitor,
};
use crate::render3::r3_template_transform::{Render3ParseOptions, html_ast_to_render3_ast};
use crate::render3::view::i18n::meta::I18nMetaVisitor;
use crate::render3::view::t2_api::{
    BindingConsumer, BindingNode, BoundTarget, ConflictingBindingKind,
    ConflictingHostDirectiveBinding, DirectiveMeta, DirectiveOwner, DirectiveOwnerNode,
    ForeignComponentMeta, MatchSource, ReferenceTarget, ScopedNode, SimpleDirectiveMeta, Target,
    TargetBinder, TemplateEntity,
};
use crate::render3::view::util::create_css_selector_from_node;
use crate::schema::DomElementSchemaRegistry;
use crate::template_parser::binding_parser::BindingParser;
use crate::util::ParseSourceSpan;

// ============================================================================
// Hash-bucketed maps for PartialEq AST keys
// ============================================================================

#[derive(Debug, Clone)]
enum BucketEntry<K, V> {
    One(K, V),
    Many(Vec<(K, V)>),
}

#[derive(Debug, Clone)]
struct BucketMap<H, K, V> {
    buckets: FxHashMap<H, BucketEntry<K, V>>,
}

impl<H, K, V> Default for BucketMap<H, K, V> {
    fn default() -> Self {
        Self {
            buckets: FxHashMap::default(),
        }
    }
}

impl<H: std::hash::Hash + Eq, K: PartialEq, V> BucketMap<H, K, V> {
    fn insert(&mut self, hash_key: H, key: K, value: V) {
        use std::collections::hash_map::Entry;
        match self.buckets.entry(hash_key) {
            Entry::Vacant(vac) => {
                vac.insert(BucketEntry::One(key, value));
            }
            Entry::Occupied(mut occ) => match occ.get_mut() {
                BucketEntry::One(k, v) => {
                    if *k == key {
                        *v = value;
                    } else {
                        let prev = std::mem::replace(
                            occ.get_mut(),
                            BucketEntry::Many(Vec::with_capacity(2)),
                        );
                        if let (BucketEntry::One(pk, pv), BucketEntry::Many(vec)) =
                            (prev, occ.get_mut())
                        {
                            vec.push((pk, pv));
                            vec.push((key, value));
                        }
                    }
                }
                BucketEntry::Many(vec) => {
                    if let Some(existing) = vec.iter_mut().find(|(k, _)| *k == key) {
                        existing.1 = value;
                    } else {
                        vec.push((key, value));
                    }
                }
            },
        }
    }

    fn get(&self, hash_key: &H, key: &K) -> Option<&V> {
        match self.buckets.get(hash_key)? {
            BucketEntry::One(k, v) => (k == key).then_some(v),
            BucketEntry::Many(vec) => vec.iter().find(|(k, _)| k == key).map(|(_, v)| v),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct TaggedSpanKey(u8, usize, usize, usize);

impl TaggedSpanKey {
    #[inline]
    fn from_span(tag: u8, span: &ParseSourceSpan) -> Self {
        Self(
            tag,
            span.start.offset,
            span.end.offset,
            std::sync::Arc::as_ptr(&span.start.file) as usize,
        )
    }

    #[inline]
    fn from_owner(owner: &DirectiveOwner) -> Self {
        let extra = match owner {
            DirectiveOwner::Template(t) => t.template_attrs.first().map_or(usize::MAX, |ta| match ta {
                TemplateAttr::Text(a) => a.source_span.start.offset,
                TemplateAttr::Bound(b) => b.source_span.start.offset,
            }),
            DirectiveOwner::Element(e) => e.start_source_span.end.offset,
            DirectiveOwner::HostElement(_) => 0,
        };
        let span = owner.source_span();
        Self(owner.kind_tag(), span.start.offset, span.end.offset, extra)
    }

    #[inline]
    fn from_scoped(node: &ScopedNode) -> Self {
        let extra = match node {
            ScopedNode::Template(t) => t.template_attrs.first().map_or(usize::MAX, |ta| match ta {
                TemplateAttr::Text(a) => a.source_span.start.offset,
                TemplateAttr::Bound(b) => b.source_span.start.offset,
            }),
            _ => std::sync::Arc::as_ptr(&node.source_span().start.file) as usize,
        };
        let span = node.source_span();
        Self(node.kind_tag(), span.start.offset, span.end.offset, extra)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct ExprSpanKey(usize, usize, usize, usize);

impl ExprSpanKey {
    fn from_ast(ast: &AST) -> Self {
        let s = ast.span();
        let abs = ast.source_span();
        Self(s.start, s.end, abs.start, abs.end)
    }

    fn from_pipe(pipe: &BindingPipe) -> Self {
        Self(
            pipe.span.start,
            pipe.span.end,
            pipe.source_span.start,
            pipe.source_span.end,
        )
    }
}

// ============================================================================
// findMatchingDirectivesAndPipes
// ============================================================================

/// Categorized regular vs `@defer`-candidate items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegularAndDeferCandidates {
    pub regular: Vec<String>,
    pub defer_candidates: Vec<String>,
}

/// Result of [`find_matching_directives_and_pipes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchingDirectivesAndPipes {
    pub directives: RegularAndDeferCandidates,
    pub pipes: RegularAndDeferCandidates,
}

fn diff(full_list: &[String], items_to_exclude: &[String]) -> Vec<String> {
    let exclude: IndexSet<&str> = items_to_exclude.iter().map(String::as_str).collect();
    full_list
        .iter()
        .filter(|item| !exclude.contains(item.as_str()))
        .cloned()
        .collect()
}

/// Given a template string and a list of available directive CSS selectors, computes matching
/// selectors and pipes split into eagerly-used (`regular`) and `@defer`-only (`defer_candidates`).
pub fn find_matching_directives_and_pipes(
    template: &str,
    directive_selectors: &[String],
) -> MatchingDirectivesAndPipes {
    let mut matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    for (idx, selector) in directive_selectors.iter().enumerate() {
        if let Ok(parsed_selectors) = CssSelector::parse(selector) {
            let fake_directive = SimpleDirectiveMeta {
                name: format!("Dir{idx}"),
                ref_key: format!("dir_{idx}_{selector}"),
                selector: Some(selector.clone()),
                match_source: MatchSource::Selector,
                ..SimpleDirectiveMeta::default()
            };
            matcher.add_selectables(&parsed_selectors, vec![fake_directive]);
        }
    }

    let html_parser = HtmlParser::new();
    let tokenize_opts = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        tokenize_blocks: Some(true),
        tokenize_let: Some(true),
        ..TokenizeOptions::default()
    };
    let raw_html = html_parser.parse(template, "", &tokenize_opts);
    let trimmed_html = remove_whitespaces(raw_html, true);
    let mut i18n_visitor = I18nMetaVisitor::new(false, true, true, None);
    let with_i18n = i18n_visitor.visit_all_with_errors(&trimmed_html.root_nodes);

    let expr_parser = Parser::new(Lexer::new());
    let schema = DomElementSchemaRegistry;
    let mut binding_parser = BindingParser::new(&expr_parser, &schema, Vec::new());
    let parsed_template = html_ast_to_render3_ast(
        &with_i18n.root_nodes,
        &mut binding_parser,
        Render3ParseOptions::default(),
    );

    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(parsed_template.nodes));

    let eager_directive_selectors: Vec<String> = bound
        .get_eagerly_used_directives()
        .into_iter()
        .filter_map(|d| d.selector)
        .collect();
    let all_matched_directive_selectors: Vec<String> = bound
        .get_used_directives()
        .into_iter()
        .filter_map(|d| d.selector)
        .collect();
    let eager_pipes = bound.get_eagerly_used_pipes();
    let all_pipes = bound.get_used_pipes();

    MatchingDirectivesAndPipes {
        directives: RegularAndDeferCandidates {
            defer_candidates: diff(&all_matched_directive_selectors, &eager_directive_selectors),
            regular: eager_directive_selectors,
        },
        pipes: RegularAndDeferCandidates {
            defer_candidates: diff(&all_pipes, &eager_pipes),
            regular: eager_pipes,
        },
    }
}

// ============================================================================
// Scope Arena
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ScopeId(usize);

#[derive(Debug, Clone)]
struct ScopeData {
    parent: Option<ScopeId>,
    root_key: Option<TaggedSpanKey>,
    deferred_block: Option<DeferredBlock>,
    named_entities: IndexMap<String, TemplateEntity>,
    element_like_in_scope: FxHashSet<TaggedSpanKey>,
    child_scopes: IndexMap<TaggedSpanKey, ScopeId>,
    is_deferred: bool,
}

#[derive(Debug, Clone, Default)]
struct ScopeArena {
    scopes: Vec<ScopeData>,
}

#[derive(Clone, Copy)]
enum ScopeInput<'a> {
    Nodes(&'a [Node]),
    Scoped(&'a ScopedNode),
}

impl ScopeArena {
    fn alloc(
        &mut self,
        parent: Option<ScopeId>,
        root_key: Option<TaggedSpanKey>,
        root_node: Option<&ScopedNode>,
    ) -> ScopeId {
        let deferred_block = match root_node {
            Some(ScopedNode::DeferredBlock(d)) => Some(d.clone()),
            _ => None,
        };
        let is_deferred = if let Some(parent_id) = parent
            && self.scopes[parent_id.0].is_deferred
        {
            true
        } else {
            deferred_block.is_some()
        };

        let id = ScopeId(self.scopes.len());
        self.scopes.push(ScopeData {
            parent,
            root_key,
            deferred_block,
            named_entities: IndexMap::new(),
            element_like_in_scope: FxHashSet::default(),
            child_scopes: IndexMap::new(),
            is_deferred,
        });
        id
    }

    fn apply(input: ScopeInput<'_>) -> (Self, ScopeId) {
        let mut arena = Self::default();
        let root_id = arena.alloc(None, None, None);
        {
            let mut builder = ScopeBuilder {
                arena: &mut arena,
                current: root_id,
            };
            builder.ingest(input);
        }
        (arena, root_id)
    }

    fn lookup(&self, scope_id: ScopeId, name: &str) -> Option<&TemplateEntity> {
        let mut current = Some(scope_id);
        while let Some(id) = current {
            let data = &self.scopes[id.0];
            if let Some(entity) = data.named_entities.get(name) {
                return Some(entity);
            }
            current = data.parent;
        }
        None
    }

    fn get_child_scope(&self, scope_id: ScopeId, node: &ScopedNode) -> ScopeId {
        let key = TaggedSpanKey::from_scoped(node);
        *self.scopes[scope_id.0]
            .child_scopes
            .get(&key)
            .unwrap_or_else(|| panic!("Assertion error: child scope for node not found"))
    }

    fn get_enclosing_defer_blocks(&self, scope_id: ScopeId) -> Vec<DeferredBlock> {
        let mut blocks = Vec::new();
        let mut current = Some(scope_id);
        while let Some(id) = current {
            let data = &self.scopes[id.0];
            if let Some(block) = &data.deferred_block {
                blocks.push(block.clone());
            }
            current = data.parent;
        }
        blocks.reverse();
        blocks
    }
}

struct ScopeBuilder<'a> {
    arena: &'a mut ScopeArena,
    current: ScopeId,
}

impl ScopeBuilder<'_> {
    fn ingest(&mut self, input: ScopeInput<'_>) {
        match input {
            ScopeInput::Nodes(nodes) => {
                for node in nodes {
                    node.visit(self);
                }
            }
            ScopeInput::Scoped(scoped) => match scoped {
                ScopedNode::Template(tpl) => {
                    for var in &tpl.variables {
                        self.visit_variable(var);
                    }
                    for child in &tpl.children {
                        child.visit(self);
                    }
                }
                ScopedNode::IfBlockBranch(branch) => {
                    if let Some(alias) = &branch.expression_alias {
                        self.visit_variable(alias);
                    }
                    for child in &branch.children {
                        child.visit(self);
                    }
                }
                ScopedNode::ForLoopBlock(block) => {
                    self.visit_variable(&block.item);
                    for var in &block.context_variables {
                        self.visit_variable(var);
                    }
                    for child in &block.children {
                        child.visit(self);
                    }
                }
                ScopedNode::BoundaryErrorBlock(block) => {
                    for var in &block.context_variables {
                        self.visit_variable(var);
                    }
                    for child in &block.children {
                        child.visit(self);
                    }
                }
                ScopedNode::SwitchBlockCaseGroup(g) => {
                    for child in &g.children {
                        child.visit(self);
                    }
                }
                ScopedNode::ForLoopBlockEmpty(e) => {
                    for child in &e.children {
                        child.visit(self);
                    }
                }
                ScopedNode::DeferredBlock(d) => {
                    for child in &d.children {
                        child.visit(self);
                    }
                }
                ScopedNode::DeferredBlockError(e) => {
                    for child in &e.children {
                        child.visit(self);
                    }
                }
                ScopedNode::DeferredBlockPlaceholder(p) => {
                    for child in &p.children {
                        child.visit(self);
                    }
                }
                ScopedNode::DeferredBlockLoading(l) => {
                    for child in &l.children {
                        child.visit(self);
                    }
                }
                ScopedNode::ContentBlock(c) => {
                    for child in &c.children {
                        child.visit(self);
                    }
                }
                ScopedNode::BoundaryBlock(b) => {
                    for child in &b.children {
                        child.visit(self);
                    }
                }
                ScopedNode::Content(c) => {
                    for child in &c.children {
                        child.visit(self);
                    }
                }
                ScopedNode::HostElement(_) => {}
            },
        }
    }

    fn maybe_declare(&mut self, entity: TemplateEntity) {
        let scope = &mut self.arena.scopes[self.current.0];
        let name = entity.name().to_string();
        scope.named_entities.entry(name).or_insert(entity);
    }

    fn add_element_like_key(&mut self, key: TaggedSpanKey) {
        self.arena.scopes[self.current.0]
            .element_like_in_scope
            .insert(key);
    }

    fn ingest_scoped_node(&mut self, node: ScopedNode) {
        let key = TaggedSpanKey::from_scoped(&node);
        let child_id = self.arena.alloc(Some(self.current), Some(key), Some(&node));
        {
            let mut child_builder = ScopeBuilder {
                arena: self.arena,
                current: child_id,
            };
            child_builder.ingest(ScopeInput::Scoped(&node));
        }
        self.arena.scopes[self.current.0]
            .child_scopes
            .insert(key, child_id);
    }
}

impl Visitor for ScopeBuilder<'_> {
    type Result = ();

    fn visit_element(&mut self, element: &Element) {
        for r in &element.references {
            self.visit_reference(r);
        }
        for child in &element.children {
            child.visit(self);
        }
        self.add_element_like_key(TaggedSpanKey(
            1,
            element.source_span.start.offset,
            element.source_span.end.offset,
            element.start_source_span.end.offset,
        ));
    }

    fn visit_template(&mut self, template: &Template) {
        let extra = template
            .template_attrs
            .first()
            .map_or(usize::MAX, |ta| match ta {
                TemplateAttr::Text(a) => a.source_span.start.offset,
                TemplateAttr::Bound(b) => b.source_span.start.offset,
            });
        self.add_element_like_key(TaggedSpanKey(
            2,
            template.source_span.start.offset,
            template.source_span.end.offset,
            extra,
        ));
        for r in &template.references {
            self.visit_reference(r);
        }
        self.ingest_scoped_node(ScopedNode::Template(template.clone()));
    }

    fn visit_variable(&mut self, variable: &Variable) {
        self.maybe_declare(TemplateEntity::Variable(variable.clone()));
    }

    fn visit_reference(&mut self, reference: &Reference) {
        self.maybe_declare(TemplateEntity::Reference(reference.clone()));
    }

    fn visit_deferred_block(&mut self, deferred: &DeferredBlock) {
        self.ingest_scoped_node(ScopedNode::DeferredBlock(deferred.clone()));
        if let Some(p) = &deferred.placeholder {
            p.visit(self);
        }
        if let Some(l) = &deferred.loading {
            l.visit(self);
        }
        if let Some(e) = &deferred.error {
            e.visit(self);
        }
    }

    fn visit_deferred_block_placeholder(&mut self, block: &DeferredBlockPlaceholder) {
        self.ingest_scoped_node(ScopedNode::DeferredBlockPlaceholder(block.clone()));
    }

    fn visit_deferred_block_error(&mut self, block: &DeferredBlockError) {
        self.ingest_scoped_node(ScopedNode::DeferredBlockError(block.clone()));
    }

    fn visit_deferred_block_loading(&mut self, block: &DeferredBlockLoading) {
        self.ingest_scoped_node(ScopedNode::DeferredBlockLoading(block.clone()));
    }

    fn visit_boundary_block(&mut self, block: &BoundaryBlock) {
        self.ingest_scoped_node(ScopedNode::BoundaryBlock(block.clone()));
        for err in &block.error_blocks {
            err.visit(self);
        }
    }

    fn visit_boundary_error_block(&mut self, block: &BoundaryErrorBlock) {
        self.ingest_scoped_node(ScopedNode::BoundaryErrorBlock(block.clone()));
    }

    fn visit_switch_block(&mut self, block: &SwitchBlock) {
        for group in &block.groups {
            group.visit(self);
        }
    }

    fn visit_switch_block_case(&mut self, _block: &SwitchBlockCase) {}

    fn visit_switch_block_case_group(&mut self, block: &SwitchBlockCaseGroup) {
        self.ingest_scoped_node(ScopedNode::SwitchBlockCaseGroup(block.clone()));
    }

    fn visit_switch_exhaustive_check(&mut self, _block: &SwitchExhaustiveCheck) {}

    fn visit_for_loop_block(&mut self, block: &ForLoopBlock) {
        self.ingest_scoped_node(ScopedNode::ForLoopBlock(block.clone()));
        if let Some(empty) = &block.empty {
            empty.visit(self);
        }
    }

    fn visit_for_loop_block_empty(&mut self, block: &ForLoopBlockEmpty) {
        self.ingest_scoped_node(ScopedNode::ForLoopBlockEmpty(block.clone()));
    }

    fn visit_if_block(&mut self, block: &IfBlock) {
        for branch in &block.branches {
            branch.visit(self);
        }
    }

    fn visit_if_block_branch(&mut self, block: &IfBlockBranch) {
        self.ingest_scoped_node(ScopedNode::IfBlockBranch(block.clone()));
    }

    fn visit_content(&mut self, content: &Content) {
        self.ingest_scoped_node(ScopedNode::Content(content.clone()));
    }

    fn visit_content_block(&mut self, block: &ContentBlock) {
        self.ingest_scoped_node(ScopedNode::ContentBlock(block.clone()));
    }

    fn visit_let_declaration(&mut self, decl: &LetDeclaration) {
        self.maybe_declare(TemplateEntity::LetDeclaration(decl.clone()));
    }

    fn visit_bound_attribute(&mut self, _attribute: &BoundAttribute) {}
    fn visit_bound_event(&mut self, _attribute: &BoundEvent) {}
    fn visit_bound_text(&mut self, _text: &BoundText) {}
    fn visit_text(&mut self, _text: &Text) {}
    fn visit_text_attribute(&mut self, _attribute: &TextAttribute) {}
    fn visit_icu(&mut self, _icu: &Icu) {}
    fn visit_deferred_trigger(&mut self, _trigger: &DeferredTrigger) {}
    fn visit_unknown_block(&mut self, _block: &UnknownBlock) {}
}

fn extract_scoped_node_entities(
    arena: &ScopeArena,
    _root_id: ScopeId,
    root_entities: &mut Vec<TemplateEntity>,
    scoped_entities: &mut FxHashMap<TaggedSpanKey, Vec<TemplateEntity>>,
) {
    let len = arena.scopes.len();
    let mut computed: Vec<IndexMap<String, TemplateEntity>> = Vec::with_capacity(len);
    for scope in &arena.scopes {
        let mut entities = match scope.parent {
            Some(parent_id) => computed[parent_id.0].clone(),
            None => IndexMap::new(),
        };
        for (k, v) in &scope.named_entities {
            entities.insert(k.clone(), v.clone());
        }
        computed.push(entities);
    }

    for (idx, map) in computed.into_iter().enumerate() {
        let list: Vec<TemplateEntity> = map.into_values().collect();
        if let Some(key) = arena.scopes[idx].root_key {
            scoped_entities.insert(key, list);
        } else {
            *root_entities = list;
        }
    }
}

// ============================================================================
// DirectiveBinder
// ============================================================================

/// Selector matcher mapping CSS selectors to lists of directives.
pub type DirectiveMatcher<DirectiveT> = SelectorMatcher<Vec<DirectiveT>>;

struct DirectiveBinder<'a, DirectiveT: DirectiveMeta> {
    directive_matcher: Option<&'a DirectiveMatcher<DirectiveT>>,
    foreign_matcher: Option<&'a SelectorlessMatcher<ForeignComponentMeta>>,
    directives: &'a mut IndexMap<TaggedSpanKey, Vec<DirectiveT>>,
    foreign_components: &'a mut FxHashMap<TaggedSpanKey, ForeignComponentMeta>,
    eager_directives: &'a mut Vec<DirectiveT>,
    bindings: &'a mut BucketMap<TaggedSpanKey, BindingNode, BindingConsumer<DirectiveT>>,
    references: &'a mut BucketMap<TaggedSpanKey, Reference, ReferenceTarget<DirectiveT>>,
    conflicting_host_directive_bindings:
        &'a mut FxHashMap<TaggedSpanKey, Vec<ConflictingHostDirectiveBinding<DirectiveT>>>,
    is_in_defer_block: bool,
}

impl<'a, DirectiveT: DirectiveMeta> DirectiveBinder<'a, DirectiveT> {
    #[allow(clippy::too_many_arguments)]
    fn apply(
        template: &[Node],
        directive_matcher: Option<&'a DirectiveMatcher<DirectiveT>>,
        foreign_matcher: Option<&'a SelectorlessMatcher<ForeignComponentMeta>>,
        directives: &'a mut IndexMap<TaggedSpanKey, Vec<DirectiveT>>,
        foreign_components: &'a mut FxHashMap<TaggedSpanKey, ForeignComponentMeta>,
        eager_directives: &'a mut Vec<DirectiveT>,
        bindings: &'a mut BucketMap<TaggedSpanKey, BindingNode, BindingConsumer<DirectiveT>>,
        references: &'a mut BucketMap<TaggedSpanKey, Reference, ReferenceTarget<DirectiveT>>,
        conflicting_host_directive_bindings: &'a mut FxHashMap<
            TaggedSpanKey,
            Vec<ConflictingHostDirectiveBinding<DirectiveT>>,
        >,
    ) {
        let mut binder = Self {
            directive_matcher,
            foreign_matcher,
            directives,
            foreign_components,
            eager_directives,
            bindings,
            references,
            conflicting_host_directive_bindings,
            is_in_defer_block: false,
        };
        for node in template {
            node.visit(&mut binder);
        }
    }

    fn visit_element_internal(&mut self, element: &Element) {
        let owner_key = TaggedSpanKey(
            1,
            element.source_span.start.offset,
            element.source_span.end.offset,
            element.start_source_span.end.offset,
        );
        let mut matched_directives: Vec<DirectiveT> = Vec::new();

        if let Some(matcher) = self.directive_matcher {
            let css_selector = create_css_selector_from_node(element);
            matcher.match_selector(&css_selector, |_, results| {
                matched_directives.extend(results.iter().cloned());
            });
            let deduped = self.track_matched_directives(owner_key, matched_directives.clone());
            if !element.references.is_empty()
                || !element.inputs.is_empty()
                || !element.attributes.is_empty()
                || !element.outputs.is_empty()
            {
                let owner_node = DirectiveOwnerNode::Element(element.clone());
                self.bind_element_or_template_refs_and_attrs(
                    &owner_node,
                    &element.references,
                    &element.inputs,
                    &element.attributes,
                    &[],
                    &element.outputs,
                    &deduped,
                );
            }
        } else {
            for r in &element.references {
                if r.value.trim().is_empty() {
                    self.references.insert(
                        TaggedSpanKey::from_span(99, &r.source_span),
                        r.clone(),
                        ReferenceTarget::Element(element.clone()),
                    );
                }
            }
        }

        if let Some(foreign_matcher) = self.foreign_matcher {
            let foreign_matches = foreign_matcher.match_name(&element.name);
            if let Some(first_foreign) = foreign_matches.first() {
                assert!(
                    matched_directives.is_empty(),
                    "Conflict: Element '{}' matches both an Angular directive and a foreign component.",
                    element.name
                );
                self.foreign_components
                    .insert(owner_key, first_foreign.clone());
            }
        }

        for child in &element.children {
            child.visit(self);
        }
    }

    fn visit_template_internal(&mut self, template: &Template) {
        let extra = template
            .template_attrs
            .first()
            .map_or(usize::MAX, |ta| match ta {
                TemplateAttr::Text(a) => a.source_span.start.offset,
                TemplateAttr::Bound(b) => b.source_span.start.offset,
            });
        let owner_key = TaggedSpanKey(
            2,
            template.source_span.start.offset,
            template.source_span.end.offset,
            extra,
        );

        if let Some(matcher) = self.directive_matcher {
            let mut matched_directives: Vec<DirectiveT> = Vec::new();
            let css_selector = create_css_selector_from_node(template);
            matcher.match_selector(&css_selector, |_, results| {
                matched_directives.extend(results.iter().cloned());
            });
            let deduped = self.track_matched_directives(owner_key, matched_directives);
            if !template.references.is_empty()
                || !template.inputs.is_empty()
                || !template.attributes.is_empty()
                || !template.template_attrs.is_empty()
                || !template.outputs.is_empty()
            {
                let owner_node = DirectiveOwnerNode::Template(template.clone());
                self.bind_element_or_template_refs_and_attrs(
                    &owner_node,
                    &template.references,
                    &template.inputs,
                    &template.attributes,
                    &template.template_attrs,
                    &template.outputs,
                    &deduped,
                );
            }
        } else {
            for r in &template.references {
                if r.value.trim().is_empty() {
                    self.references.insert(
                        TaggedSpanKey::from_span(99, &r.source_span),
                        r.clone(),
                        ReferenceTarget::Template(template.clone()),
                    );
                }
            }
        }

        for child in &template.children {
            child.visit(self);
        }
    }

    fn track_matched_directives(
        &mut self,
        owner_key: TaggedSpanKey,
        matched_directives: Vec<DirectiveT>,
    ) -> Vec<DirectiveT> {
        if matched_directives.is_empty() {
            return matched_directives;
        }
        let deduped = self.dedupe_and_merge_directives(owner_key, matched_directives);
        self.directives.insert(owner_key, deduped.clone());
        if !self.is_in_defer_block {
            self.eager_directives.extend(deduped.iter().cloned());
        }
        deduped
    }

    fn dedupe_and_merge_directives(
        &mut self,
        owner_key: TaggedSpanKey,
        matches: Vec<DirectiveT>,
    ) -> Vec<DirectiveT> {
        if matches.is_empty()
            || matches
                .iter()
                .all(|dir| dir.match_source() == MatchSource::Selector)
        {
            return matches;
        }

        let mut selector_matches: IndexSet<String> = IndexSet::new();
        let mut host_directives: IndexMap<String, Vec<DirectiveT>> = IndexMap::new();
        let mut merged_host_directives: IndexMap<String, DirectiveT> = IndexMap::new();

        for dir in &matches {
            if dir.match_source() == MatchSource::Selector {
                selector_matches.insert(dir.ref_key().to_string());
            } else {
                host_directives
                    .entry(dir.ref_key().to_string())
                    .or_default()
                    .push(dir.clone());
            }
        }

        for (key, dirs) in host_directives {
            if selector_matches.contains(&key) {
                continue;
            }
            if dirs.len() == 1 {
                merged_host_directives.insert(key, dirs.into_iter().next().unwrap());
                continue;
            }

            let mut inputs_acc: IndexMap<String, InputOrOutput> = IndexMap::new();
            let mut outputs_acc: IndexMap<String, InputOrOutput> = IndexMap::new();

            for dir in &dirs {
                self.merge_mapping(
                    owner_key,
                    dir,
                    ConflictingBindingKind::Input,
                    &mut inputs_acc,
                    dir.inputs(),
                );
                self.merge_mapping(
                    owner_key,
                    dir,
                    ConflictingBindingKind::Output,
                    &mut outputs_acc,
                    dir.outputs(),
                );
            }

            let merged = dirs[0].with_merged_bindings(
                ClassPropertyMapping::from_entries(inputs_acc),
                ClassPropertyMapping::from_entries(outputs_acc),
            );
            merged_host_directives.insert(key, merged);
        }

        let mut result = Vec::with_capacity(matches.len());
        for dir in matches {
            if dir.match_source() == MatchSource::Selector {
                result.push(dir);
            } else if let Some(merged) = merged_host_directives.shift_remove(dir.ref_key()) {
                result.push(merged);
            }
        }
        result
    }

    fn merge_mapping(
        &mut self,
        owner_key: TaggedSpanKey,
        directive: &DirectiveT,
        kind: ConflictingBindingKind,
        accumulator: &mut IndexMap<String, InputOrOutput>,
        bindings: &ClassPropertyMapping,
    ) {
        for binding in bindings {
            let Some(existing) = accumulator.get(&binding.class_property_name) else {
                accumulator.insert(binding.class_property_name.clone(), binding.clone());
                continue;
            };

            if existing.binding_property_name == binding.binding_property_name
                && existing.class_property_name == binding.class_property_name
                && existing.is_signal == binding.is_signal
            {
                continue;
            }

            let conflicts = self
                .conflicting_host_directive_bindings
                .entry(owner_key)
                .or_default();

            if let Some(conflict) = conflicts.iter_mut().find(|c| {
                c.directive.ref_key() == directive.ref_key()
                    && c.kind == kind
                    && c.class_property_name == binding.class_property_name
            }) {
                conflict
                    .conflicting_aliases
                    .insert(binding.binding_property_name.clone());
            } else {
                let mut aliases = IndexSet::new();
                aliases.insert(existing.binding_property_name.clone());
                aliases.insert(binding.binding_property_name.clone());
                conflicts.push(ConflictingHostDirectiveBinding {
                    directive: directive.clone(),
                    class_property_name: existing.class_property_name.clone(),
                    conflicting_aliases: aliases,
                    kind,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_element_or_template_refs_and_attrs(
        &mut self,
        node: &DirectiveOwnerNode,
        references: &[Reference],
        inputs: &[BoundAttribute],
        attributes: &[TextAttribute],
        template_attrs: &[TemplateAttr],
        outputs: &[BoundEvent],
        directives: &[DirectiveT],
    ) {
        for r in references {
            if r.value.trim().is_empty() {
                if let Some(comp) = directives.iter().find(|d| d.is_component()) {
                    self.references.insert(
                        TaggedSpanKey::from_span(99, &r.source_span),
                        r.clone(),
                        ReferenceTarget::Directive {
                            directive: comp.clone(),
                            node: node.clone(),
                        },
                    );
                } else {
                    let target = match node {
                        DirectiveOwnerNode::Element(el) => ReferenceTarget::Element(el.clone()),
                        DirectiveOwnerNode::Template(tpl) => ReferenceTarget::Template(tpl.clone()),
                    };
                    self.references.insert(
                        TaggedSpanKey::from_span(99, &r.source_span),
                        r.clone(),
                        target,
                    );
                }
            } else if let Some(exported) = directives.iter().find(|d| {
                d.export_as()
                    .is_some_and(|exports| exports.iter().any(|val| val == &r.value))
            }) {
                self.references.insert(
                    TaggedSpanKey::from_span(99, &r.source_span),
                    r.clone(),
                    ReferenceTarget::Directive {
                        directive: exported.clone(),
                        node: node.clone(),
                    },
                );
            }
        }

        let make_default_consumer = || match node {
            DirectiveOwnerNode::Element(el) => BindingConsumer::Element(el.clone()),
            DirectiveOwnerNode::Template(tpl) => BindingConsumer::Template(tpl.clone()),
        };

        let mut set_input_binding = |binding: BindingNode| {
            let consumer = directives
                .iter()
                .find(|d| d.inputs().has_binding_property_name(binding.name()))
                .map_or_else(make_default_consumer, |d| {
                    BindingConsumer::Directive(d.clone())
                });
            let key = TaggedSpanKey::from_span(binding.kind_tag(), binding.source_span());
            self.bindings.insert(key, binding, consumer);
        };

        for input in inputs {
            set_input_binding(BindingNode::BoundAttribute(input.clone()));
        }
        for attr in attributes {
            set_input_binding(BindingNode::TextAttribute(attr.clone()));
        }
        for tpl_attr in template_attrs {
            match tpl_attr {
                TemplateAttr::Text(t) => set_input_binding(BindingNode::TextAttribute(t.clone())),
                TemplateAttr::Bound(b) => set_input_binding(BindingNode::BoundAttribute(b.clone())),
            }
        }

        for output in outputs {
            let binding = BindingNode::BoundEvent(output.clone());
            let consumer = directives
                .iter()
                .find(|d| d.outputs().has_binding_property_name(binding.name()))
                .map_or_else(make_default_consumer, |d| {
                    BindingConsumer::Directive(d.clone())
                });
            let key = TaggedSpanKey::from_span(binding.kind_tag(), binding.source_span());
            self.bindings.insert(key, binding, consumer);
        }
    }
}

impl<DirectiveT: DirectiveMeta> Visitor for DirectiveBinder<'_, DirectiveT> {
    type Result = ();

    fn visit_element(&mut self, element: &Element) {
        self.visit_element_internal(element);
    }

    fn visit_template(&mut self, template: &Template) {
        self.visit_template_internal(template);
    }

    fn visit_deferred_block(&mut self, deferred: &DeferredBlock) {
        let was_in_defer = self.is_in_defer_block;
        self.is_in_defer_block = true;
        for child in &deferred.children {
            child.visit(self);
        }
        self.is_in_defer_block = was_in_defer;

        if let Some(p) = &deferred.placeholder {
            p.visit(self);
        }
        if let Some(l) = &deferred.loading {
            l.visit(self);
        }
        if let Some(e) = &deferred.error {
            e.visit(self);
        }
    }

    fn visit_deferred_block_placeholder(&mut self, block: &DeferredBlockPlaceholder) {
        for child in &block.children {
            child.visit(self);
        }
    }

    fn visit_deferred_block_error(&mut self, block: &DeferredBlockError) {
        for child in &block.children {
            child.visit(self);
        }
    }

    fn visit_deferred_block_loading(&mut self, block: &DeferredBlockLoading) {
        for child in &block.children {
            child.visit(self);
        }
    }

    fn visit_boundary_block(&mut self, block: &BoundaryBlock) {
        for child in &block.children {
            child.visit(self);
        }
        for err in &block.error_blocks {
            err.visit(self);
        }
    }

    fn visit_boundary_error_block(&mut self, block: &BoundaryErrorBlock) {
        for child in &block.children {
            child.visit(self);
        }
    }

    fn visit_switch_block(&mut self, block: &SwitchBlock) {
        for group in &block.groups {
            group.visit(self);
        }
    }

    fn visit_switch_block_case(&mut self, _block: &SwitchBlockCase) {}

    fn visit_switch_block_case_group(&mut self, block: &SwitchBlockCaseGroup) {
        for child in &block.children {
            child.visit(self);
        }
    }

    fn visit_switch_exhaustive_check(&mut self, _block: &SwitchExhaustiveCheck) {}

    fn visit_for_loop_block(&mut self, block: &ForLoopBlock) {
        block.item.visit(self);
        for v in &block.context_variables {
            v.visit(self);
        }
        for child in &block.children {
            child.visit(self);
        }
        if let Some(empty) = &block.empty {
            empty.visit(self);
        }
    }

    fn visit_for_loop_block_empty(&mut self, block: &ForLoopBlockEmpty) {
        for child in &block.children {
            child.visit(self);
        }
    }

    fn visit_if_block(&mut self, block: &IfBlock) {
        for branch in &block.branches {
            branch.visit(self);
        }
    }

    fn visit_if_block_branch(&mut self, block: &IfBlockBranch) {
        if let Some(alias) = &block.expression_alias {
            alias.visit(self);
        }
        for child in &block.children {
            child.visit(self);
        }
    }

    fn visit_content(&mut self, content: &Content) {
        for child in &content.children {
            child.visit(self);
        }
    }

    fn visit_content_block(&mut self, block: &ContentBlock) {
        for child in &block.children {
            child.visit(self);
        }
    }

    fn visit_variable(&mut self, _variable: &Variable) {}
    fn visit_reference(&mut self, _reference: &Reference) {}
    fn visit_text_attribute(&mut self, _attribute: &TextAttribute) {}
    fn visit_bound_attribute(&mut self, _attribute: &BoundAttribute) {}
    fn visit_bound_event(&mut self, _attribute: &BoundEvent) {}
    fn visit_text(&mut self, _text: &Text) {}
    fn visit_bound_text(&mut self, _text: &BoundText) {}
    fn visit_icu(&mut self, _icu: &Icu) {}
    fn visit_deferred_trigger(&mut self, _trigger: &DeferredTrigger) {}
    fn visit_unknown_block(&mut self, _block: &UnknownBlock) {}
    fn visit_let_declaration(&mut self, _decl: &LetDeclaration) {}
}

// ============================================================================
// TemplateBinder
// ============================================================================

struct TemplateBinder<'a> {
    arena: &'a ScopeArena,
    scope_id: ScopeId,
    root_node: Option<ScopedNode>,
    level: usize,
    expressions: &'a mut BucketMap<ExprSpanKey, AST, TemplateEntity>,
    symbols: &'a mut BucketMap<TaggedSpanKey, TemplateEntity, ScopedNode>,
    nesting_level: &'a mut FxHashMap<TaggedSpanKey, usize>,
    used_pipes: &'a mut IndexSet<String>,
    eager_pipes: &'a mut IndexSet<String>,
    defer_blocks: &'a mut Vec<(DeferredBlock, ScopeId)>,
    pipes: &'a mut BucketMap<ExprSpanKey, BindingPipe, Vec<DeferredBlock>>,
    arrow_param_scopes: Vec<Vec<String>>,
}

impl<'a> TemplateBinder<'a> {
    #[allow(clippy::too_many_arguments)]
    fn apply_with_scope(
        input: ScopeInput<'_>,
        arena: &'a ScopeArena,
        scope_id: ScopeId,
        expressions: &'a mut BucketMap<ExprSpanKey, AST, TemplateEntity>,
        symbols: &'a mut BucketMap<TaggedSpanKey, TemplateEntity, ScopedNode>,
        nesting_level: &'a mut FxHashMap<TaggedSpanKey, usize>,
        used_pipes: &'a mut IndexSet<String>,
        eager_pipes: &'a mut IndexSet<String>,
        defer_blocks: &'a mut Vec<(DeferredBlock, ScopeId)>,
        pipes: &'a mut BucketMap<ExprSpanKey, BindingPipe, Vec<DeferredBlock>>,
    ) {
        let root_node = match input {
            ScopeInput::Scoped(s @ ScopedNode::Template(_)) => Some(s.clone()),
            _ => None,
        };
        let mut binder = Self {
            arena,
            scope_id,
            root_node,
            level: 0,
            expressions,
            symbols,
            nesting_level,
            used_pipes,
            eager_pipes,
            defer_blocks,
            pipes,
            arrow_param_scopes: Vec::new(),
        };
        binder.ingest(input);
    }

    fn set_nesting(&mut self, node: &ScopedNode, level: usize) {
        self.nesting_level
            .insert(TaggedSpanKey::from_scoped(node), level);
    }

    fn register_symbol(&mut self, entity: TemplateEntity) {
        if let Some(root) = &self.root_node {
            let key = TaggedSpanKey::from_span(entity.kind_tag(), entity.source_span());
            self.symbols.insert(key, entity, root.clone());
        }
    }

    fn ingest(&mut self, input: ScopeInput<'_>) {
        match input {
            ScopeInput::Nodes(nodes) => {
                for node in nodes {
                    node.visit(self);
                }
            }
            ScopeInput::Scoped(scoped) => match scoped {
                ScopedNode::Template(tpl) => {
                    for var in &tpl.variables {
                        self.visit_variable(var);
                    }
                    for child in &tpl.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::IfBlockBranch(branch) => {
                    if let Some(alias) = &branch.expression_alias {
                        self.visit_variable(alias);
                    }
                    for child in &branch.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::ForLoopBlock(block) => {
                    self.visit_variable(&block.item);
                    for var in &block.context_variables {
                        self.visit_variable(var);
                    }
                    if let Some(track_by) = &block.track_by {
                        self.visit(&track_by.ast);
                    }
                    for child in &block.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::DeferredBlock(deferred) => {
                    assert!(
                        self.arena.scopes[self.scope_id.0].deferred_block.as_ref()
                            == Some(deferred),
                        "Assertion error: resolved incorrect scope for deferred block"
                    );
                    self.defer_blocks.push((deferred.clone(), self.scope_id));
                    for child in &deferred.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::BoundaryErrorBlock(block) => {
                    for var in &block.context_variables {
                        self.visit_variable(var);
                    }
                    if let Some(expr) = &block.expression {
                        self.visit(expr);
                    }
                    for child in &block.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::SwitchBlockCaseGroup(g) => {
                    for child in &g.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::ForLoopBlockEmpty(e) => {
                    for child in &e.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::DeferredBlockError(e) => {
                    for child in &e.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::DeferredBlockPlaceholder(p) => {
                    for child in &p.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::DeferredBlockLoading(l) => {
                    for child in &l.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::ContentBlock(c) => {
                    for child in &c.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::BoundaryBlock(b) => {
                    for child in &b.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::Content(c) => {
                    for child in &c.children {
                        child.visit(self);
                    }
                    self.set_nesting(scoped, self.level);
                }
                ScopedNode::HostElement(h) => {
                    for binding in &h.bindings {
                        self.visit_bound_attribute(binding);
                    }
                    for listener in &h.listeners {
                        self.visit_bound_event(listener);
                    }
                    self.set_nesting(scoped, 0);
                }
            },
        }
    }

    fn ingest_scoped_node(&mut self, node: ScopedNode) {
        self.ingest_scoped_node_ref(node);
    }
}

impl Visitor for TemplateBinder<'_> {
    type Result = ();

    fn visit_element(&mut self, element: &Element) {
        for attr in &element.attributes {
            self.visit_text_attribute(attr);
        }
        for input in &element.inputs {
            self.visit_bound_attribute(input);
        }
        for output in &element.outputs {
            self.visit_bound_event(output);
        }
        for reference in &element.references {
            self.visit_reference(reference);
        }
        for child in &element.children {
            child.visit(self);
        }
    }

    fn visit_template(&mut self, template: &Template) {
        for input in &template.inputs {
            self.visit_bound_attribute(input);
        }
        for output in &template.outputs {
            self.visit_bound_event(output);
        }
        for attr in &template.template_attrs {
            attr.visit(self);
        }
        for reference in &template.references {
            self.visit_reference(reference);
        }
        self.ingest_scoped_node(ScopedNode::Template(template.clone()));
    }

    fn visit_content(&mut self, content: &Content) {
        self.ingest_scoped_node(ScopedNode::Content(content.clone()));
    }

    fn visit_content_block(&mut self, block: &ContentBlock) {
        self.ingest_scoped_node(ScopedNode::ContentBlock(block.clone()));
    }

    fn visit_variable(&mut self, variable: &Variable) {
        self.register_symbol(TemplateEntity::Variable(variable.clone()));
    }

    fn visit_reference(&mut self, reference: &Reference) {
        self.register_symbol(TemplateEntity::Reference(reference.clone()));
    }

    fn visit_text_attribute(&mut self, _attribute: &TextAttribute) {}

    fn visit_bound_attribute(&mut self, attribute: &BoundAttribute) {
        self.visit(&attribute.value.ast);
    }

    fn visit_bound_event(&mut self, attribute: &BoundEvent) {
        self.visit(&attribute.handler.ast);
    }

    fn visit_text(&mut self, _text: &Text) {}

    fn visit_bound_text(&mut self, text: &BoundText) {
        self.visit(&text.value.ast);
    }

    fn visit_icu(&mut self, icu: &Icu) {
        for bt in icu.vars.values() {
            self.visit_bound_text(bt);
        }
        for ph in icu.placeholders.values() {
            match ph {
                IcuPlaceholderValue::Text(t) => self.visit_text(t),
                IcuPlaceholderValue::BoundText(bt) => self.visit_bound_text(bt),
            }
        }
    }

    fn visit_deferred_block(&mut self, deferred: &DeferredBlock) {
        self.ingest_scoped_node(ScopedNode::DeferredBlock(deferred.clone()));
        if let Some(when) = &deferred.triggers.when {
            self.visit(&when.value.ast);
        }
        if let Some(when) = &deferred.prefetch_triggers.when {
            self.visit(&when.value.ast);
        }
        if let Some(when) = &deferred.hydrate_triggers.when {
            self.visit(&when.value.ast);
        }
        if let Some(p) = &deferred.placeholder {
            p.visit(self);
        }
        if let Some(l) = &deferred.loading {
            l.visit(self);
        }
        if let Some(e) = &deferred.error {
            e.visit(self);
        }
    }

    fn visit_deferred_block_placeholder(&mut self, block: &DeferredBlockPlaceholder) {
        self.ingest_scoped_node(ScopedNode::DeferredBlockPlaceholder(block.clone()));
    }

    fn visit_deferred_block_error(&mut self, block: &DeferredBlockError) {
        self.ingest_scoped_node(ScopedNode::DeferredBlockError(block.clone()));
    }

    fn visit_deferred_block_loading(&mut self, block: &DeferredBlockLoading) {
        self.ingest_scoped_node(ScopedNode::DeferredBlockLoading(block.clone()));
    }

    fn visit_deferred_trigger(&mut self, trigger: &DeferredTrigger) {
        match trigger {
            DeferredTrigger::Bound(b) => self.visit(&b.value.ast),
            DeferredTrigger::Viewport(v) => {
                if let Some(opts) = &v.options {
                    let ast = AST::LiteralMap(opts.clone());
                    self.visit(&ast);
                }
            }
            _ => {}
        }
    }

    fn visit_switch_block(&mut self, block: &SwitchBlock) {
        self.visit(&block.expression.ast);
        for group in &block.groups {
            group.visit(self);
        }
        if let Some(check) = &block.exhaustive_check {
            check.visit(self);
        }
    }

    fn visit_switch_block_case(&mut self, block: &SwitchBlockCase) {
        if let Some(expr) = &block.expression {
            self.visit(&expr.ast);
        }
    }

    fn visit_switch_block_case_group(&mut self, block: &SwitchBlockCaseGroup) {
        for case_node in &block.cases {
            case_node.visit(self);
        }
        self.ingest_scoped_node(ScopedNode::SwitchBlockCaseGroup(block.clone()));
    }

    fn visit_switch_exhaustive_check(&mut self, block: &SwitchExhaustiveCheck) {
        if let Some(expr) = &block.expression {
            self.visit(&expr.ast);
        }
    }

    fn visit_for_loop_block(&mut self, block: &ForLoopBlock) {
        self.visit(&block.expression.ast);
        self.ingest_scoped_node(ScopedNode::ForLoopBlock(block.clone()));
        if let Some(empty) = &block.empty {
            empty.visit(self);
        }
    }

    fn visit_for_loop_block_empty(&mut self, block: &ForLoopBlockEmpty) {
        self.ingest_scoped_node(ScopedNode::ForLoopBlockEmpty(block.clone()));
    }

    fn visit_if_block(&mut self, block: &IfBlock) {
        for branch in &block.branches {
            branch.visit(self);
        }
    }

    fn visit_if_block_branch(&mut self, block: &IfBlockBranch) {
        if let Some(expr) = &block.expression {
            self.visit(&expr.ast);
        }
        self.ingest_scoped_node(ScopedNode::IfBlockBranch(block.clone()));
    }

    fn visit_boundary_block(&mut self, block: &BoundaryBlock) {
        self.ingest_scoped_node(ScopedNode::BoundaryBlock(block.clone()));
        for err in &block.error_blocks {
            err.visit(self);
        }
    }

    fn visit_boundary_error_block(&mut self, block: &BoundaryErrorBlock) {
        self.ingest_scoped_node(ScopedNode::BoundaryErrorBlock(block.clone()));
    }

    fn visit_unknown_block(&mut self, _block: &UnknownBlock) {}

    fn visit_let_declaration(&mut self, decl: &LetDeclaration) {
        self.visit(&decl.value.ast);
        self.register_symbol(TemplateEntity::LetDeclaration(decl.clone()));
    }
}

impl TemplateBinder<'_> {
    #[inline]
    fn ingest_scoped_node_ref(&mut self, node: ScopedNode) {
        let child_scope_id = self.arena.get_child_scope(self.scope_id, &node);
        let mut child_binder = TemplateBinder {
            arena: self.arena,
            scope_id: child_scope_id,
            root_node: Some(node),
            level: self.level + 1,
            expressions: self.expressions,
            symbols: self.symbols,
            nesting_level: self.nesting_level,
            used_pipes: self.used_pipes,
            eager_pipes: self.eager_pipes,
            defer_blocks: self.defer_blocks,
            pipes: self.pipes,
            arrow_param_scopes: Vec::new(),
        };
        let root_copy = child_binder.root_node.clone().unwrap();
        child_binder.ingest(ScopeInput::Scoped(&root_copy));
    }
    fn is_arrow_param(&self, name: &str) -> bool {
        self.arrow_param_scopes
            .iter()
            .rev()
            .any(|params| params.iter().any(|p| p == name))
    }
}

impl RecursiveAstVisitor for TemplateBinder<'_> {
    fn visit_arrow_function(&mut self, ast: &crate::expression_parser::ast::ArrowFunction) {
        let params: Vec<String> = ast.parameters.iter().map(|p| p.name.clone()).collect();
        self.arrow_param_scopes.push(params);
        self.visit(&ast.body);
        self.arrow_param_scopes.pop();
    }
    fn visit_pipe(&mut self, ast: &BindingPipe) {
        if !self.used_pipes.contains(&ast.name) {
            self.used_pipes.insert(ast.name.clone());
        }
        let is_deferred = self.arena.scopes[self.scope_id.0].is_deferred;
        if !is_deferred && !self.eager_pipes.contains(&ast.name) {
            self.eager_pipes.insert(ast.name.clone());
        }
        if is_deferred {
            let enclosing = self.arena.get_enclosing_defer_blocks(self.scope_id);
            if !enclosing.is_empty() {
                self.pipes
                    .insert(ExprSpanKey::from_pipe(ast), ast.clone(), enclosing);
            }
        }
        self.visit(&ast.exp);
        self.visit_all(&ast.args);
    }

    fn visit_property_read(&mut self, ast: &PropertyRead) {
        if matches!(*ast.receiver, AST::ImplicitReceiver(_))
            && !self.is_arrow_param(&ast.name)
            && let Some(target) = self.arena.lookup(self.scope_id, &ast.name)
        {
            let full_ast = AST::PropertyRead(ast.clone());
            self.expressions
                .insert(ExprSpanKey::from_ast(&full_ast), full_ast, target.clone());
        }
        self.visit(&ast.receiver);
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) {
        if matches!(*ast.receiver, AST::ImplicitReceiver(_))
            && !self.is_arrow_param(&ast.name)
            && let Some(target) = self.arena.lookup(self.scope_id, &ast.name)
        {
            let full_ast = AST::SafePropertyRead(ast.clone());
            self.expressions
                .insert(ExprSpanKey::from_ast(&full_ast), full_ast, target.clone());
        }
        self.visit(&ast.receiver);
    }
}

// ============================================================================
// R3TargetBinder & R3BoundTarget
// ============================================================================

/// Binds a [`Target`] against available directives and foreign components, producing an
/// [`R3BoundTarget`].
pub struct R3TargetBinder<'a, DirectiveT: DirectiveMeta> {
    directive_matcher: Option<&'a DirectiveMatcher<DirectiveT>>,
    foreign_component_matcher: Option<&'a SelectorlessMatcher<ForeignComponentMeta>>,
}

impl<'a, DirectiveT: DirectiveMeta> R3TargetBinder<'a, DirectiveT> {
    pub fn new(
        directive_matcher: Option<&'a DirectiveMatcher<DirectiveT>>,
        foreign_component_matcher: Option<&'a SelectorlessMatcher<ForeignComponentMeta>>,
    ) -> Self {
        Self {
            directive_matcher,
            foreign_component_matcher,
        }
    }
}

impl<DirectiveT: DirectiveMeta> TargetBinder<DirectiveT> for R3TargetBinder<'_, DirectiveT> {
    type Bound = R3BoundTarget<DirectiveT>;

    fn bind(&self, target: Target<DirectiveT>) -> R3BoundTarget<DirectiveT> {
        assert!(
            target.template.is_some() || target.host.is_some(),
            "Empty bound targets are not supported"
        );

        let mut directives: IndexMap<TaggedSpanKey, Vec<DirectiveT>> = IndexMap::new();
        let mut foreign_components: FxHashMap<TaggedSpanKey, ForeignComponentMeta> =
            FxHashMap::default();
        let mut eager_directives: Vec<DirectiveT> = Vec::new();
        let mut bindings: BucketMap<TaggedSpanKey, BindingNode, BindingConsumer<DirectiveT>> =
            BucketMap::default();
        let mut references: BucketMap<TaggedSpanKey, Reference, ReferenceTarget<DirectiveT>> =
            BucketMap::default();
        let mut root_entities: Vec<TemplateEntity> = Vec::new();
        let mut scoped_node_entities: FxHashMap<TaggedSpanKey, Vec<TemplateEntity>> =
            FxHashMap::default();
        let mut expressions: BucketMap<ExprSpanKey, AST, TemplateEntity> = BucketMap::default();
        let mut symbols: BucketMap<TaggedSpanKey, TemplateEntity, ScopedNode> =
            BucketMap::default();
        let mut nesting_level: FxHashMap<TaggedSpanKey, usize> = FxHashMap::default();
        let mut used_pipes: IndexSet<String> = IndexSet::new();
        let mut eager_pipes: IndexSet<String> = IndexSet::new();
        let mut defer_blocks: Vec<(DeferredBlock, ScopeId)> = Vec::new();
        let mut pipes: BucketMap<ExprSpanKey, BindingPipe, Vec<DeferredBlock>> =
            BucketMap::default();
        let mut conflicting_host_directive_bindings: FxHashMap<
            TaggedSpanKey,
            Vec<ConflictingHostDirectiveBinding<DirectiveT>>,
        > = FxHashMap::default();

        let mut template_arena = ScopeArena::default();

        if let Some(template_nodes) = &target.template {
            let (arena, root_scope_id) = ScopeArena::apply(ScopeInput::Nodes(template_nodes));
            extract_scoped_node_entities(
                &arena,
                root_scope_id,
                &mut root_entities,
                &mut scoped_node_entities,
            );

            DirectiveBinder::apply(
                template_nodes,
                self.directive_matcher,
                self.foreign_component_matcher,
                &mut directives,
                &mut foreign_components,
                &mut eager_directives,
                &mut bindings,
                &mut references,
                &mut conflicting_host_directive_bindings,
            );

            TemplateBinder::apply_with_scope(
                ScopeInput::Nodes(template_nodes),
                &arena,
                root_scope_id,
                &mut expressions,
                &mut symbols,
                &mut nesting_level,
                &mut used_pipes,
                &mut eager_pipes,
                &mut defer_blocks,
                &mut pipes,
            );
            template_arena = arena;
        }

        if let Some(host) = &target.host {
            let key = TaggedSpanKey(
                3,
                host.node.source_span.start.offset,
                host.node.source_span.end.offset,
                0,
            );
            directives.insert(key, host.directives.clone());

            let host_scoped = ScopedNode::HostElement(host.node.clone());
            let (host_arena, host_scope_id) = ScopeArena::apply(ScopeInput::Scoped(&host_scoped));
            let mut unused_defer = Vec::new();
            TemplateBinder::apply_with_scope(
                ScopeInput::Scoped(&host_scoped),
                &host_arena,
                host_scope_id,
                &mut expressions,
                &mut symbols,
                &mut nesting_level,
                &mut used_pipes,
                &mut eager_pipes,
                &mut unused_defer,
                &mut pipes,
            );
        }

        let mut deferred_blocks_vec = Vec::with_capacity(defer_blocks.len());
        let mut deferred_scopes_map: FxHashMap<TaggedSpanKey, ScopeId> = FxHashMap::default();
        for (block, scope_id) in defer_blocks {
            deferred_scopes_map.insert(TaggedSpanKey::from_span(6, &block.source_span), scope_id);
            deferred_blocks_vec.push(block);
        }

        R3BoundTarget {
            target,
            scope_arena: template_arena,
            directives,
            foreign_components,
            eager_directives,
            bindings,
            references,
            expr_targets: expressions,
            symbols,
            nesting_level,
            root_entities,
            scoped_node_entities,
            used_pipes,
            eager_pipes,
            deferred_blocks: deferred_blocks_vec,
            deferred_scopes: deferred_scopes_map,
            pipes,
            conflicting_host_directive_bindings,
        }
    }
}

/// Bound template/host metadata produced by [`R3TargetBinder`].
#[derive(Debug, Clone)]
pub struct R3BoundTarget<DirectiveT: DirectiveMeta> {
    target: Target<DirectiveT>,
    scope_arena: ScopeArena,
    directives: IndexMap<TaggedSpanKey, Vec<DirectiveT>>,
    foreign_components: FxHashMap<TaggedSpanKey, ForeignComponentMeta>,
    eager_directives: Vec<DirectiveT>,
    bindings: BucketMap<TaggedSpanKey, BindingNode, BindingConsumer<DirectiveT>>,
    references: BucketMap<TaggedSpanKey, Reference, ReferenceTarget<DirectiveT>>,
    expr_targets: BucketMap<ExprSpanKey, AST, TemplateEntity>,
    symbols: BucketMap<TaggedSpanKey, TemplateEntity, ScopedNode>,
    nesting_level: FxHashMap<TaggedSpanKey, usize>,
    root_entities: Vec<TemplateEntity>,
    scoped_node_entities: FxHashMap<TaggedSpanKey, Vec<TemplateEntity>>,
    used_pipes: IndexSet<String>,
    eager_pipes: IndexSet<String>,
    deferred_blocks: Vec<DeferredBlock>,
    deferred_scopes: FxHashMap<TaggedSpanKey, ScopeId>,
    pipes: BucketMap<ExprSpanKey, BindingPipe, Vec<DeferredBlock>>,
    conflicting_host_directive_bindings:
        FxHashMap<TaggedSpanKey, Vec<ConflictingHostDirectiveBinding<DirectiveT>>>,
}

impl<DirectiveT: DirectiveMeta> R3BoundTarget<DirectiveT> {
    fn find_entity_in_scope(&self, root_node: &ScopedNode, name: &str) -> Option<&TemplateEntity> {
        self.get_entities_in_scope(Some(root_node))
            .iter()
            .find(|entity| entity.name() == name)
    }

    fn reference_target_to_element(target: &ReferenceTarget<DirectiveT>) -> Option<Element> {
        match target {
            ReferenceTarget::Element(el) => Some(el.clone()),
            ReferenceTarget::Template(_) => None,
            ReferenceTarget::Directive { node, .. } => match node {
                DirectiveOwnerNode::Element(el) => Some(el.clone()),
                DirectiveOwnerNode::Template(_) => None,
            },
        }
    }
}

impl<DirectiveT: DirectiveMeta> BoundTarget<DirectiveT> for R3BoundTarget<DirectiveT> {
    fn target(&self) -> &Target<DirectiveT> {
        &self.target
    }

    fn get_directives_of_node(&self, node: &DirectiveOwner) -> Option<&[DirectiveT]> {
        self.directives
            .get(&TaggedSpanKey::from_owner(node))
            .map(Vec::as_slice)
    }

    fn get_foreign_component(&self, element: &Element) -> Option<&ForeignComponentMeta> {
        let key = TaggedSpanKey(
            1,
            element.source_span.start.offset,
            element.source_span.end.offset,
            element.start_source_span.end.offset,
        );
        self.foreign_components.get(&key)
    }

    fn get_reference_target(&self, reference: &Reference) -> Option<&ReferenceTarget<DirectiveT>> {
        let key = TaggedSpanKey::from_span(99, &reference.source_span);
        self.references.get(&key, reference)
    }

    fn get_consumer_of_binding(
        &self,
        binding: &BindingNode,
    ) -> Option<&BindingConsumer<DirectiveT>> {
        let key = TaggedSpanKey::from_span(binding.kind_tag(), binding.source_span());
        self.bindings.get(&key, binding)
    }

    fn get_expression_target(&self, expr: &AST) -> Option<&TemplateEntity> {
        self.expr_targets.get(&ExprSpanKey::from_ast(expr), expr)
    }

    fn get_definition_node_of_symbol(&self, symbol: &TemplateEntity) -> Option<&ScopedNode> {
        let key = TaggedSpanKey::from_span(symbol.kind_tag(), symbol.source_span());
        self.symbols.get(&key, symbol)
    }

    fn get_nesting_level(&self, node: &ScopedNode) -> usize {
        self.nesting_level
            .get(&TaggedSpanKey::from_scoped(node))
            .copied()
            .unwrap_or(0)
    }

    fn get_entities_in_scope(&self, node: Option<&ScopedNode>) -> &[TemplateEntity] {
        match node {
            None => &self.root_entities,
            Some(scoped) => self
                .scoped_node_entities
                .get(&TaggedSpanKey::from_scoped(scoped))
                .map_or(&[], Vec::as_slice),
        }
    }

    fn get_used_directives(&self) -> Vec<DirectiveT> {
        let mut out: Vec<DirectiveT> = Vec::new();
        for dirs in self.directives.values() {
            for dir in dirs {
                if !out.contains(dir) {
                    out.push(dir.clone());
                }
            }
        }
        out
    }

    fn get_eagerly_used_directives(&self) -> Vec<DirectiveT> {
        let mut out: Vec<DirectiveT> = Vec::new();
        for dir in &self.eager_directives {
            if !out.contains(dir) {
                out.push(dir.clone());
            }
        }
        out
    }

    fn get_used_pipes(&self) -> Vec<String> {
        self.used_pipes.iter().cloned().collect()
    }

    fn get_eagerly_used_pipes(&self) -> Vec<String> {
        self.eager_pipes.iter().cloned().collect()
    }

    fn get_defer_blocks(&self) -> &[DeferredBlock] {
        &self.deferred_blocks
    }

    fn get_deferred_trigger_target(
        &self,
        block: &DeferredBlock,
        trigger: &DeferredTrigger,
    ) -> Option<Element> {
        let reference_name = match trigger {
            DeferredTrigger::Interaction(t) => t.reference.as_deref(),
            DeferredTrigger::Viewport(t) => t.reference.as_deref(),
            DeferredTrigger::Hover(t) => t.reference.as_deref(),
            _ => return None,
        };

        let Some(name) = reference_name else {
            let mut target: Option<Element> = None;
            if let Some(placeholder) = &block.placeholder {
                for child in &placeholder.children {
                    if matches!(child, Node::Comment(_)) {
                        continue;
                    }
                    if target.is_some() {
                        return None;
                    }
                    if let Node::Element(el) = child {
                        target = Some(el.clone());
                    }
                }
            }
            return target;
        };

        let block_scoped = ScopedNode::DeferredBlock(block.clone());
        if let Some(entity @ TemplateEntity::Reference(outside_ref)) =
            self.find_entity_in_scope(&block_scoped, name)
            && self.get_definition_node_of_symbol(entity) != Some(&block_scoped)
            && let Some(target) = self.get_reference_target(outside_ref)
        {
            return Self::reference_target_to_element(target);
        }

        if let Some(placeholder) = &block.placeholder {
            let ph_scoped = ScopedNode::DeferredBlockPlaceholder(placeholder.clone());
            if let Some(TemplateEntity::Reference(ph_ref)) =
                self.find_entity_in_scope(&ph_scoped, name)
                && let Some(target_in_ph) = self.get_reference_target(ph_ref)
            {
                return Self::reference_target_to_element(target_in_ph);
            }
        }

        None
    }

    fn is_deferred(&self, node: &DirectiveOwner) -> bool {
        !self.get_defer_blocks_of_node(node).is_empty()
    }

    fn get_defer_blocks_of_node(&self, node: &DirectiveOwner) -> Vec<DeferredBlock> {
        if self.deferred_blocks.is_empty() {
            return Vec::new();
        }
        let mut blocks = Vec::new();
        let node_key = TaggedSpanKey::from_owner(node);

        for block in &self.deferred_blocks {
            let Some(&start_scope) = self
                .deferred_scopes
                .get(&TaggedSpanKey::from_span(6, &block.source_span))
            else {
                continue;
            };
            let mut stack = vec![start_scope];
            while let Some(current_id) = stack.pop() {
                let scope = &self.scope_arena.scopes[current_id.0];
                if scope.element_like_in_scope.contains(&node_key) {
                    blocks.push(block.clone());
                    break;
                }
                for &child_id in scope.child_scopes.values() {
                    stack.push(child_id);
                }
            }
        }

        blocks
    }

    fn get_defer_blocks_of_pipe(&self, ast: &BindingPipe) -> Vec<DeferredBlock> {
        if self.deferred_blocks.is_empty() {
            return Vec::new();
        }
        self.pipes
            .get(&ExprSpanKey::from_pipe(ast), ast)
            .cloned()
            .unwrap_or_default()
    }

    fn get_conflicting_host_directive_bindings(
        &self,
        node: &DirectiveOwner,
    ) -> Option<&[ConflictingHostDirectiveBinding<DirectiveT>]> {
        self.conflicting_host_directive_bindings
            .get(&TaggedSpanKey::from_owner(node))
            .map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::expression_parser::ast::Interpolation;

    fn parse_template_nodes(template: &str) -> Vec<Node> {
        let html_parser = HtmlParser::new();
        let tokenize_opts = TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            tokenize_blocks: Some(true),
            tokenize_let: Some(true),
            ..TokenizeOptions::default()
        };
        let raw_html = html_parser.parse(template, "test.html", &tokenize_opts);
        assert!(raw_html.errors.is_empty(), "{:?}", raw_html.errors);
        let trimmed = remove_whitespaces(raw_html, false);

        let expr_parser = Parser::new(Lexer::new());
        let schema = DomElementSchemaRegistry;
        let mut binding_parser = BindingParser::new(&expr_parser, &schema, Vec::new());
        let res = html_ast_to_render3_ast(
            &trimmed.root_nodes,
            &mut binding_parser,
            Render3ParseOptions::default(),
        );
        assert!(res.errors.is_empty(), "{:?}", res.errors);
        res.nodes
    }

    fn make_directive(
        name: &str,
        selector: &str,
        is_component: bool,
        inputs: &[(&str, &str)],
        outputs: &[(&str, &str)],
        export_as: Option<&[&str]>,
    ) -> SimpleDirectiveMeta {
        SimpleDirectiveMeta {
            name: name.to_string(),
            ref_key: format!("key_{name}"),
            selector: Some(selector.to_string()),
            is_component,
            inputs: ClassPropertyMapping::from_mapped_object(inputs.iter().copied()),
            outputs: ClassPropertyMapping::from_mapped_object(outputs.iter().copied()),
            export_as: export_as.map(|arr| arr.iter().map(|s| (*s).to_string()).collect()),
            match_source: MatchSource::Selector,
            ..SimpleDirectiveMeta::default()
        }
    }

    #[test]
    fn binds_directives_inputs_outputs_and_references() {
        let comp = make_directive(
            "UserCard",
            "user-card",
            true,
            &[("userProp", "user")],
            &[("selectedOut", "selected")],
            Some(&["cardApi"]),
        );
        let dir = make_directive(
            "HighlightDir",
            "[highlight]",
            false,
            &[("color", "highlight")],
            &[],
            Some(&["hl"]),
        );

        let mut matcher = SelectorMatcher::new();
        matcher.add_selectables(&CssSelector::parse("user-card").unwrap(), vec![comp.clone()]);
        matcher.add_selectables(&CssSelector::parse("[highlight]").unwrap(), vec![dir.clone()]);

        let nodes = parse_template_nodes(
            r#"<user-card [user]="currentUser" [highlight]="'yellow'" [id]="domId" (selected)="onSelect($event)" (click)="onDomClick()" #compRef #hlRef="hl" #unknownRef="missing"></user-card><div #divRef>{{compRef.title}}</div>"#,
        );

        let binder = R3TargetBinder::new(Some(&matcher), None);
        let bound = binder.bind(Target::from_template(nodes));

        let Node::Element(card_el) = &bound.target().template.as_ref().unwrap()[0] else {
            panic!("expected user-card Element");
        };
        let Node::Element(div_el) = &bound.target().template.as_ref().unwrap()[1] else {
            panic!("expected div Element");
        };

        let matched = bound
            .get_directives_of_node(&DirectiveOwner::Element(card_el.clone()))
            .unwrap();
        assert_eq!(matched, &[comp.clone(), dir.clone()]);
        assert_eq!(bound.get_used_directives(), vec![comp.clone(), dir.clone()]);
        assert_eq!(
            bound.get_eagerly_used_directives(),
            vec![comp.clone(), dir.clone()]
        );

        // Consumers of inputs and outputs
        assert_eq!(
            bound.get_consumer_of_binding(&BindingNode::BoundAttribute(card_el.inputs[0].clone())),
            Some(&BindingConsumer::Directive(comp.clone()))
        );
        assert_eq!(
            bound.get_consumer_of_binding(&BindingNode::BoundAttribute(card_el.inputs[1].clone())),
            Some(&BindingConsumer::Directive(dir.clone()))
        );
        assert_eq!(
            bound.get_consumer_of_binding(&BindingNode::BoundAttribute(card_el.inputs[2].clone())),
            Some(&BindingConsumer::Element(card_el.clone()))
        );
        assert_eq!(
            bound.get_consumer_of_binding(&BindingNode::BoundEvent(card_el.outputs[0].clone())),
            Some(&BindingConsumer::Directive(comp.clone()))
        );
        assert_eq!(
            bound.get_consumer_of_binding(&BindingNode::BoundEvent(card_el.outputs[1].clone())),
            Some(&BindingConsumer::Element(card_el.clone()))
        );

        // Reference targets
        assert_eq!(
            bound.get_reference_target(&card_el.references[0]),
            Some(&ReferenceTarget::Directive {
                directive: comp,
                node: DirectiveOwnerNode::Element(card_el.clone()),
            })
        );
        assert_eq!(
            bound.get_reference_target(&card_el.references[1]),
            Some(&ReferenceTarget::Directive {
                directive: dir,
                node: DirectiveOwnerNode::Element(card_el.clone()),
            })
        );
        assert_eq!(bound.get_reference_target(&card_el.references[2]), None);
        assert_eq!(
            bound.get_reference_target(&div_el.references[0]),
            Some(&ReferenceTarget::Element(div_el.clone()))
        );

        // Expression target resolution: `{{compRef.title}}` -> receiver `compRef` resolves to `#compRef`
        let Node::BoundText(bt) = &div_el.children[0] else {
            panic!("expected BoundText");
        };
        let AST::Interpolation(Interpolation { expressions, .. }) = &bt.value.ast else {
            panic!("expected Interpolation");
        };
        let AST::PropertyRead(outer_prop) = &expressions[0] else {
            panic!("expected outer PropertyRead");
        };
        assert_eq!(
            bound.get_expression_target(&outer_prop.receiver),
            Some(&TemplateEntity::Reference(card_el.references[0].clone()))
        );
    }

    #[test]
    fn binds_nested_scopes_variables_let_declarations_and_control_flow() {
        let ng_if = make_directive("NgIf", "[ngIf]", false, &[("ngIf", "ngIf")], &[], None);
        let mut matcher = SelectorMatcher::new();
        matcher.add_selectables(&CssSelector::parse("[ngIf]").unwrap(), vec![ng_if.clone()]);

        let nodes = parse_template_nodes(
            r#"
            @let rootLet = 42;
            @if (cond; as aliasVar) {
              @for (item of items; track item.id; let idx = $index) {
                <div *ngIf="item.visible as vis">{{rootLet}} {{aliasVar}} {{item.name}} {{idx}} {{vis}}</div>
              }
            }
            "#,
        );

        let binder = R3TargetBinder::new(Some(&matcher), None);
        let bound = binder.bind(Target::from_template(nodes));

        let tpl_nodes = bound.target().template.as_ref().unwrap();
        let Node::LetDeclaration(let_decl) = &tpl_nodes[0] else {
            panic!("expected LetDeclaration");
        };
        let Node::IfBlock(if_block) = &tpl_nodes[1] else {
            panic!("expected IfBlock");
        };
        let if_branch = &if_block.branches[0];
        let if_scoped = ScopedNode::IfBlockBranch(if_branch.clone());
        assert_eq!(bound.get_nesting_level(&if_scoped), 1);

        let Node::ForLoopBlock(for_block) = &if_branch.children[0] else {
            panic!("expected ForLoopBlock");
        };
        let for_scoped = ScopedNode::ForLoopBlock(for_block.clone());
        assert_eq!(bound.get_nesting_level(&for_scoped), 2);

        let Node::Template(ng_if_tpl) = &for_block.children[0] else {
            panic!("expected *ngIf Template");
        };
        let tpl_scoped = ScopedNode::Template(ng_if_tpl.clone());
        assert_eq!(bound.get_nesting_level(&tpl_scoped), 3);

        // Definition nodes of symbols
        assert_eq!(
            bound.get_definition_node_of_symbol(&TemplateEntity::LetDeclaration(let_decl.clone())),
            None
        );
        assert_eq!(
            bound.get_definition_node_of_symbol(&TemplateEntity::Variable(
                if_branch.expression_alias.clone().unwrap()
            )),
            Some(&if_scoped)
        );
        assert_eq!(
            bound.get_definition_node_of_symbol(&TemplateEntity::Variable(for_block.item.clone())),
            Some(&for_scoped)
        );
        assert_eq!(
            bound.get_definition_node_of_symbol(&TemplateEntity::Variable(
                ng_if_tpl.variables[0].clone()
            )),
            Some(&tpl_scoped)
        );

        // All entities visible inside the innermost `*ngIf` template scope
        let entities = bound.get_entities_in_scope(Some(&tpl_scoped));
        let names: Vec<&str> = entities.iter().map(TemplateEntity::name).collect();
        assert!(names.contains(&"rootLet"));
        assert!(names.contains(&"aliasVar"));
        assert!(names.contains(&"item"));
        assert!(names.contains(&"idx"));
        assert!(names.contains(&"vis"));

        // Verify expression targets inside interpolation
        let Node::Element(inner_div) = &ng_if_tpl.children[0] else {
            panic!("expected inner div");
        };
        let Node::BoundText(bt) = &inner_div.children[0] else {
            panic!("expected BoundText");
        };
        let AST::Interpolation(interp) = &bt.value.ast else {
            panic!("expected Interpolation");
        };
        assert_eq!(
            bound.get_expression_target(&interp.expressions[0]),
            Some(&TemplateEntity::LetDeclaration(let_decl.clone()))
        );
        assert_eq!(
            bound.get_expression_target(&interp.expressions[1]),
            Some(&TemplateEntity::Variable(
                if_branch.expression_alias.clone().unwrap()
            ))
        );
        let AST::PropertyRead(item_name_read) = &interp.expressions[2] else {
            panic!("expected PropertyRead for item.name");
        };
        assert_eq!(
            bound.get_expression_target(&item_name_read.receiver),
            Some(&TemplateEntity::Variable(for_block.item.clone()))
        );
        assert_eq!(
            bound.get_expression_target(&interp.expressions[4]),
            Some(&TemplateEntity::Variable(ng_if_tpl.variables[0].clone()))
        );
    }

    #[test]
    fn binds_defer_blocks_triggers_pipes_and_eager_vs_deferred_dependencies() {
        let eager_dir = make_directive("EagerComp", "eager-comp", true, &[], &[], None);
        let lazy_dir = make_directive("LazyComp", "lazy-comp", true, &[], &[], None);
        let mut matcher = SelectorMatcher::new();
        matcher.add_selectables(
            &CssSelector::parse("eager-comp").unwrap(),
            vec![eager_dir.clone()],
        );
        matcher.add_selectables(
            &CssSelector::parse("lazy-comp").unwrap(),
            vec![lazy_dir.clone()],
        );

        let nodes = parse_template_nodes(
            r"
            <button #outsideTrigger>Load</button>
            <eager-comp>{{val | eagerPipe}}</eager-comp>
            @defer (when cond | triggerPipe; on interaction(outsideTrigger), hover) {
              <lazy-comp>{{val | lazyPipe}}</lazy-comp>
            } @placeholder {
              <div #phRef>Placeholder</div>
            }
            ",
        );

        let binder = R3TargetBinder::new(Some(&matcher), None);
        let bound = binder.bind(Target::from_template(nodes));

        assert_eq!(bound.get_eagerly_used_directives(), vec![eager_dir.clone()]);
        assert_eq!(
            bound.get_used_directives(),
            vec![eager_dir.clone(), lazy_dir.clone()]
        );
        assert_eq!(
            bound.get_eagerly_used_pipes(),
            vec!["eagerPipe", "triggerPipe"]
        );
        assert_eq!(
            bound.get_used_pipes(),
            vec!["eagerPipe", "lazyPipe", "triggerPipe"]
        );

        let defer_blocks = bound.get_defer_blocks();
        assert_eq!(defer_blocks.len(), 1);
        let defer_block = &defer_blocks[0];

        let tpl_nodes = bound.target().template.as_ref().unwrap();
        let Node::Element(btn_el) = &tpl_nodes[0] else {
            panic!("expected button");
        };
        let Node::Element(eager_el) = &tpl_nodes[1] else {
            panic!("expected eager-comp");
        };
        let Node::Element(lazy_el) = &defer_block.children[0] else {
            panic!("expected lazy-comp");
        };
        let Node::Element(ph_div) = &defer_block.placeholder.as_ref().unwrap().children[0] else {
            panic!("expected placeholder div");
        };

        assert!(!bound.is_deferred(&DirectiveOwner::Element(eager_el.clone())));
        assert!(bound.is_deferred(&DirectiveOwner::Element(lazy_el.clone())));
        assert_eq!(
            bound.get_defer_blocks_of_node(&DirectiveOwner::Element(lazy_el.clone())),
            vec![defer_block.clone()]
        );

        // Trigger targets: explicit `#outsideTrigger` -> button, implicit `hover` -> single placeholder root div
        let interaction_trigger =
            DeferredTrigger::Interaction(defer_block.triggers.interaction.clone().unwrap());
        let hover_trigger = DeferredTrigger::Hover(defer_block.triggers.hover.clone().unwrap());
        assert_eq!(
            bound.get_deferred_trigger_target(defer_block, &interaction_trigger),
            Some(btn_el.clone())
        );
        assert_eq!(
            bound.get_deferred_trigger_target(defer_block, &hover_trigger),
            Some(ph_div.clone())
        );

        // Pipe enclosing defer blocks
        let Node::BoundText(lazy_bt) = &lazy_el.children[0] else {
            panic!("expected lazy BoundText");
        };
        let AST::Interpolation(lazy_interp) = &lazy_bt.value.ast else {
            panic!("expected Interpolation");
        };
        let AST::BindingPipe(lazy_pipe) = &lazy_interp.expressions[0] else {
            panic!("expected BindingPipe");
        };
        assert_eq!(
            bound.get_defer_blocks_of_pipe(lazy_pipe),
            vec![defer_block.clone()]
        );

        // High-level helper `find_matching_directives_and_pipes`
        let summary = find_matching_directives_and_pipes(
            "<eager-comp>{{x | p1}}</eager-comp>@defer {<lazy-comp>{{x | p2}}</lazy-comp>}",
            &[
                "eager-comp".to_string(),
                "lazy-comp".to_string(),
                "unused-comp".to_string(),
            ],
        );
        assert_eq!(summary.directives.regular, vec!["eager-comp"]);
        assert_eq!(summary.directives.defer_candidates, vec!["lazy-comp"]);
        assert_eq!(summary.pipes.regular, vec!["p1"]);
        assert_eq!(summary.pipes.defer_candidates, vec!["p2"]);
    }

    #[test]
    fn merges_host_directives_and_tracks_conflicts_and_foreign_components() {
        let host_dir_1 = SimpleDirectiveMeta {
            name: "SharedHostDir".to_string(),
            ref_key: "shared_host_key".to_string(),
            selector: None,
            inputs: ClassPropertyMapping::from_mapped_object([("prop", "aliasOne")]),
            match_source: MatchSource::HostDirective,
            ..SimpleDirectiveMeta::default()
        };
        let host_dir_2 = SimpleDirectiveMeta {
            name: "SharedHostDir".to_string(),
            ref_key: "shared_host_key".to_string(),
            selector: None,
            inputs: ClassPropertyMapping::from_mapped_object([("prop", "aliasTwo")]),
            match_source: MatchSource::HostDirective,
            ..SimpleDirectiveMeta::default()
        };
        let main_dir = make_directive("MainDir", "[main]", false, &[], &[], None);

        let mut matcher = SelectorMatcher::new();
        matcher.add_selectables(
            &CssSelector::parse("[main]").unwrap(),
            vec![host_dir_1, host_dir_2, main_dir],
        );

        let mut foreign_reg = HashMap::new();
        foreign_reg.insert(
            "ReactWidget".to_string(),
            vec![ForeignComponentMeta::new("ReactWidget")],
        );
        let foreign_matcher = SelectorlessMatcher::new(foreign_reg);

        let nodes = parse_template_nodes("<div main></div><ReactWidget />");
        let binder = R3TargetBinder::new(Some(&matcher), Some(&foreign_matcher));
        let bound = binder.bind(Target::from_template(nodes));

        let tpl_nodes = bound.target().template.as_ref().unwrap();
        let Node::Element(div_el) = &tpl_nodes[0] else {
            panic!("expected div");
        };
        let Node::Element(foreign_el) = &tpl_nodes[1] else {
            panic!("expected ReactWidget");
        };

        let div_owner = DirectiveOwner::Element(div_el.clone());
        let matched = bound.get_directives_of_node(&div_owner).unwrap();
        assert_eq!(matched.len(), 2); // Merged SharedHostDir + MainDir

        let conflicts = bound
            .get_conflicting_host_directive_bindings(&div_owner)
            .unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].class_property_name, "prop");
        assert_eq!(conflicts[0].kind, ConflictingBindingKind::Input);
        assert!(conflicts[0].conflicting_aliases.contains("aliasOne"));
        assert!(conflicts[0].conflicting_aliases.contains("aliasTwo"));

        assert_eq!(
            bound.get_foreign_component(foreign_el),
            Some(&ForeignComponentMeta::new("ReactWidget"))
        );

        // HostElement target binding
        let span = div_el.source_span.clone();
        let host_dir = make_directive(
            "HostTargetDir",
            "[hostDir]",
            false,
            &[("hostProp", "hostProp")],
            &[("hostClick", "hostClick")],
            None,
        );
        let host_el = crate::render3::r3_ast::HostElement::new(
            vec!["div".to_string()],
            div_el.inputs.clone(),
            div_el.outputs.clone(),
            span,
        );
        let bound_host = binder.bind(Target::from_host(host_el.clone(), vec![host_dir.clone()]));
        assert_eq!(
            bound_host.get_directives_of_node(&DirectiveOwner::HostElement(host_el.clone())),
            Some(&[host_dir][..])
        );
        assert_eq!(
            bound_host.get_nesting_level(&ScopedNode::HostElement(host_el)),
            0
        );
    }

    #[test]
    fn t2_binder_arrow_function_parameter_shadows_outer_let_and_for_variables() {
        let nodes = parse_template_nodes(
            "@let outerLet = 10; @for (item of items; track (outerLet) => outerLet.id) { {{ ((item) => item.name)(x) }} }",
        );

        let binder = R3TargetBinder::<SimpleDirectiveMeta>::new(None, None);
        let bound = binder.bind(Target::from_template(nodes.clone()));

        // Inside `(outerLet) => outerLet.id`, `outerLet` must NOT bind to `@let outerLet`
        let crate::render3::r3_ast::Node::ForLoopBlock(for_block) = &nodes[1] else {
            panic!("expected ForLoopBlock");
        };
        let track_ast = &for_block.track_by.as_ref().unwrap().ast;
        let AST::ArrowFunction(track_arrow) = track_ast else {
            panic!("expected ArrowFunction in track_by");
        };
        let AST::PropertyRead(outer_access) = track_arrow.body.as_ref() else {
            panic!("expected PropertyRead in arrow body");
        };
        assert!(
            bound.get_expression_target(&outer_access.receiver).is_none(),
            "arrow param `outerLet` must shadow outer @let declaration"
        );
    }
}
