//! Template [`Symbol`] resolution by correlating `BoundTarget` entities with generated TCB AST
//! nodes (`SymbolBuilder`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/template_symbol_builder.ts`.

use std::cell::OnceCell;

use indexmap::IndexMap;
use ngrs_compiler::expression_parser::ast::{
    AST, AbsoluteSourceSpan, Binary, BindingPipe, Unary, unwrap_write_target,
};
use ngrs_compiler::property_mapping::ClassPropertyMapping;
use ngrs_compiler::render3::r3_ast::{
    self, BoundEvent, Element, LetDeclaration, Reference as TmplReference, Template, Variable,
};
use ngrs_compiler::render3::r3_identifiers::Identifiers as R3Identifiers;
use ngrs_compiler::render3::view::t2_api::{
    BindingConsumer, BindingNode, DirectiveMeta as T2DirectiveMeta, DirectiveOwner, MatchSource,
    ReferenceTarget, TemplateEntity,
};
use ngrs_compiler::typecheck::api::TypeCheckingConfig;
use ngrs_compiler::typecheck::ops::codegen::SpanInfo;
use ngrs_compiler::util::ParseSourceSpan;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Kind, Node, get_source_file_of_node, is_call_expression, is_conditional_expression,
    is_element_access_expression, is_for_of_statement, is_identifier, is_indexed_access_type_node,
    is_literal_type_node, is_non_null_expression, is_parenthesized_expression,
    is_property_access_expression, is_qualified_name, is_string_literal, is_string_literal_like,
    is_type_query_node, is_type_reference_node, is_variable_declaration,
};
use tsrs_core::P;

use crate::file_system::AbsoluteFsPath;
use crate::metadata::{HostDirectiveMeta, is_host_directive_meta_for_global_mode};
use crate::reflection::ClassDeclaration;
use crate::util::{is_assignment, node_start};

use super::api::{
    BindingSymbol, BindingTargetSymbol, ClassSymbol, DirectiveSymbol, DomBindingHostSymbol,
    DomBindingSymbol, ElementSymbol, ExpressionSymbol, InputBindingSymbol, LetDeclarationSymbol,
    OutputBindingSymbol, PipeSymbol, ReferenceSymbol, ReferenceSymbolTarget, Symbol, SymbolNode,
    SymbolReference, TcbLocation, TemplateSymbol, VariableSymbol,
};
use super::comments::{
    read_directive_id_from_comment, read_span_comment,
};
use super::ts_util::{is_access_expression, is_directive_declaration};

/// Directive metadata adapter consumed by [`SymbolBuilder`].
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolDirectiveMeta {
    pub symbol_ref: SymbolReference,
    pub ng_module: Option<ClassDeclaration>,
    pub match_source: MatchSource,
    pub is_component: bool,
    pub selector: Option<String>,
    pub is_structural: bool,
    pub inputs: ClassPropertyMapping,
    pub outputs: ClassPropertyMapping,
    pub host_directives: Option<Vec<HostDirectiveMeta>>,
}

impl T2DirectiveMeta for SymbolDirectiveMeta {
    fn name(&self) -> &str {
        &self.symbol_ref.name
    }
    fn ref_key(&self) -> &str {
        &self.symbol_ref.name
    }
    fn selector(&self) -> Option<&str> {
        self.selector.as_deref()
    }
    fn is_component(&self) -> bool {
        self.is_component
    }
    fn inputs(&self) -> &ClassPropertyMapping {
        &self.inputs
    }
    fn outputs(&self) -> &ClassPropertyMapping {
        &self.outputs
    }
    fn export_as(&self) -> Option<&[String]> {
        None
    }
    fn is_structural(&self) -> bool {
        self.is_structural
    }
    fn ng_content_selectors(&self) -> Option<&[String]> {
        None
    }
    fn preserve_whitespaces(&self) -> bool {
        false
    }
    fn animation_trigger_names(
        &self,
    ) -> Option<&ngrs_compiler::render3::view::t2_api::LegacyAnimationTriggerNames> {
        None
    }
    fn match_source(&self) -> MatchSource {
        self.match_source
    }
    fn with_merged_bindings(
        &self,
        inputs: ClassPropertyMapping,
        outputs: ClassPropertyMapping,
    ) -> Self {
        let mut copy = self.clone();
        copy.inputs = inputs;
        copy.outputs = outputs;
        copy
    }
}

/// Abstracted bound-target queries required by [`SymbolBuilder`].
pub trait SymbolBoundTarget {
    fn get_directives_of_node(&self, node: &DirectiveOwner) -> Option<Vec<SymbolDirectiveMeta>>;

    fn get_consumer_of_binding(
        &self,
        binding: &BindingNode,
    ) -> Option<BindingConsumer<SymbolDirectiveMeta>>;

    fn get_reference_target(
        &self,
        reference: &TmplReference,
    ) -> Option<ReferenceTarget<SymbolDirectiveMeta>>;

    fn get_expression_target(&self, expr: &AST) -> Option<TemplateEntity>;
}

#[derive(Default)]
enum SpanNodeList {
    #[default]
    Empty,
    One(P<Node>),
    Two([P<Node>; 2]),
    Many(Vec<P<Node>>),
}

impl SpanNodeList {
    #[inline]
    fn push(&mut self, node: P<Node>) {
        *self = match std::mem::take(self) {
            Self::Empty => Self::One(node),
            Self::One(a) => Self::Two([a, node]),
            Self::Two([a, b]) => Self::Many(vec![a, b, node]),
            Self::Many(mut v) => {
                v.push(node);
                Self::Many(v)
            }
        };
    }

    #[inline]
    fn as_slice(&self) -> &[P<Node>] {
        match self {
            Self::Empty => &[],
            Self::One(a) => std::slice::from_ref(a),
            Self::Two(arr) => arr.as_slice(),
            Self::Many(v) => v.as_slice(),
        }
    }
}

/// Resolves and builds template [`Symbol`]s for a component's Type Check Block.
///
/// Mirrors `SymbolBuilder` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/template_symbol_builder.ts`.
pub struct SymbolBuilder {
    tcb_path: AbsoluteFsPath,
    tcb_is_shim: bool,
    type_check_block: P<Node>,
    bound_target: Box<dyn SymbolBoundTarget>,
    type_checking_config: TypeCheckingConfig,
    /// Lazy pre-order index mapping `/*start,end*/` span comments inside `type_check_block` to AST
    /// nodes, turning repeated `ExtendedTemplateChecker` symbol lookups from $O(N)$ tree walks into
    /// $O(1)$ hash lookups.
    span_index: OnceCell<FxHashMap<AbsoluteSourceSpan, SpanNodeList>>,
}

impl SymbolBuilder {
    /// Creates a new [`SymbolBuilder`].
    pub fn new(
        tcb_path: AbsoluteFsPath,
        tcb_is_shim: bool,
        type_check_block: P<Node>,
        bound_target: Box<dyn SymbolBoundTarget>,
        type_checking_config: TypeCheckingConfig,
    ) -> Self {
        Self {
            tcb_path,
            tcb_is_shim,
            type_check_block,
            bound_target,
            type_checking_config,
            span_index: OnceCell::new(),
        }
    }

    fn span_nodes_map(&self) -> &FxHashMap<AbsoluteSourceSpan, SpanNodeList> {
        fn index_rec(
            node: P<Node>,
            sf: P<tsrs_ast::SourceFile>,
            map: &mut FxHashMap<AbsoluteSourceSpan, SpanNodeList>,
        ) {
            if let Some(span) = read_span_comment(node, Some(sf)) {
                map.entry(span).or_default().push(node);
            }
            node.for_each_child(&mut |child| {
                index_rec(child, sf, map);
                false
            });
        }

        self.span_index.get_or_init(|| {
            let mut map: FxHashMap<AbsoluteSourceSpan, SpanNodeList> =
                FxHashMap::default();
            let Some(sf) = get_source_file_of_node(self.type_check_block) else {
                return map;
            };
            index_rec(self.type_check_block, sf, &mut map);
            map
        })
    }

    #[allow(clippy::needless_pass_by_value)]
    fn find_first_with_span<F>(&self, span: impl SpanInfo, filter: F) -> Option<P<Node>>
    where
        F: Fn(P<Node>) -> bool,
    {
        let (start, end) = span.span_offsets();
        let key = AbsoluteSourceSpan::new(start, end);
        let candidates = self.span_nodes_map().get(&key)?.as_slice();
        let root = self.type_check_block;
        candidates
            .iter()
            .copied()
            .find(|&n| n != root && filter(n))
    }

    #[allow(clippy::needless_pass_by_value)]
    fn find_all_with_span<F>(&self, span: impl SpanInfo, filter: F) -> Vec<P<Node>>
    where
        F: Fn(P<Node>) -> bool,
    {
        let (start, end) = span.span_offsets();
        let key = AbsoluteSourceSpan::new(start, end);
        let Some(candidates) = self.span_nodes_map().get(&key) else {
            return Vec::new();
        };
        let mut results: Vec<P<Node>> = Vec::new();
        for &n in candidates.as_slice() {
            if !filter(n) {
                continue;
            }
            // Mirror `collect_matching_nodes`: once an ancestor matches, do not descend into its children.
            let has_matched_ancestor = !results.is_empty() && {
                let mut cur = n.parent();
                let mut hit = false;
                while let Some(p) = cur {
                    if results.contains(&p) {
                        hit = true;
                        break;
                    }
                    if p == self.type_check_block {
                        break;
                    }
                    cur = p.parent();
                }
                hit
            };
            if !has_matched_ancestor {
                results.push(n);
            }
        }
        results
    }

    /// Resolves a [`Symbol`] for `node`.
    pub fn get_symbol(&self, node: SymbolNode) -> Option<Symbol> {
        match node {
            SymbolNode::BoundAttribute(attr) => {
                self.get_symbol_of_input_binding(&BindingNode::BoundAttribute(attr))
            }
            SymbolNode::TextAttribute(attr) => {
                self.get_symbol_of_input_binding(&BindingNode::TextAttribute(attr))
            }
            SymbolNode::BoundEvent(ev) => self.get_symbol_of_bound_event(&ev),
            SymbolNode::Element(el) => self.get_symbol_of_element(&el).map(Symbol::Element),
            SymbolNode::Template(tpl) => Some(Symbol::Template(self.get_symbol_of_ast_template(&tpl))),
            SymbolNode::Variable(v) => self.get_symbol_of_variable(&v).map(Symbol::Variable),
            SymbolNode::LetDeclaration(l) => {
                self.get_symbol_of_let_declaration(&l).map(Symbol::LetDeclaration)
            }
            SymbolNode::Reference(r) => self.get_symbol_of_reference(&r).map(Symbol::Reference),
            SymbolNode::BindingPipe(p) => self.get_symbol_of_pipe(&p).map(Symbol::Pipe),
            SymbolNode::Ast(ast) => self.get_symbol_of_template_expression(&ast),
            SymbolNode::TemplateNode(_) => None,
        }
    }

    fn get_symbol_of_ast_template(&self, template: &Template) -> TemplateSymbol {
        let directives = self.get_directives_of_template(template);
        TemplateSymbol {
            directives,
            template_node: template.clone(),
        }
    }

    fn get_symbol_of_element(&self, element: &Element) -> Option<ElementSymbol> {
        let node = self.find_first_with_span(&element.start_source_span, is_variable_declaration)?;
        let tcb_location = self.get_tcb_location_for_node(node);
        let directives = self.get_directives_of_element(element);
        Some(ElementSymbol {
            directives,
            tcb_location,
            template_node: element.clone(),
        })
    }

    fn get_directives_of_element(&self, element: &Element) -> Vec<DirectiveSymbol> {
        let bound_dirs = self
            .bound_target
            .get_directives_of_node(&DirectiveOwner::Element(element.clone()))
            .unwrap_or_default();
        self.get_directive_symbols_for_directives(&bound_dirs, &element.start_source_span)
    }

    fn get_directives_of_template(&self, template: &Template) -> Vec<DirectiveSymbol> {
        let bound_dirs = self
            .bound_target
            .get_directives_of_node(&DirectiveOwner::Template(template.clone()))
            .unwrap_or_default();
        let mut symbols =
            self.get_directive_symbols_for_directives(&bound_dirs, &template.start_source_span);

        if let Some(first_child) = template.children.iter().find_map(|c| match c {
            r3_ast::Node::Element(el) => Some(el),
            _ => None,
        }) && source_span_equal(&first_child.source_span, &template.source_span)
            && let Some(child_dirs) = self
                .bound_target
                .get_directives_of_node(&DirectiveOwner::Element(first_child.clone()))
        {
            let child_symbols =
                self.get_directive_symbols_for_directives(&child_dirs, &template.start_source_span);
            for sym in child_symbols {
                if !symbols.iter().any(|s| {
                    s.r#ref.name == sym.r#ref.name && s.r#ref.file_path == sym.r#ref.file_path
                }) {
                    symbols.push(sym);
                }
            }
        }

        symbols
    }

    fn get_directive_symbols_for_directives(
        &self,
        bound_directives: &[SymbolDirectiveMeta],
        span: &ParseSourceSpan,
    ) -> Vec<DirectiveSymbol> {
        let nodes = self.find_all_with_span(span, is_directive_declaration);

        let mut host_directive_map: IndexMap<String, HostDirectiveMeta> = IndexMap::new();
        for d in bound_directives {
            if let Some(hds) = &d.host_directives {
                for hd in hds {
                    if is_host_directive_meta_for_global_mode(hd)
                        && let Some(hd_ref) = hd.directive.as_reference()
                    {
                        let key = format!("{}#{}", hd_ref.node.source_file_path, hd_ref.node.name);
                        host_directive_map.insert(key, hd.clone());
                    }
                }
            }
        }

        let Some(sf) = get_source_file_of_node(self.type_check_block) else {
            return Vec::new();
        };

        let mut symbols = Vec::new();
        let mut seen = FxHashSet::default();

        for node in nodes {
            let Some(id) = read_directive_id_from_comment(sf, node) else {
                continue;
            };
            let Some(meta) = bound_directives.get(id) else {
                continue;
            };
            let ref_key = format!("{}#{}", meta.symbol_ref.file_path, meta.symbol_ref.name);
            if !seen.insert(ref_key.clone()) {
                continue;
            }

            let host_meta = host_directive_map.get(&ref_key);
            let sym = if let Some(hm) = host_meta {
                DirectiveSymbol {
                    tcb_location: self.get_tcb_location_for_node(node),
                    r#ref: meta.symbol_ref.clone(),
                    ng_module: meta.ng_module.clone(),
                    selector: meta.selector.clone(),
                    is_component: meta.is_component,
                    is_structural: meta.is_structural,
                    is_in_scope: true,
                    ts_completion_entry_infos: None,
                    match_source: MatchSource::HostDirective,
                    exposed_inputs: hm.inputs.clone(),
                    exposed_outputs: hm.outputs.clone(),
                }
            } else {
                DirectiveSymbol {
                    tcb_location: self.get_tcb_location_for_node(node),
                    r#ref: meta.symbol_ref.clone(),
                    ng_module: meta.ng_module.clone(),
                    selector: meta.selector.clone(),
                    is_component: meta.is_component,
                    is_structural: meta.is_structural,
                    is_in_scope: true,
                    ts_completion_entry_infos: None,
                    match_source: MatchSource::Selector,
                    exposed_inputs: None,
                    exposed_outputs: None,
                }
            };
            symbols.push(sym);
        }

        symbols
    }

    fn get_symbol_of_bound_event(&self, event_binding: &BoundEvent) -> Option<Symbol> {
        let consumer = self
            .bound_target
            .get_consumer_of_binding(&BindingNode::BoundEvent(event_binding.clone()))?;

        let expected_access: String = match &consumer {
            BindingConsumer::Element(_) | BindingConsumer::Template(_) => {
                "addEventListener".to_owned()
            }
            BindingConsumer::Directive(dir) => {
                let props = dir.outputs.get_by_binding_property_name(&event_binding.name)?;
                props.first()?.class_property_name.clone()
            }
        };

        let expected_ref = expected_access.as_str();
        let output_accesses = self.find_all_with_span(&event_binding.key_span, |n: P<Node>| {
            if !is_access_expression(n) {
                return false;
            }
            if is_property_access_expression(n) {
                n.as_property_access_expression().name().text() == expected_ref
            } else {
                let arg = n.as_element_access_expression().argument_expression;
                is_string_literal(arg) && arg.text() == expected_ref
            }
        });

        let mut bindings = Vec::new();
        for access in output_accesses {
            match &consumer {
                BindingConsumer::Element(el) => {
                    if !is_property_access_expression(access) {
                        continue;
                    }
                    let add_event_listener = access.as_property_access_expression().name();
                    let Some(target_el) = self.get_symbol_of_element(el) else {
                        continue;
                    };
                    bindings.push(BindingSymbol {
                        target: BindingTargetSymbol::Element(target_el),
                        tcb_location: self.get_tcb_location_for_node(add_event_listener),
                        tcb_type_location: Some(self.get_tcb_span_for_node(add_event_listener)),
                    });
                }
                BindingConsumer::Template(tpl) => {
                    if !is_property_access_expression(access) {
                        continue;
                    }
                    let add_event_listener = access.as_property_access_expression().name();
                    let target_tpl = self.get_symbol_of_ast_template(tpl);
                    bindings.push(BindingSymbol {
                        target: BindingTargetSymbol::Template(target_tpl),
                        tcb_location: self.get_tcb_location_for_node(add_event_listener),
                        tcb_type_location: Some(self.get_tcb_span_for_node(add_event_listener)),
                    });
                }
                BindingConsumer::Directive(dir) => {
                    if !is_element_access_expression(access) {
                        continue;
                    }
                    let instance = access.as_element_access_expression().expression;
                    let target = self.directive_symbol_for_instance_node(instance, dir);
                    bindings.push(BindingSymbol {
                        target: BindingTargetSymbol::Directive(target),
                        tcb_location: self.get_tcb_location_for_node(access),
                        tcb_type_location: Some(self.get_tcb_span_for_node(access)),
                    });
                }
            }
        }

        if bindings.is_empty() {
            None
        } else {
            Some(Symbol::OutputBinding(OutputBindingSymbol { bindings }))
        }
    }

    fn get_symbol_of_input_binding(&self, binding: &BindingNode) -> Option<Symbol> {
        let consumer = self.bound_target.get_consumer_of_binding(binding)?;

        match consumer {
            BindingConsumer::Element(el) => {
                let host = self.get_symbol_of_element(&el)?;
                Some(Symbol::DomBinding(DomBindingSymbol {
                    host: DomBindingHostSymbol::Element(host),
                }))
            }
            BindingConsumer::Template(tpl) => {
                let host = self.get_symbol_of_ast_template(&tpl);
                Some(Symbol::DomBinding(DomBindingSymbol {
                    host: DomBindingHostSymbol::Template(host),
                }))
            }
            BindingConsumer::Directive(dir) => {
                if !dir.inputs.has_binding_property_name(binding.name()) {
                    return None;
                }
                let nodes = self.find_all_with_span(binding.source_span(), is_assignment);

                let mut bindings = Vec::new();
                for node in nodes {
                    let lhs = node.as_binary_expression().left;
                    let unwrapped_signal = is_access_expression(lhs)
                        .then(|| unwrap_signal_input_write_t_accessor(lhs))
                        .flatten();
                    let field_expr = unwrapped_signal.unwrap_or(lhs);

                    let (field_node, field_type_node, instance_node) =
                        if is_property_access_expression(field_expr) {
                            (
                                field_expr,
                                field_expr,
                                field_expr.as_property_access_expression().expression(),
                            )
                        } else if is_element_access_expression(field_expr) {
                            (
                                field_expr,
                                field_expr,
                                field_expr.as_element_access_expression().expression,
                            )
                        } else if is_identifier(field_expr) {
                            let Some(restricted) = unwrap_restricted_field_temp_variable(
                                self.type_check_block,
                                field_expr,
                            ) else {
                                continue;
                            };
                            restricted
                        } else {
                            continue;
                        };

                    let target = self.directive_symbol_for_instance_node(instance_node, &dir);
                    bindings.push(BindingSymbol {
                        target: BindingTargetSymbol::Directive(target),
                        tcb_location: self.get_tcb_location_for_node(field_node),
                        tcb_type_location: Some(self.get_tcb_span_for_node(field_type_node)),
                    });
                }

                if bindings.is_empty() {
                    None
                } else {
                    Some(Symbol::InputBinding(InputBindingSymbol { bindings }))
                }
            }
        }
    }

    fn directive_symbol_for_instance_node(
        &self,
        instance_node: P<Node>,
        meta: &SymbolDirectiveMeta,
    ) -> DirectiveSymbol {
        DirectiveSymbol {
            tcb_location: self.get_tcb_location_for_node(instance_node),
            r#ref: meta.symbol_ref.clone(),
            ng_module: meta.ng_module.clone(),
            selector: meta.selector.clone(),
            is_component: meta.is_component,
            is_structural: meta.is_structural,
            is_in_scope: true,
            ts_completion_entry_infos: None,
            match_source: MatchSource::Selector,
            exposed_inputs: None,
            exposed_outputs: None,
        }
    }

    fn get_symbol_of_variable(&self, variable: &Variable) -> Option<VariableSymbol> {
        let node = self.find_first_with_span(&variable.source_span, is_variable_declaration)?;
        let var_decl = node.as_variable_declaration();
        let is_in_for_of = node
            .parent()
            .and_then(|p| p.parent())
            .is_some_and(is_for_of_statement);

        let initializer_node = if is_in_for_of {
            node
        } else {
            var_decl.initializer()?
        };

        Some(VariableSymbol {
            declaration: variable.clone(),
            local_var_location: self.get_tcb_location_for_node(var_decl.name()),
            initializer_location: self.get_tcb_location_for_node(initializer_node),
        })
    }

    fn get_symbol_of_let_declaration(&self, decl: &LetDeclaration) -> Option<LetDeclarationSymbol> {
        let node = self.find_first_with_span(&decl.source_span, is_variable_declaration)?;
        let var_decl = node.as_variable_declaration();
        let init = var_decl.initializer()?;
        Some(LetDeclarationSymbol {
            declaration: decl.clone(),
            local_var_location: self.get_tcb_location_for_node(var_decl.name()),
            initializer_location: self.get_tcb_location_for_node(init),
        })
    }

    fn get_symbol_of_reference(&self, ref_: &TmplReference) -> Option<ReferenceSymbol> {
        let target = self.bound_target.get_reference_target(ref_)?;

        if matches!(target, ReferenceTarget::Element(_))
            && !self.type_checking_config.check_type_of_dom_references
        {
            return None;
        }
        if !matches!(target, ReferenceTarget::Element(_))
            && !self.type_checking_config.check_type_of_non_dom_references
        {
            return None;
        }

        let node = self.find_first_with_span(&ref_.source_span, is_variable_declaration)?;
        let var_decl = node.as_variable_declaration();
        let init = var_decl.initializer()?;
        if is_call_expression(init) {
            return None;
        }

        let target_node = if is_parenthesized_expression(init)
            && init
                .expression()
                .is_some_and(|e| e.kind() == Kind::AsExpression)
        {
            var_decl.name()
        } else {
            init
        };

        let target_location = TcbLocation::new(
            self.tcb_path.clone(),
            self.tcb_is_shim,
            self.get_tcb_position_for_node(target_node),
        );
        let reference_var_location = TcbLocation::new(
            self.tcb_path.clone(),
            self.tcb_is_shim,
            self.get_tcb_position_for_node(node),
        );

        let sym_target = match target {
            ReferenceTarget::Element(el) => ReferenceSymbolTarget::Element(el),
            ReferenceTarget::Template(tpl) => ReferenceSymbolTarget::Template(tpl),
            ReferenceTarget::Directive { directive, .. } => {
                ReferenceSymbolTarget::Directive(directive.symbol_ref)
            }
        };

        Some(ReferenceSymbol {
            target: sym_target,
            declaration: ref_.clone(),
            target_location,
            reference_var_location,
        })
    }

    fn get_symbol_of_pipe(&self, expression: &BindingPipe) -> Option<PipeSymbol> {
        let method_access_id = self.find_first_with_span(expression.name_span, is_identifier)?;
        let method_access = method_access_id.parent()?;
        if !is_property_access_expression(method_access) {
            return None;
        }
        let pipe_variable_node = method_access.as_property_access_expression().expression();

        Some(PipeSymbol {
            tcb_location: self.get_tcb_location_for_node(method_access),
            class_symbol: ClassSymbol {
                tcb_location: self.get_tcb_location_for_node(pipe_variable_node),
                is_pipe_class_symbol: true,
            },
        })
    }

    fn get_symbol_of_template_expression(&self, expression: &AST) -> Option<Symbol> {
        if let AST::BindingPipe(pipe) = expression {
            return self.get_symbol_of_pipe(pipe).map(Symbol::Pipe);
        }

        if let Some(target) = self.bound_target.get_expression_target(expression) {
            return match target {
                TemplateEntity::Reference(r) => {
                    self.get_symbol_of_reference(&r).map(Symbol::Reference)
                }
                TemplateEntity::Variable(v) => {
                    self.get_symbol_of_variable(&v).map(Symbol::Variable)
                }
                TemplateEntity::LetDeclaration(l) => {
                    self.get_symbol_of_let_declaration(&l).map(Symbol::LetDeclaration)
                }
            };
        }

        let mut with_span = expression.source_span();
        let mut is_prop_read = matches!(expression, AST::PropertyRead(_));
        let is_safe_prop_read = matches!(expression, AST::SafePropertyRead(_));

        match expression {
            AST::Binary(bin) if Binary::is_assignment_operation(&bin.operation) => {
                if let AST::PropertyRead(target) = unwrap_write_target(&bin.left) {
                    with_span = target.name_span;
                    is_prop_read = true;
                }
            }
            AST::Unary(un) if Unary::is_update_operation(&un.operator) => {
                if let AST::PropertyRead(target) = unwrap_write_target(&un.expr) {
                    with_span = target.name_span;
                    is_prop_read = true;
                }
            }
            AST::PropertyRead(pr) => {
                with_span = pr.name_span;
            }
            _ => {}
        }

        let mut node: Option<P<Node>> = None;
        if is_prop_read || is_safe_prop_read {
            node = self.find_first_with_span(with_span, is_property_access_expression);
        }
        if node.is_none() {
            node = self.find_first_with_span(with_span, |_| true);
        }

        if node.is_none()
            && let AST::SafePropertyRead(spr) = expression
            && let Some(name_node) = self.find_first_with_span(spr.name_span, |_| true)
        {
            let mut cur = name_node;
            while let Some(parent) = cur.parent() {
                if is_parenthesized_expression(parent)
                    || is_non_null_expression(parent)
                    || (is_property_access_expression(parent)
                        && parent.as_property_access_expression().name() == cur)
                {
                    cur = parent;
                } else {
                    break;
                }
            }
            node = Some(cur);
        }

        let mut resolved = node?;
        while is_parenthesized_expression(resolved) {
            let Some(inner) = resolved.expression() else {
                break;
            };
            resolved = inner;
        }

        if is_safe_prop_read && is_conditional_expression(resolved) {
            let when_true = resolved.as_conditional_expression().when_true;
            Some(Symbol::Expression(ExpressionSymbol {
                tcb_location: self.get_tcb_location_for_node(when_true),
                tcb_type_location: Some(self.get_tcb_span_for_node(resolved)),
            }))
        } else {
            Some(Symbol::Expression(ExpressionSymbol {
                tcb_location: self.get_tcb_location_for_node(resolved),
                tcb_type_location: Some(self.get_tcb_span_for_node(resolved)),
            }))
        }
    }

    fn get_tcb_span_for_node(&self, mut node: P<Node>) -> TcbLocation {
        while is_parenthesized_expression(node) {
            let Some(inner) = node.expression() else {
                break;
            };
            node = inner;
        }
        let sf = get_source_file_of_node(node);
        let start = node_start(node, sf).unwrap_or(0);
        let end = node.end().source_offset().unwrap_or(start);
        TcbLocation::with_end_and_node(self.tcb_path.clone(), self.tcb_is_shim, start, end, node)
    }

    fn get_tcb_location_for_node(&self, mut node: P<Node>) -> TcbLocation {
        while is_parenthesized_expression(node) {
            let Some(inner) = node.expression() else {
                break;
            };
            node = inner;
        }
        let pos_node = self.get_tcb_position_node(node);
        let pos = node_start(pos_node, get_source_file_of_node(pos_node)).unwrap_or(0);
        TcbLocation::new_with_node(self.tcb_path.clone(), self.tcb_is_shim, pos, pos_node)
    }

    #[allow(clippy::self_only_used_in_recursion)]
    fn get_tcb_position_node(&self, node: P<Node>) -> P<Node> {
        if is_type_reference_node(node) {
            self.get_tcb_position_node(node.as_type_reference_node().type_name())
        } else if is_qualified_name(node) {
            node.as_qualified_name().right()
        } else if is_property_access_expression(node) {
            node.as_property_access_expression().name()
        } else if is_element_access_expression(node) {
            node.as_element_access_expression().argument_expression
        } else if is_call_expression(node) {
            self.get_tcb_position_node(node.as_call_expression().expression)
        } else if node.kind() == Kind::AsExpression {
            self.get_tcb_position_node(node.as_as_expression().expression)
        } else if is_non_null_expression(node) {
            match node.expression() {
                Some(inner) => self.get_tcb_position_node(inner),
                None => node,
            }
        } else {
            node
        }
    }

    #[allow(clippy::self_only_used_in_recursion)]
    fn get_tcb_position_for_node(&self, node: P<Node>) -> u32 {
        let pos_node = self.get_tcb_position_node(node);
        node_start(pos_node, get_source_file_of_node(pos_node)).unwrap_or(0)
    }
}

fn source_span_equal(a: &ParseSourceSpan, b: &ParseSourceSpan) -> bool {
    a.start.offset == b.start.offset && a.end.offset == b.end.offset
}

fn unwrap_signal_input_write_t_accessor(expr: P<Node>) -> Option<P<Node>> {
    if !is_element_access_expression(expr) {
        return None;
    }
    let ea = expr.as_element_access_expression();
    if !is_property_access_expression(ea.argument_expression) {
        return None;
    }
    let pa_name = ea.argument_expression.as_property_access_expression().name();
    let expected = R3Identifiers::input_signal_brand_write_type();
    if !is_identifier(pa_name)
        || Some(pa_name.text()) != expected.name.as_deref()
    {
        return None;
    }
    if is_property_access_expression(ea.expression)
        || is_element_access_expression(ea.expression)
        || is_identifier(ea.expression)
    {
        Some(ea.expression)
    } else {
        None
    }
}

fn unwrap_restricted_field_temp_variable(
    type_check_block: P<Node>,
    id: P<Node>,
) -> Option<(P<Node>, P<Node>, P<Node>)> {
    let declaration = find_variable_declaration(type_check_block, id.text())?;
    let var_decl = declaration.as_variable_declaration();
    let init = var_decl.initializer()?;
    if init.kind() != Kind::AsExpression {
        return None;
    }
    let type_node = init.as_as_expression().type_;
    if !is_indexed_access_type_node(type_node) {
        return None;
    }
    let idx_type = type_node.as_indexed_access_type_node();
    let mut object_type = idx_type.object_type;
    while object_type.kind() == Kind::ParenthesizedType {
        object_type = object_type.as_parenthesized_type_node().type_;
    }
    if !is_type_query_node(object_type) {
        return None;
    }
    let expr_name = object_type.as_type_query_node().expr_name;
    if !is_identifier(expr_name) || !is_literal_type_node(idx_type.index_type) {
        return None;
    }
    let literal = idx_type.index_type.as_literal_type_node().literal;
    if !is_string_literal_like(literal) {
        return None;
    }

    let field_ref =
        find_restricted_field_reference(type_check_block, expr_name.text(), literal.text());
    Some((
        field_ref.unwrap_or(literal),
        var_decl.name(),
        expr_name,
    ))
}

fn find_restricted_field_reference(
    root: P<Node>,
    instance_name: &str,
    field_name: &str,
) -> Option<P<Node>> {
    if is_type_query_node(root) {
        let expr_name = root.as_type_query_node().expr_name;
        if is_qualified_name(expr_name) {
            let qn = expr_name.as_qualified_name();
            if is_identifier(qn.left())
                && qn.left().text() == instance_name
                && qn.right().text() == field_name
            {
                return Some(expr_name);
            }
        }
    }
    let mut found = None;
    root.for_each_child(&mut |child| {
        if let Some(hit) = find_restricted_field_reference(child, instance_name, field_name) {
            found = Some(hit);
            true
        } else {
            false
        }
    });
    found
}

fn find_variable_declaration(root: P<Node>, name: &str) -> Option<P<Node>> {
    if is_variable_declaration(root) {
        let decl_name = root.as_variable_declaration().name();
        if is_identifier(decl_name) && decl_name.text() == name {
            return Some(root);
        }
    }
    let mut found = None;
    root.for_each_child(&mut |child| {
        if let Some(hit) = find_variable_declaration(child, name) {
            found = Some(hit);
            true
        } else {
            false
        }
    });
    found
}
