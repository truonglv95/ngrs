//! Template and expression AST visitor extracting semantic identifiers for indexing.
//!
//! Port of `@angular/compiler/src/indexer/template.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler/src/indexer/template.ts`

use std::hash::Hash;

use indexmap::IndexSet;
use rustc_hash::FxHashMap;

use crate::expression_parser::ast::{
    AST, ASTWithSource, AbsoluteSourceSpan, BindingPipe, PropertyRead, RecursiveAstVisitor,
    SafePropertyRead, walk_ast,
};
use crate::render3::r3_ast as t;
use crate::render3::view::t2_api::{
    BindingNode, DirectiveOwnerNode, TemplateEntity,
};
use crate::util::ParseSourceSpan;

use super::api::{
    AbstractBoundTemplate, AttributeIdentifier, BoundAttributeIdentifier, BoundBindingConsumer,
    BoundReferenceTarget, ElementIdentifier, ElementOrTemplateIdentifier,
    ExpressionTargetIdentifier, IdentifierKind, IndexerError, LetDeclarationIdentifier,
    PipeIdentifier, PropertyIdentifier, ReferenceIdentifier, ReferenceIdentifierTarget, TargetNode,
    TemplateNodeIdentifier, TopLevelIdentifier, VariableIdentifier,
};

#[derive(Debug, Clone)]
struct CurrentAstWithSource {
    source: Option<String>,
    absolute_offset: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TargetCacheKey {
    kind_tag: u8,
    name: String,
    start_offset: usize,
    end_offset: usize,
}

impl TargetCacheKey {
    fn from_entity(entity: &TemplateEntity) -> Self {
        let span = entity.source_span();
        Self {
            kind_tag: entity.kind_tag(),
            name: entity.name().to_owned(),
            start_offset: span.start.offset,
            end_offset: span.end.offset,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DirectiveHostCacheKey {
    kind_tag: u8,
    name: String,
    start_offset: usize,
    end_offset: usize,
}

impl DirectiveHostCacheKey {
    fn from_node(node: &DirectiveOwnerNode) -> Self {
        match node {
            DirectiveOwnerNode::Element(el) => Self {
                kind_tag: 1,
                name: el.name.clone(),
                start_offset: el.source_span.start.offset,
                end_offset: el.source_span.end.offset,
            },
            DirectiveOwnerNode::Template(tpl) => Self {
                kind_tag: 2,
                name: tpl
                    .tag_name
                    .clone()
                    .unwrap_or_else(|| "ng-template".to_owned()),
                start_offset: tpl.source_span.start.offset,
                end_offset: tpl.source_span.end.offset,
            },
        }
    }
}

/// Output of [`get_template_identifiers`] / [`get_indexer_template_identifiers`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateIdentifiersResult<T: Eq + Hash> {
    pub identifiers: IndexSet<TopLevelIdentifier<T>>,
    pub errors: Vec<IndexerError>,
}

/// Visits the Render3 and expression ASTs of a parsed Angular template, discovering and storing
/// all semantically interesting identifiers.
///
/// Mirrors `IndexerVisitor<T>` in `@angular/compiler/src/indexer/template.ts`.
pub struct IndexerVisitor<'a, T: Clone + Eq + Hash> {
    bound_template: &'a dyn AbstractBoundTemplate<T>,
    pub identifiers: IndexSet<TopLevelIdentifier<T>>,
    pub errors: Vec<IndexerError>,
    current_ast_with_source: Option<CurrentAstWithSource>,
    target_identifier_cache: FxHashMap<TargetCacheKey, ExpressionTargetIdentifier<T>>,
    directive_host_identifier_cache:
        FxHashMap<DirectiveHostCacheKey, ElementOrTemplateIdentifier<T>>,
}

impl<'a, T: Clone + Eq + Hash> IndexerVisitor<'a, T> {
    /// Creates a template visitor bound to `bound_template`.
    pub fn new(bound_template: &'a dyn AbstractBoundTemplate<T>) -> Self {
        Self {
            bound_template,
            identifiers: IndexSet::new(),
            errors: Vec::new(),
            current_ast_with_source: None,
            target_identifier_cache: FxHashMap::default(),
            directive_host_identifier_cache: FxHashMap::default(),
        }
    }

    fn visit_expr_with_source(&mut self, expr: &ASTWithSource) {
        let previous = self.current_ast_with_source.replace(CurrentAstWithSource {
            source: expr.source.clone(),
            absolute_offset: Some(expr.source_span.start),
        });
        RecursiveAstVisitor::visit(self, &expr.ast);
        self.current_ast_with_source = previous;
    }

    fn binding_to_identifier(
        &self,
        binding: &BindingNode,
        key_span: Option<&ParseSourceSpan>,
        kind: IdentifierKind,
    ) -> Option<BoundAttributeIdentifier<T>> {
        let name = binding.name().to_owned();
        let fallback_span = match binding {
            BindingNode::TextAttribute(attr) => Some(&attr.source_span),
            BindingNode::BoundAttribute(_) | BindingNode::BoundEvent(_) => None,
        };
        let resolved_key_span = key_span.or(fallback_span)?;
        let span = AbsoluteSourceSpan::new(
            resolved_key_span.start.offset,
            resolved_key_span.start.offset + name.len(),
        );

        let consumer = self.bound_template.get_consumer_of_binding(binding)?;
        let BoundBindingConsumer::Directive(target_node) = consumer else {
            return None;
        };

        Some(BoundAttributeIdentifier::new(
            name,
            span,
            kind,
            Some(TargetNode::new(target_node)),
        ))
    }

    /// Creates or retrieves a cached [`ElementOrTemplateIdentifier`] for an `Element` or `Template`.
    fn directive_host_to_identifier(
        &mut self,
        node: &DirectiveOwnerNode,
    ) -> Option<ElementOrTemplateIdentifier<T>> {
        let cache_key = DirectiveHostCacheKey::from_node(node);
        if let Some(cached) = self.directive_host_identifier_cache.get(&cache_key) {
            return Some(cached.clone());
        }

        let (raw_name, is_template, start_source_span, node_attrs) = match node {
            DirectiveOwnerNode::Template(tpl) => (
                tpl.tag_name.as_deref().unwrap_or("ng-template"),
                true,
                &tpl.start_source_span,
                &tpl.attributes,
            ),
            DirectiveOwnerNode::Element(el) => {
                (el.name.as_str(), false, &el.start_source_span, &el.attributes)
            }
        };

        // Namespaced elements (such as `<svg>` -> `":svg:svg"`) strip the namespace prefix.
        let name = if raw_name.starts_with(':') {
            raw_name.rsplit(':').next().unwrap_or(raw_name)
        } else {
            raw_name
        };

        let start = self.get_start_location(name, start_source_span)?;
        let absolute_span = AbsoluteSourceSpan::new(start, start + name.len());

        let attributes: IndexSet<AttributeIdentifier> = node_attrs
            .iter()
            .map(|attr| {
                AttributeIdentifier::new(
                    attr.name.clone(),
                    AbsoluteSourceSpan::new(
                        attr.source_span.start.offset,
                        attr.source_span.end.offset,
                    ),
                )
            })
            .collect();

        let used_directives: IndexSet<_> = self
            .bound_template
            .get_directives_of_node(node)
            .unwrap_or_default()
            .into_iter()
            .collect();

        let identifier = if is_template {
            ElementOrTemplateIdentifier::Template(TemplateNodeIdentifier::new(
                name,
                absolute_span,
                attributes,
                used_directives,
            ))
        } else {
            ElementOrTemplateIdentifier::Element(ElementIdentifier::new(
                name,
                absolute_span,
                attributes,
                used_directives,
            ))
        };

        self.directive_host_identifier_cache
            .insert(cache_key, identifier.clone());
        Some(identifier)
    }

    /// Creates or retrieves a cached [`ExpressionTargetIdentifier`] for a `Reference`, `Variable`,
    /// or `LetDeclaration`.
    fn target_to_identifier(
        &mut self,
        entity: &TemplateEntity,
    ) -> Option<ExpressionTargetIdentifier<T>> {
        let cache_key = TargetCacheKey::from_entity(entity);
        if let Some(cached) = self.target_identifier_cache.get(&cache_key) {
            return Some(cached.clone());
        }

        let name = entity.name();
        let source_span = entity.source_span();

        // Implicit `@for` context variables (`$index`, `$count`, `$first`, etc.) carry a zero-width
        // synthetic span at the end of `@for (...) {` when not explicitly aliased via `let i = $index`.
        let span = if matches!(entity, TemplateEntity::Variable(_))
            && source_span.start.offset == source_span.end.offset
        {
            AbsoluteSourceSpan::new(source_span.start.offset, source_span.end.offset)
        } else {
            let start = self.get_start_location(name, source_span)?;
            AbsoluteSourceSpan::new(start, start + name.len())
        };

        let identifier = match entity {
            TemplateEntity::Reference(ref_node) => {
                let ref_target = self.bound_template.get_reference_target(ref_node);
                let target = match ref_target {
                    Some(BoundReferenceTarget::Element(el)) => {
                        let host_id =
                            self.directive_host_to_identifier(&DirectiveOwnerNode::Element(el))?;
                        Some(ReferenceIdentifierTarget::new(host_id, None))
                    }
                    Some(BoundReferenceTarget::Template(tpl)) => {
                        let host_id =
                            self.directive_host_to_identifier(&DirectiveOwnerNode::Template(tpl))?;
                        Some(ReferenceIdentifierTarget::new(host_id, None))
                    }
                    Some(BoundReferenceTarget::Directive { node, directive }) => {
                        let host_id = self.directive_host_to_identifier(&node)?;
                        Some(ReferenceIdentifierTarget::new(host_id, Some(directive)))
                    }
                    None => None,
                };
                ExpressionTargetIdentifier::Reference(ReferenceIdentifier::new(name, span, target))
            }
            TemplateEntity::Variable(_) => {
                ExpressionTargetIdentifier::Variable(VariableIdentifier::new(name, span))
            }
            TemplateEntity::LetDeclaration(_) => ExpressionTargetIdentifier::LetDeclaration(
                LetDeclarationIdentifier::new(name, span),
            ),
        };

        self.target_identifier_cache
            .insert(cache_key, identifier.clone());
        Some(identifier)
    }

    fn get_start_location(&mut self, name: &str, context: &ParseSourceSpan) -> Option<usize> {
        let local_str = context.to_string();
        let Some(idx) = local_str.find(name) else {
            self.errors.push(IndexerError::new(format!(
                "Impossible state: \"{name}\" not found in \"{local_str}\""
            )));
            return None;
        };
        Some(context.start.offset + idx)
    }

    fn visit_pipe_identifier(&mut self, ast: &BindingPipe) {
        let Some(ctx) = &self.current_ast_with_source else {
            return;
        };
        let Some(expression_str) = ctx.source.as_deref() else {
            return;
        };
        let Some(absolute_offset) = ctx.absolute_offset else {
            self.errors.push(IndexerError::new(format!(
                "Impossible state: \"{}\" not found in \"{expression_str}\" at location {}",
                ast.name,
                ast.name_span.start as isize + 1
            )));
            return;
        };

        let Some(identifier_start) = ast.name_span.start.checked_sub(absolute_offset) else {
            let loc = ast.name_span.start as isize - absolute_offset as isize;
            self.errors.push(IndexerError::new(format!(
                "Impossible state: \"{}\" not found in \"{expression_str}\" at location {loc}",
                ast.name
            )));
            return;
        };

        if !expression_str
            .get(identifier_start..)
            .is_some_and(|s| s.starts_with(&ast.name))
        {
            self.errors.push(IndexerError::new(format!(
                "Impossible state: \"{}\" not found in \"{expression_str}\" at location {identifier_start}",
                ast.name
            )));
            return;
        }

        let absolute_start = absolute_offset + identifier_start;
        let span = AbsoluteSourceSpan::new(absolute_start, absolute_start + ast.name.len());
        let target = self
            .bound_template
            .get_pipe(&ast.name)
            .map(TargetNode::new);
        self.identifiers
            .insert(TopLevelIdentifier::Pipe(PipeIdentifier::new(
                ast.name.clone(),
                span,
                target,
            )));
    }

    fn visit_identifier(
        &mut self,
        full_ast: &AST,
        receiver: &AST,
        name: &str,
        name_span: AbsoluteSourceSpan,
    ) {
        let Some(ctx) = &self.current_ast_with_source else {
            return;
        };
        let Some(expression_str) = ctx.source.as_deref() else {
            return;
        };

        // Only top-level reads (`ImplicitReceiver` or `ThisReceiver`) are indexed.
        if !matches!(receiver, AST::ImplicitReceiver(_) | AST::ThisReceiver(_)) {
            return;
        }

        let Some(absolute_offset) = ctx.absolute_offset else {
            self.errors.push(IndexerError::new(format!(
                "Impossible state: \"{name}\" not found in \"{expression_str}\" at location {}",
                name_span.start as isize + 1
            )));
            return;
        };

        let Some(identifier_start) = name_span.start.checked_sub(absolute_offset) else {
            let loc = name_span.start as isize - absolute_offset as isize;
            self.errors.push(IndexerError::new(format!(
                "Impossible state: \"{name}\" not found in \"{expression_str}\" at location {loc}"
            )));
            return;
        };

        if !expression_str
            .get(identifier_start..)
            .is_some_and(|s| s.starts_with(name))
        {
            self.errors.push(IndexerError::new(format!(
                "Impossible state: \"{name}\" not found in \"{expression_str}\" at location {identifier_start}"
            )));
            return;
        }

        let absolute_start = absolute_offset + identifier_start;
        let span = AbsoluteSourceSpan::new(absolute_start, absolute_start + name.len());
        let target = self
            .bound_template
            .get_expression_target(full_ast)
            .and_then(|target_ast| self.target_to_identifier(&target_ast));

        self.identifiers
            .insert(TopLevelIdentifier::Property(PropertyIdentifier::new(
                name, span, target,
            )));
    }
}

impl<T: Clone + Eq + Hash> RecursiveAstVisitor for IndexerVisitor<'_, T> {
    fn visit_property_read(&mut self, ast: &PropertyRead) {
        let full_ast = AST::PropertyRead(ast.clone());
        self.visit_identifier(&full_ast, &ast.receiver, &ast.name, ast.name_span);
        walk_ast(self, &full_ast);
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) {
        let full_ast = AST::SafePropertyRead(ast.clone());
        self.visit_identifier(&full_ast, &ast.receiver, &ast.name, ast.name_span);
        walk_ast(self, &full_ast);
    }

    fn visit_pipe(&mut self, ast: &BindingPipe) {
        self.visit_pipe_identifier(ast);
        walk_ast(self, &AST::BindingPipe(ast.clone()));
    }
}

impl<T: Clone + Eq + Hash> t::Visitor for IndexerVisitor<'_, T> {
    type Result = ();

    fn visit_node(&mut self, node: &t::Node) -> Option<Self::Result> {
        match node {
            t::Node::Comment(_) | t::Node::HostElement(_) => Some(()),
            _ => None,
        }
    }

    fn visit_element(&mut self, element: &t::Element) {
        if let Some(ElementOrTemplateIdentifier::Element(id)) =
            self.directive_host_to_identifier(&DirectiveOwnerNode::Element(element.clone()))
        {
            self.identifiers.insert(TopLevelIdentifier::Element(id));
        }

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
        t::visit_all(self, &element.children);
    }

    fn visit_template(&mut self, template: &t::Template) {
        if let Some(ElementOrTemplateIdentifier::Template(id)) =
            self.directive_host_to_identifier(&DirectiveOwnerNode::Template(template.clone()))
        {
            self.identifiers.insert(TopLevelIdentifier::Template(id));
        }

        for attr in &template.attributes {
            self.visit_text_attribute(attr);
        }
        for input in &template.inputs {
            self.visit_bound_attribute(input);
        }
        for output in &template.outputs {
            self.visit_bound_event(output);
        }
        for tmpl_attr in &template.template_attrs {
            tmpl_attr.visit(self);
        }
        for variable in &template.variables {
            self.visit_variable(variable);
        }
        for reference in &template.references {
            self.visit_reference(reference);
        }
        t::visit_all(self, &template.children);
    }

    fn visit_content(&mut self, content: &t::Content) {
        t::visit_all(self, &content.children);
    }

    fn visit_content_block(&mut self, block: &t::ContentBlock) {
        t::visit_all(self, &block.children);
    }

    fn visit_variable(&mut self, variable: &t::Variable) {
        // Skip synthetic zero-width `@for` context variables (`$index`, `$count`, etc.) when
        // they were not explicitly declared in template source text.
        if variable.source_span.start.offset == variable.source_span.end.offset {
            return;
        }
        if let Some(ExpressionTargetIdentifier::Variable(id)) =
            self.target_to_identifier(&TemplateEntity::Variable(variable.clone()))
        {
            self.identifiers.insert(TopLevelIdentifier::Variable(id));
        }
    }

    fn visit_reference(&mut self, reference: &t::Reference) {
        if let Some(ExpressionTargetIdentifier::Reference(id)) =
            self.target_to_identifier(&TemplateEntity::Reference(reference.clone()))
        {
            self.identifiers.insert(TopLevelIdentifier::Reference(id));
        }
    }

    fn visit_let_declaration(&mut self, decl: &t::LetDeclaration) {
        if let Some(ExpressionTargetIdentifier::LetDeclaration(id)) =
            self.target_to_identifier(&TemplateEntity::LetDeclaration(decl.clone()))
        {
            self.identifiers
                .insert(TopLevelIdentifier::LetDeclaration(id));
        }
        self.visit_expr_with_source(&decl.value);
    }

    fn visit_text_attribute(&mut self, attribute: &t::TextAttribute) {
        if let Some(id) = self.binding_to_identifier(
            &BindingNode::TextAttribute(attribute.clone()),
            attribute.key_span.as_ref(),
            IdentifierKind::Input,
        ) {
            self.identifiers
                .insert(TopLevelIdentifier::BoundAttribute(id));
        }
    }

    fn visit_bound_attribute(&mut self, attribute: &t::BoundAttribute) {
        if let Some(id) = self.binding_to_identifier(
            &BindingNode::BoundAttribute(attribute.clone()),
            Some(&attribute.key_span),
            IdentifierKind::Input,
        ) {
            self.identifiers
                .insert(TopLevelIdentifier::BoundAttribute(id));
        }

        // Use `attribute.value_span` so raw HTML character entities (e.g. `&nbsp;{{foo}}`) preserve
        // exact byte offsets matching `ast.name_span`.
        let source = attribute
            .value_span
            .as_ref()
            .map(ToString::to_string)
            .filter(|s| !s.is_empty());
        let absolute_offset = attribute.value_span.as_ref().map(|vs| vs.start.offset);
        let previous = self.current_ast_with_source.replace(CurrentAstWithSource {
            source,
            absolute_offset,
        });
        RecursiveAstVisitor::visit(self, &attribute.value.ast);
        self.current_ast_with_source = previous;
    }

    fn visit_bound_event(&mut self, event: &t::BoundEvent) {
        if let Some(id) = self.binding_to_identifier(
            &BindingNode::BoundEvent(event.clone()),
            Some(&event.key_span),
            IdentifierKind::Output,
        ) {
            self.identifiers
                .insert(TopLevelIdentifier::BoundAttribute(id));
        }
        self.visit_expr_with_source(&event.handler);
    }

    fn visit_text(&mut self, _text: &t::Text) {}

    fn visit_bound_text(&mut self, text: &t::BoundText) {
        self.visit_expr_with_source(&text.value);
    }

    fn visit_icu(&mut self, icu: &t::Icu) {
        for var_node in icu.vars.values() {
            self.visit_bound_text(var_node);
        }
        for placeholder in icu.placeholders.values() {
            placeholder.visit(self);
        }
    }

    fn visit_deferred_block(&mut self, deferred: &t::DeferredBlock) {
        deferred.visit_all(self);
    }

    fn visit_deferred_block_placeholder(&mut self, block: &t::DeferredBlockPlaceholder) {
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_block_error(&mut self, block: &t::DeferredBlockError) {
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_block_loading(&mut self, block: &t::DeferredBlockLoading) {
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_trigger(&mut self, trigger: &t::DeferredTrigger) {
        match trigger {
            t::DeferredTrigger::Bound(bound) => self.visit_expr_with_source(&bound.value),
            t::DeferredTrigger::Viewport(vp) => {
                if let Some(options) = &vp.options {
                    let ast = AST::LiteralMap(options.clone());
                    RecursiveAstVisitor::visit(self, &ast);
                }
            }
            _ => {}
        }
    }

    fn visit_switch_block(&mut self, block: &t::SwitchBlock) {
        self.visit_expr_with_source(&block.expression);
        for group in &block.groups {
            self.visit_switch_block_case_group(group);
        }
        if let Some(exhaustive) = &block.exhaustive_check {
            self.visit_switch_exhaustive_check(exhaustive);
        }
    }

    fn visit_switch_block_case(&mut self, block: &t::SwitchBlockCase) {
        if let Some(expr) = &block.expression {
            self.visit_expr_with_source(expr);
        }
    }

    fn visit_switch_block_case_group(&mut self, block: &t::SwitchBlockCaseGroup) {
        for case_node in &block.cases {
            self.visit_switch_block_case(case_node);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_switch_exhaustive_check(&mut self, _block: &t::SwitchExhaustiveCheck) {}

    fn visit_for_loop_block(&mut self, block: &t::ForLoopBlock) {
        self.visit_variable(&block.item);
        for var in &block.context_variables {
            self.visit_variable(var);
        }
        self.visit_expr_with_source(&block.expression);
        if let Some(track_by) = &block.track_by {
            self.visit_expr_with_source(track_by);
        }
        t::visit_all(self, &block.children);
        if let Some(empty) = &block.empty {
            self.visit_for_loop_block_empty(empty);
        }
    }

    fn visit_for_loop_block_empty(&mut self, block: &t::ForLoopBlockEmpty) {
        t::visit_all(self, &block.children);
    }

    fn visit_if_block(&mut self, block: &t::IfBlock) {
        for branch in &block.branches {
            self.visit_if_block_branch(branch);
        }
    }

    fn visit_if_block_branch(&mut self, block: &t::IfBlockBranch) {
        if let Some(expr) = &block.expression {
            self.visit_expr_with_source(expr);
        }
        if let Some(alias) = &block.expression_alias {
            self.visit_variable(alias);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_boundary_block(&mut self, block: &t::BoundaryBlock) {
        t::visit_all(self, &block.children);
        for err_block in &block.error_blocks {
            self.visit_boundary_error_block(err_block);
        }
    }

    fn visit_boundary_error_block(&mut self, block: &t::BoundaryErrorBlock) {
        for var in &block.context_variables {
            self.visit_variable(var);
        }
        if let Some(expr) = &block.expression {
            RecursiveAstVisitor::visit(self, expr);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_unknown_block(&mut self, _block: &t::UnknownBlock) {}
}

/// Traverses a bound template AST and extracts all top-level identifiers and indexing errors.
///
/// Mirrors `getIndexerTemplateIdentifiers` in `@angular/compiler/src/indexer/template.ts`.
pub fn get_indexer_template_identifiers<T: Clone + Eq + Hash>(
    bound_template: &dyn AbstractBoundTemplate<T>,
) -> TemplateIdentifiersResult<T> {
    let mut visitor = IndexerVisitor::new(bound_template);
    if let Some(template_nodes) = bound_template.get_template_ast() {
        t::visit_all(&mut visitor, template_nodes);
    }
    TemplateIdentifiersResult {
        identifiers: visitor.identifiers,
        errors: visitor.errors,
    }
}

/// Alias of [`get_indexer_template_identifiers`] matching `@angular/compiler-cli/src/ngtsc/indexer`'s
/// `getTemplateIdentifiers`.
pub fn get_template_identifiers<T: Clone + Eq + Hash>(
    bound_template: &dyn AbstractBoundTemplate<T>,
) -> TemplateIdentifiersResult<T> {
    get_indexer_template_identifiers(bound_template)
}
