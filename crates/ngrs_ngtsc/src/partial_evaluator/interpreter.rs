//! AST interpreter performing static expression and type evaluation.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/interpreter.ts`.

use std::cell::RefCell;

use indexmap::IndexMap;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{Kind, ModifierFlags, Node, NodeFlags, NodeId, SourceFile};
use tsrs_core::P;

use super::builtin::{
    ArrayConcatBuiltinFn, ArraySliceBuiltinFn, LocalizeBuiltinFn, StringConcatBuiltinFn,
    expand_forward_ref, is_angular_forward_ref_reference, strip_localize_head_block,
    strip_localize_part_block, unwrap_expression,
};
use super::dynamic::DynamicValue;
use super::interface::{DependencyTracker, ForeignFunctionResolver, ForeignTypeResolver};
use super::result::{
    EnumValue, KnownFnKind, ResolvedModule, ResolvedValue, ResolvedValueArray, ResolvedValueMap,
    js_number_to_string, js_primitive_to_string,
};
use crate::imports::{OwningModule, Reference};
use crate::reflection::{
    ClassMemberKind, Declaration, DeclarationNode, FunctionDefinition, ReflectionHost, ViaModule,
};
use crate::util::typescript::{
    get_source_file, is_declaration, is_from_dts_file, is_type_declaration,
};

const MAX_CALL_RECURSION_DEPTH: usize = 32;

/// Parameter binding scope inside a statically evaluated function body, keyed by parameter `NodeId`.
pub type EvalScope = FxHashMap<NodeId, ResolvedValue>;

/// Evaluation context threaded through [`StaticInterpreter`].
#[derive(Clone)]
pub struct EvalContext<'a> {
    pub originating_file: Option<P<SourceFile>>,
    pub absolute_module_name: Option<String>,
    pub resolution_context: String,
    pub is_ambient: bool,
    pub scope: EvalScope,
    pub foreign_function_resolver: Option<&'a dyn ForeignFunctionResolver>,
    pub foreign_type_resolver: Option<&'a dyn ForeignTypeResolver>,
}

impl EvalContext<'_> {
    fn with_declaration(&self, origin_node: P<Node>, decl: &Declaration) -> Self {
        let mut next = self.clone();
        match &decl.via_module {
            Some(ViaModule::Module(via)) => {
                if self.absolute_module_name.as_deref() != Some(via.as_str()) {
                    next.absolute_module_name = Some(via.clone());
                    if let Some(sf) = get_source_file(origin_node) {
                        sf.file_name().clone_into(&mut next.resolution_context);
                    }
                }
                next.is_ambient = false;
            }
            Some(ViaModule::Ambient) => {
                next.is_ambient = true;
            }
            None => {}
        }
        next
    }

    fn with_scope(&self, scope: EvalScope) -> Self {
        let mut next = self.clone();
        next.scope = scope;
        next
    }
}

/// Static AST interpreter for TypeScript expressions and `.d.ts` type expressions.
///
/// Mirrors `StaticInterpreter` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/interpreter.ts`.
pub struct StaticInterpreter<'a, H: ReflectionHost + ?Sized = dyn ReflectionHost> {
    host: &'a H,
    dependency_tracker: Option<&'a dyn DependencyTracker>,
    active_declarations: RefCell<FxHashSet<NodeId>>,
    active_enum_maps: RefCell<FxHashMap<NodeId, IndexMap<String, EnumValue>>>,
    call_depth: RefCell<FxHashMap<NodeId, usize>>,
}

impl<'a, H: ReflectionHost + ?Sized> StaticInterpreter<'a, H> {
    /// Creates a new [`StaticInterpreter`].
    pub fn new(host: &'a H, dependency_tracker: Option<&'a dyn DependencyTracker>) -> Self {
        Self {
            host,
            dependency_tracker,
            active_declarations: RefCell::new(FxHashSet::default()),
            active_enum_maps: RefCell::new(FxHashMap::default()),
            call_depth: RefCell::new(FxHashMap::default()),
        }
    }

    /// Evaluates a TypeScript value expression node within `context`.
    #[inline]
    pub fn visit(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        self.visit_expression(node, context)
    }

    fn visit_expression(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let result = match node.kind() {
            Kind::TrueKeyword => return ResolvedValue::Boolean(true),
            Kind::FalseKeyword => return ResolvedValue::Boolean(false),
            Kind::NullKeyword => return ResolvedValue::Null,
            Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral => {
                return ResolvedValue::String(node.text().to_owned());
            }
            Kind::NumericLiteral => {
                return match parse_numeric_literal(node.text()) {
                    Some(n) => ResolvedValue::Number(n),
                    None => ResolvedValue::Dynamic(Box::new(
                        DynamicValue::from_unsupported_syntax(node),
                    )),
                };
            }
            Kind::TemplateExpression => self.visit_template_expression(node, context),
            Kind::TaggedTemplateExpression => self.visit_tagged_template_expression(node, context),
            Kind::ObjectLiteralExpression => self.visit_object_literal_expression(node, context),
            Kind::ArrayLiteralExpression => self.visit_array_literal_expression(node, context),
            Kind::Identifier => self.visit_identifier(node, context),
            Kind::PropertyAccessExpression => self.visit_property_access_expression(node, context),
            Kind::ElementAccessExpression => self.visit_element_access_expression(node, context),
            Kind::CallExpression => self.visit_call_expression(node, context),
            Kind::ConditionalExpression => self.visit_conditional_expression(node, context),
            Kind::PrefixUnaryExpression => self.visit_prefix_unary_expression(node, context),
            Kind::BinaryExpression => self.visit_binary_expression(node, context),
            Kind::ParenthesizedExpression => {
                self.visit_expression(node.as_parenthesized_expression().expression(), context)
            }
            Kind::AsExpression => {
                self.visit_expression(node.as_as_expression().expression(), context)
            }
            Kind::SatisfiesExpression => {
                self.visit_expression(node.as_satisfies_expression().expression(), context)
            }
            Kind::NonNullExpression => {
                self.visit_expression(node.as_non_null_expression().expression(), context)
            }
            Kind::TypeAssertionExpression => {
                self.visit_expression(node.as_type_assertion().expression(), context)
            }
            _ if self.host.is_class(node) => self.visit_declaration(node, context),
            _ => return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unsupported_syntax(node))),
        };

        if let ResolvedValue::Dynamic(dyn_val) = result {
            if dyn_val.node != node {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                    node, *dyn_val,
                )));
            }
            return ResolvedValue::Dynamic(dyn_val);
        }
        result
    }

    fn visit_array_literal_expression(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let elements = node.as_array_literal_expression().elements().nodes();
        let mut array = Vec::with_capacity(elements.len());
        for &element in elements {
            if tsrs_ast::is_spread_element(element) {
                array.extend(self.visit_spread_element(element, context));
            } else if element.kind() == Kind::OmittedExpression {
                array.push(ResolvedValue::Undefined);
            } else {
                array.push(self.visit_expression(element, context));
            }
        }
        ResolvedValue::Array(array)
    }

    fn visit_object_literal_expression(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let properties = node.as_object_literal_expression().properties().nodes();
        let mut map: ResolvedValueMap = IndexMap::with_capacity(properties.len());

        for &property in properties {
            if tsrs_ast::is_property_assignment(property) {
                let pa = property.as_property_assignment();
                let prop_name_node = pa.name();
                let Some(name) = self.string_name_from_property_name(prop_name_node, context)
                else {
                    return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                        node,
                        DynamicValue::from_dynamic_string(prop_name_node),
                    )));
                };
                map.insert(name, self.visit_expression(pa.initializer(), context));
            } else if tsrs_ast::is_shorthand_property_assignment(property) {
                let spa = property.as_shorthand_property_assignment();
                let name_node = spa.name();
                let prop_name = name_node.text().to_owned();
                match self.host.get_declaration_of_identifier(name_node) {
                    Some(decl)
                        if !is_type_declaration(decl.node)
                            || tsrs_ast::is_enum_declaration(decl.node) =>
                    {
                        let decl_ctx = context.with_declaration(name_node, &decl);
                        map.insert(prop_name, self.visit_declaration(decl.node, &decl_ctx));
                    }
                    _ => {
                        map.insert(
                            prop_name,
                            ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(property))),
                        );
                    }
                }
            } else if tsrs_ast::is_spread_assignment(property) {
                let spread_expr = property.as_spread_assignment().expression();
                let spread = self.visit_expression(spread_expr, context);
                match spread {
                    ResolvedValue::Dynamic(d) => {
                        return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                            node, *d,
                        )));
                    }
                    ResolvedValue::Map(other_map) => {
                        for (k, v) in other_map {
                            map.insert(k, v);
                        }
                    }
                    ResolvedValue::Module(module) => {
                        let exported = self.evaluate_module_exports(&module, context);
                        for (k, v) in exported {
                            map.insert(k, v);
                        }
                    }
                    other => {
                        return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                            node,
                            DynamicValue::from_invalid_expression_type(property, other),
                        )));
                    }
                }
            } else {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
            }
        }

        ResolvedValue::Map(map)
    }

    fn visit_template_expression(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let tmpl = node.as_template_expression();
        let mut out = String::from(tmpl.head().text());
        for &span_node in tmpl.template_spans().nodes() {
            let span = span_node.as_template_span();
            let expr = span.expression();
            let raw = self.visit(expr, context);
            let value = literal_value(raw, |_| {
                ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_string(expr)))
            });
            if let ResolvedValue::Dynamic(d) = value {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                    node, *d,
                )));
            }
            if let Some(piece) = js_primitive_to_string(&value) {
                out.push_str(&piece);
            }
            out.push_str(span.literal().text());
        }
        ResolvedValue::String(out)
    }

    fn visit_tagged_template_expression(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let tagged = node.as_tagged_template_expression();
        if !self.is_localize_tag(tagged.tag(), context) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unsupported_syntax(node)));
        }

        let template = tagged.template();
        if tsrs_ast::is_no_substitution_template_literal(template) {
            return ResolvedValue::String(strip_localize_head_block(template.text()));
        }
        if tsrs_ast::is_template_expression(template) {
            let tmpl = template.as_template_expression();
            let mut out = strip_localize_head_block(tmpl.head().text());
            for &span_node in tmpl.template_spans().nodes() {
                let span = span_node.as_template_span();
                let expr = span.expression();
                let raw = self.visit(expr, context);
                let value = literal_value(raw, |_| {
                    ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_string(expr)))
                });
                if let ResolvedValue::Dynamic(d) = value {
                    return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                        node, *d,
                    )));
                }
                if let Some(piece) = js_primitive_to_string(&value) {
                    out.push_str(&piece);
                }
                out.push_str(&strip_localize_part_block(span.literal().text()));
            }
            return ResolvedValue::String(out);
        }

        ResolvedValue::Dynamic(Box::new(DynamicValue::from_unsupported_syntax(node)))
    }

    fn is_localize_tag(&self, tag: P<Node>, context: &EvalContext<'a>) -> bool {
        let tag = unwrap_expression(tag);
        if tsrs_ast::is_identifier(tag) && tag.text() == "$localize" {
            return true;
        }
        match self.visit_expression(tag, context) {
            ResolvedValue::KnownFn(KnownFnKind::Localize(_)) => true,
            ResolvedValue::Reference(r) => r.debug_name() == Some("$localize"),
            _ => false,
        }
    }

    fn visit_identifier(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let Some(decl) = self.host.get_declaration_of_identifier(node) else {
            return match node.text() {
                "undefined" => ResolvedValue::Undefined,
                "forwardRef" => ResolvedValue::KnownFn(KnownFnKind::ForwardRef),
                "$localize" => ResolvedValue::KnownFn(KnownFnKind::Localize(LocalizeBuiltinFn)),
                _ => {
                    if let Some(tracker) = self.dependency_tracker
                        && let Some(origin_sf) = context.originating_file
                        && self.host.get_import_of_identifier(node).is_some()
                    {
                        tracker.record_dependency_analysis_failure(origin_sf);
                    }
                    ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown_identifier(node)))
                }
            };
        };

        let decl_context = context.with_declaration(node, &decl);
        let mut result = self.visit_declaration(decl.node, &decl_context);
        match &mut result {
            ResolvedValue::Reference(ref_) => {
                if !ref_.synthetic {
                    ref_.add_identifier(node);
                }
            }
            ResolvedValue::Dynamic(dyn_val) => {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                    node,
                    (**dyn_val).clone(),
                )));
            }
            _ => {}
        }
        result
    }

    fn visit_declaration(&self, node: DeclarationNode, context: &EvalContext<'a>) -> ResolvedValue {
        if let Some(tracker) = self.dependency_tracker
            && let Some(origin_sf) = context.originating_file
            && let Some(decl_sf) = get_source_file(node)
        {
            tracker.add_dependency(origin_sf, decl_sf);
        }

        if self.host.is_class(node) {
            ResolvedValue::Reference(self.get_reference(node, context))
        } else if tsrs_ast::is_variable_declaration(node) {
            self.visit_variable_declaration(node, context)
        } else if node.kind() == Kind::Parameter {
            let param_id = tsrs_ast::get_node_id(node);
            if let Some(val) = context.scope.get(&param_id) {
                val.clone()
            } else {
                ResolvedValue::Reference(self.get_reference(node, context))
            }
        } else if tsrs_ast::is_export_assignment(node) {
            self.visit_expression(node.as_export_assignment().expression(), context)
        } else if tsrs_ast::is_enum_declaration(node) {
            self.visit_enum_declaration(node, context)
        } else if tsrs_ast::is_enum_member(node) {
            self.visit_enum_member_declaration(node, context)
        } else if tsrs_ast::is_source_file(node) {
            self.visit_source_file(node, context)
        } else if tsrs_ast::is_binding_element(node) {
            self.visit_binding_element(node, context)
        } else {
            ResolvedValue::Reference(self.get_reference(node, context))
        }
    }

    fn visit_variable_declaration(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let node_id = tsrs_ast::get_node_id(node);
        if !self.active_declarations.borrow_mut().insert(node_id) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_circular_reference(node)));
        }
        let result = self.visit_variable_declaration_inner(node, context);
        self.active_declarations.borrow_mut().remove(&node_id);
        result
    }

    fn visit_variable_declaration_inner(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        if let Some(value) = self.host.get_variable_value(node) {
            return self.visit_expression(value, context);
        }
        if is_variable_declaration_declared(node) {
            if let Some(type_node) = node.as_variable_declaration().type_() {
                let evaluated_type = self.visit_type(type_node, context);
                if !evaluated_type.is_dynamic() {
                    return evaluated_type;
                }
            }
            if node.as_variable_declaration().name().kind() == Kind::Identifier
                && node.as_variable_declaration().name().text() == "$localize"
            {
                return ResolvedValue::KnownFn(KnownFnKind::Localize(LocalizeBuiltinFn));
            }
            return ResolvedValue::Reference(self.get_reference(node, context));
        }
        ResolvedValue::Undefined
    }

    fn visit_enum_declaration(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let enum_map = self.evaluate_enum_members(node, context);
        let mut map = IndexMap::with_capacity(enum_map.len());
        for (name, ev) in enum_map {
            map.insert(name, ResolvedValue::Enum(ev));
        }
        ResolvedValue::Map(map)
    }

    fn visit_enum_member_declaration(
        &self,
        member_node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let Some(parent) = member_node.parent().filter(|&p| tsrs_ast::is_enum_declaration(p))
        else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(member_node)));
        };
        let parent_id = tsrs_ast::get_node_id(parent);
        let member_name_node = member_node.as_enum_member().name();
        let Some(member_name) = self.string_name_from_property_name(member_name_node, context)
        else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(member_node)));
        };

        if let Some(in_progress) = self.active_enum_maps.borrow().get(&parent_id) {
            if let Some(existing) = in_progress.get(&member_name) {
                return ResolvedValue::Enum(existing.clone());
            }
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_circular_reference(
                member_node,
            )));
        }

        let enum_map = self.evaluate_enum_members(parent, context);
        match enum_map.get(&member_name) {
            Some(ev) => ResolvedValue::Enum(ev.clone()),
            None => ResolvedValue::Undefined,
        }
    }

    fn evaluate_enum_members(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> IndexMap<String, EnumValue> {
        let enum_id = tsrs_ast::get_node_id(node);
        if let Some(existing) = self.active_enum_maps.borrow().get(&enum_id) {
            return existing.clone();
        }

        let enum_ref = self.get_reference(node, context);
        self.active_enum_maps
            .borrow_mut()
            .insert(enum_id, IndexMap::new());

        let mut next_numeric: Option<f64> = Some(0.0);
        for &member in node.as_enum_declaration().members().nodes() {
            let em = member.as_enum_member();
            let Some(name) = self.string_name_from_property_name(em.name(), context) else {
                next_numeric = None;
                continue;
            };

            let member_id = tsrs_ast::get_node_id(member);
            if !self.active_declarations.borrow_mut().insert(member_id) {
                let dyn_ev = EnumValue::new(
                    enum_ref.clone(),
                    name.clone(),
                    ResolvedValue::Dynamic(Box::new(DynamicValue::from_circular_reference(member))),
                );
                if let Some(partial) = self.active_enum_maps.borrow_mut().get_mut(&enum_id) {
                    partial.insert(name, dyn_ev);
                }
                next_numeric = None;
                continue;
            }

            let resolved = match em.initializer() {
                Some(init) => {
                    let raw = self.visit(init, context);
                    let unwrapped = match raw {
                        ResolvedValue::Enum(ev) => *ev.resolved,
                        other => other,
                    };
                    match &unwrapped {
                        ResolvedValue::Number(n) if n.is_finite() => {
                            next_numeric = Some(*n + 1.0);
                        }
                        _ => {
                            next_numeric = None;
                        }
                    }
                    unwrapped
                }
                None => match next_numeric {
                    Some(val) => {
                        next_numeric = Some(val + 1.0);
                        ResolvedValue::Number(val)
                    }
                    None => ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(member))),
                },
            };

            self.active_declarations.borrow_mut().remove(&member_id);
            let ev = EnumValue::new(enum_ref.clone(), name.clone(), resolved);
            if let Some(partial) = self.active_enum_maps.borrow_mut().get_mut(&enum_id) {
                partial.insert(name, ev);
            }
        }

        self.active_enum_maps
            .borrow_mut()
            .remove(&enum_id)
            .unwrap_or_default()
    }

    fn visit_element_access_expression(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let ea = node.as_element_access_expression();
        let lhs = self.visit_expression(ea.expression(), context);
        if let ResolvedValue::Dynamic(d) = lhs {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)));
        }
        if ea.question_dot_token().is_some() && lhs.is_null_or_undefined() {
            return ResolvedValue::Undefined;
        }
        let rhs = self.visit_expression(ea.argument_expression(), context);
        let rhs = match rhs {
            ResolvedValue::Enum(ev) => *ev.resolved,
            other => other,
        };
        match rhs {
            ResolvedValue::Dynamic(d) => {
                ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)))
            }
            ResolvedValue::String(s) => {
                self.access_helper(node, lhs, PropertyKey::String(s), context)
            }
            ResolvedValue::Number(n) => {
                self.access_helper(node, lhs, PropertyKey::Number(n), context)
            }
            other => ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                node, other,
            ))),
        }
    }

    fn visit_property_access_expression(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let pa = node.as_property_access_expression();
        let lhs = self.visit_expression(pa.expression(), context);
        if let ResolvedValue::Dynamic(d) = lhs {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)));
        }
        if pa.question_dot_token().is_some() && lhs.is_null_or_undefined() {
            return ResolvedValue::Undefined;
        }
        let lhs_is_module = matches!(lhs, ResolvedValue::Module(_));
        let rhs = pa.name().text().to_owned();
        let mut result = self.access_helper(node, lhs, PropertyKey::String(rhs), context);
        if lhs_is_module
            && let ResolvedValue::Reference(ref mut ref_) = result
            && !ref_.synthetic
            && tsrs_ast::is_identifier(pa.expression())
            && self
                .host
                .get_import_of_identifier(pa.expression())
                .is_some_and(|imp| {
                    tsrs_ast::is_import_declaration(imp.node)
                        && imp
                            .node
                            .as_import_declaration()
                            .import_clause()
                            .and_then(|ic| ic.as_import_clause().named_bindings())
                            .is_some_and(tsrs_ast::is_namespace_import)
                })
        {
            ref_.add_expression(node);
        }
        result
    }

    fn visit_source_file(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let Some(declarations) = self.host.get_exports_of_module(node) else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        };
        ResolvedValue::Module(ResolvedModule::from_module_context(
            declarations,
            node,
            context.absolute_module_name.clone(),
            context.resolution_context.clone(),
        ))
    }

    fn evaluate_module_export(
        &self,
        module: &ResolvedModule,
        name: &str,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        if let Some(custom) = module.custom_evaluator() {
            return match module.exports().get(name) {
                Some(decl) => custom(decl),
                None => ResolvedValue::Undefined,
            };
        }
        let Some(decl) = module.exports().get(name) else {
            return ResolvedValue::Undefined;
        };
        let mut base_ctx = context.clone();
        base_ctx.absolute_module_name = module.absolute_module_name().map(str::to_owned);
        if !module.resolution_context().is_empty() {
            module
                .resolution_context()
                .clone_into(&mut base_ctx.resolution_context);
        }
        let origin_node = module.module_node().unwrap_or(decl.node);
        let decl_ctx = base_ctx.with_declaration(origin_node, decl);
        self.visit_declaration(decl.node, &decl_ctx)
    }

    fn evaluate_module_exports(
        &self,
        module: &ResolvedModule,
        context: &EvalContext<'a>,
    ) -> ResolvedValueMap {
        let mut out = IndexMap::with_capacity(module.exports().len());
        for name in module.exports().keys() {
            out.insert(
                name.clone(),
                self.evaluate_module_export(module, name, context),
            );
        }
        out
    }

    fn access_helper(
        &self,
        node: P<Node>,
        lhs: ResolvedValue,
        rhs: PropertyKey,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let str_index = rhs.as_string();
        match lhs {
            ResolvedValue::Map(map) => map
                .get(&str_index)
                .cloned()
                .unwrap_or(ResolvedValue::Undefined),
            ResolvedValue::Module(module) => {
                self.evaluate_module_export(&module, &str_index, context)
            }
            ResolvedValue::Array(arr) => match &rhs {
                PropertyKey::String(s) if s == "length" => ResolvedValue::Number(arr.len() as f64),
                PropertyKey::String(s) if s == "slice" => {
                    ResolvedValue::KnownFn(KnownFnKind::ArraySlice(ArraySliceBuiltinFn::new(arr)))
                }
                PropertyKey::String(s) if s == "concat" => ResolvedValue::KnownFn(
                    KnownFnKind::ArrayConcat(ArrayConcatBuiltinFn::new(arr)),
                ),
                PropertyKey::Number(n) if n.is_finite() && n.fract() == 0.0 => {
                    let idx = *n as isize;
                    if idx < 0 || (idx as usize) >= arr.len() {
                        ResolvedValue::Undefined
                    } else {
                        arr[idx as usize].clone()
                    }
                }
                _ => ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                    node,
                    rhs.into_resolved_value(),
                ))),
            },
            ResolvedValue::String(s) => match &rhs {
                PropertyKey::String(prop) if prop == "length" => {
                    ResolvedValue::Number(tsrs_core::utf16_len(&s) as f64)
                }
                PropertyKey::String(prop) if prop == "concat" => ResolvedValue::KnownFn(
                    KnownFnKind::StringConcat(StringConcatBuiltinFn::new(s)),
                ),
                PropertyKey::Number(n) if n.is_finite() && n.fract() == 0.0 => {
                    let idx = *n as isize;
                    if idx < 0 {
                        ResolvedValue::Undefined
                    } else {
                        s.chars()
                            .nth(idx as usize)
                            .map_or(ResolvedValue::Undefined, |ch| {
                                ResolvedValue::String(ch.to_string())
                            })
                    }
                }
                _ => ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node))),
            },
            ResolvedValue::Reference(ref_) => {
                let ref_node = ref_.node;
                if let Some(clazz) = self.host.as_class_declaration(ref_node) {
                    let module = owning_module(context, ref_.best_guess_owning_module.as_ref());
                    let members = self.host.get_members_of_class(&clazz);
                    let member = members
                        .iter()
                        .filter(|m| m.is_static && m.name == str_index)
                        .find(|m| {
                            m.value.is_some()
                                || m.implementation.and_then(|n| n.body()).is_some()
                                || m.node.and_then(|n| n.body()).is_some()
                        })
                        .or_else(|| {
                            members
                                .iter()
                                .find(|m| m.is_static && m.name == str_index)
                        });

                    let Some(member) = member else {
                        return ResolvedValue::Undefined;
                    };

                    if let Some(val_expr) = member.value {
                        let prop_id = member
                            .node
                            .map_or_else(|| tsrs_ast::get_node_id(val_expr), tsrs_ast::get_node_id);
                        if !self.active_declarations.borrow_mut().insert(prop_id) {
                            return ResolvedValue::Dynamic(Box::new(
                                DynamicValue::from_circular_reference(node),
                            ));
                        }
                        let mut member_ctx = context.clone();
                        if let Some(om) = &module {
                            member_ctx.absolute_module_name = Some(om.specifier.clone());
                        }
                        let evaluated = self.visit_expression(val_expr, &member_ctx);
                        self.active_declarations.borrow_mut().remove(&prop_id);
                        return evaluated;
                    }
                    if member.kind == ClassMemberKind::Property
                        && let Some(tn) = member.type_node
                        && (is_from_dts_file(ref_node)
                            || ref_node.flags().intersects(NodeFlags::Ambient))
                    {
                        let evaluated_type = self.visit_type(tn, context);
                        if !evaluated_type.is_dynamic() {
                            return evaluated_type;
                        }
                    }
                    if let Some(impl_node) = member.implementation {
                        return ResolvedValue::Reference(Reference::with_owning_module(
                            impl_node, module,
                        ));
                    }
                    if let Some(m_node) = member.node {
                        return ResolvedValue::Reference(Reference::with_owning_module(
                            m_node, module,
                        ));
                    }
                    ResolvedValue::Undefined
                } else if is_declaration(ref_node) {
                    ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                        node,
                        DynamicValue::from_external_reference(ref_node, ref_),
                    )))
                } else {
                    ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)))
                }
            }
            ResolvedValue::Dynamic(d) => {
                ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)))
            }
            ResolvedValue::Synthetic(syn) => {
                ResolvedValue::Dynamic(Box::new(DynamicValue::from_synthetic_input(node, syn)))
            }
            _ => ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node))),
        }
    }

    fn visit_call_expression(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let call = node.as_call_expression();
        let callee_expr = call.expression();
        let lhs = self.visit_expression(callee_expr, context);

        if let ResolvedValue::Dynamic(d) = lhs {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)));
        }

        if let ResolvedValue::KnownFn(known_fn) = lhs {
            if matches!(known_fn, KnownFnKind::ForwardRef) {
                let raw_args = call.arguments().nodes();
                if raw_args.len() == 1
                    && let Some(expanded) = expand_forward_ref(raw_args[0])
                {
                    return self.visit_ffr_expression(expanded, context);
                }
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
            }
            let args = self.evaluate_function_arguments(node, context);
            return known_fn.evaluate(node, &args);
        }

        let ResolvedValue::Reference(lhs_ref) = lhs else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                callee_expr,
                lhs,
            )));
        };

        let Some(fn_def) = self.host.get_definition_of_function(lhs_ref.node) else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                callee_expr,
                ResolvedValue::Reference(lhs_ref),
            )));
        };

        if !is_function_or_method_reference(&lhs_ref) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                callee_expr,
                ResolvedValue::Reference(lhs_ref),
            )));
        }

        let body_is_none = fn_def.body.is_none();
        let mut resolve_ffr_expr = |expr: P<Node>| -> ResolvedValue {
            let mut ffr_ctx = context.clone();
            if body_is_none
                && get_source_file(expr) != get_source_file(callee_expr)
                && let Some(om) = &lhs_ref.best_guess_owning_module
            {
                ffr_ctx.absolute_module_name = Some(om.specifier.clone());
                ffr_ctx.resolution_context.clone_from(&om.resolution_context);
            }
            self.visit_ffr_expression(expr, &ffr_ctx)
        };

        // Foreign function (bodyless `.d.ts` / `declare function`) with an explicit resolver.
        if body_is_none {
            if let Some(ffr) = context.foreign_function_resolver {
                let unresolvable = DynamicValue::from_dynamic_input(
                    node,
                    DynamicValue::from_external_reference(callee_expr, lhs_ref.clone()),
                );
                let resolved = ffr.resolve(&lhs_ref, node, &mut resolve_ffr_expr, unresolvable);
                if !resolved.is_dynamic() {
                    return resolved;
                }
                // If explicit FFR declined and this is `@angular/core` `forwardRef`, unwrap directly!
                if is_angular_forward_ref_reference(&lhs_ref, false)
                    && call.arguments().nodes().len() == 1
                    && let Some(expanded) = expand_forward_ref(call.arguments().nodes()[0])
                {
                    return resolve_ffr_expr(expanded);
                }
                return resolved;
            }

            // Built-in `forwardRef(() => MyClass)` support even when no ForeignFunctionResolver is supplied.
            if is_angular_forward_ref_reference(&lhs_ref, true)
                && call.arguments().nodes().len() == 1
                && let Some(expanded) = expand_forward_ref(call.arguments().nodes()[0])
            {
                return resolve_ffr_expr(expanded);
            }

            // Built-in downleveled `$localize(parts, ...subs)` support.
            if lhs_ref.debug_name() == Some("$localize") {
                let args = self.evaluate_function_arguments(node, context);
                return LocalizeBuiltinFn.evaluate(node, &args);
            }
        }

        let res = self.visit_function_body(node, &fn_def, context);

        if res.is_dynamic() {
            if let Some(ffr) = context.foreign_function_resolver {
                let unresolvable = DynamicValue::from_complex_function_call(node, fn_def);
                return ffr.resolve(&lhs_ref, node, &mut resolve_ffr_expr, unresolvable);
            }
            if is_angular_forward_ref_reference(&lhs_ref, false)
                && call.arguments().nodes().len() == 1
                && let Some(expanded) = expand_forward_ref(call.arguments().nodes()[0])
            {
                return resolve_ffr_expr(expanded);
            }
        }

        res
    }

    fn visit_ffr_expression(&self, expr: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let mut res = self.visit_expression(expr, context);
        if let ResolvedValue::Reference(ref_) = &mut res {
            ref_.synthetic = true;
        }
        res
    }

    fn visit_function_body(
        &self,
        node: P<Node>,
        fn_def: &FunctionDefinition,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let Some(body) = &fn_def.body else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        };
        if body.len() != 1 || !tsrs_ast::is_return_statement(body[0]) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_complex_function_call(
                node,
                fn_def.clone(),
            )));
        }

        let fn_id = tsrs_ast::get_node_id(fn_def.node);
        {
            let mut depths = self.call_depth.borrow_mut();
            let depth = depths.entry(fn_id).or_insert(0);
            if *depth >= MAX_CALL_RECURSION_DEPTH {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_circular_reference(
                    node,
                )));
            }
            *depth += 1;
        }

        let args = self.evaluate_function_arguments(node, context);
        let mut new_scope = context.scope.clone();
        for (index, param) in fn_def.parameters.iter().enumerate() {
            let param_decl = param.node.as_parameter_declaration();
            let mut arg_val = if param_decl.dot_dot_dot_token().is_some() {
                let rest = if index < args.len() {
                    args[index..].to_vec()
                } else {
                    Vec::new()
                };
                Some(ResolvedValue::Array(rest))
            } else {
                args.get(index).cloned()
            };

            if matches!(arg_val, None | Some(ResolvedValue::Undefined))
                && let Some(init) = param.initializer
            {
                let init_ctx = context.with_scope(new_scope.clone());
                arg_val = Some(self.visit_expression(init, &init_ctx));
            }

            let resolved_arg = arg_val.unwrap_or(ResolvedValue::Undefined);
            let name_node = param_decl.name();
            if tsrs_ast::is_object_binding_pattern(name_node)
                || tsrs_ast::is_array_binding_pattern(name_node)
            {
                let bind_ctx = context.with_scope(new_scope.clone());
                self.bind_pattern_into_scope(name_node, &resolved_arg, &bind_ctx, &mut new_scope);
            } else {
                new_scope.insert(tsrs_ast::get_node_id(param.node), resolved_arg);
            }
        }

        let callee_context = context.with_scope(new_scope);
        let ret = body[0].as_return_statement();
        let out = match ret.expression() {
            Some(expr) => self.visit_expression(expr, &callee_context),
            None => ResolvedValue::Undefined,
        };

        {
            let mut depths = self.call_depth.borrow_mut();
            if let Some(d) = depths.get_mut(&fn_id) {
                *d = d.saturating_sub(1);
                if *d == 0 {
                    depths.remove(&fn_id);
                }
            }
        }

        out
    }

    fn bind_pattern_into_scope(
        &self,
        pattern: P<Node>,
        value: &ResolvedValue,
        context: &EvalContext<'a>,
        scope: &mut EvalScope,
    ) {
        let is_array = tsrs_ast::is_array_binding_pattern(pattern);
        for (idx, &elem) in pattern.as_binding_pattern().elements().nodes().iter().enumerate() {
            if !tsrs_ast::is_binding_element(elem) {
                continue;
            }
            let be = elem.as_binding_element();
            let key = if is_array {
                PropertyKey::Number(idx as f64)
            } else {
                let Some(prop_node) = be.property_name().or_else(|| be.name()) else {
                    continue;
                };
                let Some(k) = self.string_name_from_property_name(prop_node, context) else {
                    continue;
                };
                PropertyKey::String(k)
            };
            let mut extracted = self.access_helper(elem, value.clone(), key, context);
            if extracted.is_undefined()
                && let Some(init) = be.initializer()
            {
                extracted = self.visit_expression(init, context);
            }
            if let Some(target_name) = be.name() {
                if tsrs_ast::is_identifier(target_name) {
                    scope.insert(tsrs_ast::get_node_id(elem), extracted);
                } else if tsrs_ast::is_object_binding_pattern(target_name)
                    || tsrs_ast::is_array_binding_pattern(target_name)
                {
                    self.bind_pattern_into_scope(target_name, &extracted, context, scope);
                }
            }
        }
    }

    fn visit_conditional_expression(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let cond_expr = node.as_conditional_expression();
        let condition = self.visit_expression(cond_expr.condition(), context);
        if let ResolvedValue::Dynamic(d) = condition {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)));
        }
        if condition.is_truthy() {
            self.visit_expression(cond_expr.when_true(), context)
        } else {
            self.visit_expression(cond_expr.when_false(), context)
        }
    }

    fn visit_prefix_unary_expression(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValue {
        let unary = node.as_prefix_unary_expression();
        let op = unary.operator();
        if !matches!(
            op,
            Kind::TildeToken | Kind::MinusToken | Kind::PlusToken | Kind::ExclamationToken
        ) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unsupported_syntax(node)));
        }

        let operand = unary.operand();
        let value = self.visit_expression(operand, context);
        if let ResolvedValue::Dynamic(d) = value {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)));
        }

        match op {
            Kind::ExclamationToken => ResolvedValue::Boolean(!value.is_truthy()),
            Kind::PlusToken => match unwrap_enum(&value) {
                ResolvedValue::Number(_) | ResolvedValue::Boolean(_) | ResolvedValue::Null | ResolvedValue::Undefined | ResolvedValue::String(_) => {
                    ResolvedValue::Number(js_to_number(unwrap_enum(&value)))
                }
                _ => ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                    operand, value,
                ))),
            },
            Kind::MinusToken => match unwrap_enum(&value) {
                ResolvedValue::Number(_) | ResolvedValue::Boolean(_) | ResolvedValue::Null | ResolvedValue::Undefined | ResolvedValue::String(_) => {
                    ResolvedValue::Number(-js_to_number(unwrap_enum(&value)))
                }
                _ => ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                    operand, value,
                ))),
            },
            Kind::TildeToken => match unwrap_enum(&value) {
                ResolvedValue::Number(_) | ResolvedValue::Boolean(_) | ResolvedValue::Null | ResolvedValue::Undefined | ResolvedValue::String(_) => {
                    let i = js_to_int32(js_to_number(unwrap_enum(&value)));
                    ResolvedValue::Number(f64::from(!i))
                }
                _ => ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                    operand, value,
                ))),
            },
            _ => unreachable!(),
        }
    }

    fn visit_binary_expression(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let bin = node.as_binary_expression();
        let op_kind = bin.operator_token().kind();
        let is_literal_op = match op_kind {
            Kind::PlusToken
            | Kind::MinusToken
            | Kind::AsteriskToken
            | Kind::SlashToken
            | Kind::PercentToken
            | Kind::AmpersandToken
            | Kind::BarToken
            | Kind::CaretToken
            | Kind::LessThanToken
            | Kind::LessThanEqualsToken
            | Kind::GreaterThanToken
            | Kind::GreaterThanEqualsToken
            | Kind::EqualsEqualsToken
            | Kind::EqualsEqualsEqualsToken
            | Kind::ExclamationEqualsToken
            | Kind::ExclamationEqualsEqualsToken
            | Kind::LessThanLessThanToken
            | Kind::GreaterThanGreaterThanToken
            | Kind::GreaterThanGreaterThanGreaterThanToken
            | Kind::AsteriskAsteriskToken => true,
            Kind::AmpersandAmpersandToken
            | Kind::BarBarToken
            | Kind::QuestionQuestionToken => false,
            _ => {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unsupported_syntax(
                    node,
                )));
            }
        };

        let left_node = bin.left();
        let right_node = bin.right();
        let (lhs, rhs) = if is_literal_op {
            let l = literal_value(self.visit_expression(left_node, context), |val| {
                ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                    left_node, val,
                )))
            });
            let r = literal_value(self.visit_expression(right_node, context), |val| {
                ResolvedValue::Dynamic(Box::new(DynamicValue::from_invalid_expression_type(
                    right_node, val,
                )))
            });
            (l, r)
        } else {
            (
                self.visit_expression(left_node, context),
                self.visit_expression(right_node, context),
            )
        };

        if let ResolvedValue::Dynamic(d) = lhs {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)));
        }
        if let ResolvedValue::Dynamic(d) = rhs {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(node, *d)));
        }

        evaluate_binary_op(op_kind, lhs, rhs)
    }

    fn evaluate_function_arguments(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValueArray {
        let raw_args = node.as_call_expression().arguments().nodes();
        let mut args = Vec::with_capacity(raw_args.len());
        for &arg in raw_args {
            if tsrs_ast::is_spread_element(arg) {
                args.extend(self.visit_spread_element(arg, context));
            } else {
                args.push(self.visit_expression(arg, context));
            }
        }
        args
    }

    fn visit_spread_element(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> ResolvedValueArray {
        let spread = self.visit_expression(node.as_spread_element().expression(), context);
        match spread {
            ResolvedValue::Dynamic(d) => {
                vec![ResolvedValue::Dynamic(Box::new(
                    DynamicValue::from_dynamic_input(node, *d),
                ))]
            }
            ResolvedValue::Array(arr) => arr,
            other => {
                vec![ResolvedValue::Dynamic(Box::new(
                    DynamicValue::from_invalid_expression_type(node, other),
                ))]
            }
        }
    }

    fn visit_binding_element(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let node_id = tsrs_ast::get_node_id(node);
        if let Some(scoped) = context.scope.get(&node_id) {
            return scoped.clone();
        }

        let mut path: Vec<P<Node>> = Vec::new();
        let mut closest_decl = node;
        while tsrs_ast::is_binding_element(closest_decl)
            || tsrs_ast::is_array_binding_pattern(closest_decl)
            || tsrs_ast::is_object_binding_pattern(closest_decl)
        {
            if tsrs_ast::is_binding_element(closest_decl) {
                path.push(closest_decl);
            }
            let Some(parent) = closest_decl.parent() else {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
            };
            closest_decl = parent;
        }
        path.reverse();

        if !tsrs_ast::is_variable_declaration(closest_decl) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        }
        let Some(initializer) = closest_decl.as_variable_declaration().initializer() else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        };

        let mut value = self.visit(initializer, context);
        for element in path {
            let Some(parent) = element.parent() else {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(element)));
            };
            let key = if tsrs_ast::is_array_binding_pattern(parent) {
                let elems = parent.as_binding_pattern().elements().nodes();
                let Some(idx) = elems.iter().position(|&e| e == element) else {
                    return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(element)));
                };
                PropertyKey::Number(idx as f64)
            } else {
                let be = element.as_binding_element();
                let Some(name_node) = be.property_name().or_else(|| be.name()) else {
                    return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(element)));
                };
                let Some(prop_str) = self.string_name_from_property_name(name_node, context) else {
                    return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(element)));
                };
                PropertyKey::String(prop_str)
            };

            value = self.access_helper(element, value, key, context);
            if value.is_dynamic() {
                return value;
            }
            if value.is_undefined()
                && let Some(default_init) = element.as_binding_element().initializer()
            {
                value = self.visit_expression(default_init, context);
                if value.is_dynamic() {
                    return value;
                }
            }
        }
        value
    }

    fn string_name_from_property_name(
        &self,
        node: P<Node>,
        context: &EvalContext<'a>,
    ) -> Option<String> {
        if tsrs_ast::is_identifier(node)
            || tsrs_ast::is_string_literal(node)
            || tsrs_ast::is_numeric_literal(node)
        {
            Some(node.text().to_owned())
        } else if tsrs_ast::is_computed_property_name(node) {
            let evaluated =
                self.visit_expression(node.as_computed_property_name().expression(), context);
            match unwrap_enum(&evaluated) {
                ResolvedValue::String(s) => Some(s.clone()),
                ResolvedValue::Number(n) if n.is_finite() => Some(js_number_to_string(*n)),
                _ => None,
            }
        } else {
            None
        }
    }

    fn get_reference(&self, node: DeclarationNode, context: &EvalContext<'a>) -> Reference {
        if context.is_ambient {
            Reference::ambient(node)
        } else {
            Reference::with_owning_module(node, owning_module(context, None))
        }
    }

    /// Evaluates a TypeScript `TypeNode` to a [`ResolvedValue`] (used for `.d.ts` Ivy metadata).
    pub fn visit_type(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        match node.kind() {
            Kind::LiteralType => {
                self.visit_expression(node.as_literal_type_node().literal(), context)
            }
            Kind::TupleType => self.visit_tuple_type(node, context),
            Kind::NamedTupleMember => {
                self.visit_type(node.as_named_tuple_member().type_(), context)
            }
            Kind::TypeOperator
                if node.as_type_operator_node().operator() == Kind::ReadonlyKeyword =>
            {
                self.visit_type(node.as_type_operator_node().type_(), context)
            }
            Kind::ParenthesizedType => {
                self.visit_type(node.as_parenthesized_type_node().type_(), context)
            }
            Kind::IntersectionType => self.visit_intersection_type(node, context),
            Kind::TypeQuery => self.visit_type_query(node, context),
            Kind::TypeReference => self.visit_type_reference(node, context),
            Kind::ImportType => self.visit_import_type(node, context),
            _ => ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_type(node))),
        }
    }

    fn visit_intersection_type(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        for &member in node.as_intersection_type_node().types().nodes() {
            let result = self.visit_type(member, context);
            let is_var_ref = matches!(
                &result,
                ResolvedValue::Reference(r) if tsrs_ast::is_variable_declaration(r.node)
            );
            if !result.is_dynamic() && !is_var_ref {
                return result;
            }
        }
        ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_type(node)))
    }

    fn visit_tuple_type(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let elements = node.as_tuple_type_node().elements().nodes();
        let mut res = Vec::with_capacity(elements.len());
        for &elem in elements {
            res.push(self.visit_type(elem, context));
        }
        ResolvedValue::Array(res)
    }

    fn visit_type_query(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let expr_name = right_most_entity_name(node.as_type_query_node().expr_name());
        if !tsrs_ast::is_identifier(expr_name) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        }
        let Some(decl) = self.host.get_declaration_of_identifier(expr_name) else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown_identifier(
                expr_name,
            )));
        };
        let decl_context = context.with_declaration(node, &decl);
        self.visit_declaration(decl.node, &decl_context)
    }

    fn visit_import_type(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let imp_type = node.as_import_type_node();
        let Some(qualifier) = imp_type.qualifier() else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_type(node)));
        };
        let name = right_most_entity_name(qualifier);
        if !tsrs_ast::is_identifier(name) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        }

        let Some(decl) = self.host.get_declaration_of_identifier(name) else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown_identifier(name)));
        };

        let mut decl_context = context.with_declaration(node, &decl);
        let argument = imp_type.argument();
        if (decl_context.absolute_module_name == context.absolute_module_name
            || decl_context.is_ambient)
            && argument.kind() == Kind::LiteralType
        {
            let lit = argument.as_literal_type_node().literal();
            if tsrs_ast::is_string_literal(lit) && !lit.text().starts_with('.') {
                decl_context.absolute_module_name = Some(lit.text().to_owned());
                decl_context.is_ambient = false;
                if let Some(sf) = get_source_file(node) {
                    sf.file_name().clone_into(&mut decl_context.resolution_context);
                }
            }
        }
        self.visit_declaration(decl.node, &decl_context)
    }

    fn visit_type_reference(&self, node: P<Node>, context: &EvalContext<'a>) -> ResolvedValue {
        let tr = node.as_type_reference_node();
        let type_name = right_most_entity_name(tr.type_name());
        if !tsrs_ast::is_identifier(type_name) {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        }

        // `ReturnType<typeof someFn>` with a `ForeignTypeResolver`.
        if type_name.text() == "ReturnType"
            && let Some(type_args) = tr.type_arguments()
            && type_args.nodes().len() == 1
        {
            let fn_val = self.visit_type(type_args.nodes()[0], context);
            if let ResolvedValue::Reference(fn_ref) = fn_val {
                let decl = fn_ref.node;
                if (tsrs_ast::is_function_declaration(decl)
                    || tsrs_ast::is_method_declaration(decl)
                    || decl.kind() == Kind::MethodSignature)
                    && let Some(ret_type) = decl.type_node()
                    && let Some(ftr) = context.foreign_type_resolver
                    && let Some(module_type) = ftr.resolve_type(ret_type)
                {
                    let mut module_ctx = context.clone();
                    if get_source_file(module_type) != get_source_file(node)
                        && let Some(om) = &fn_ref.best_guess_owning_module
                    {
                        module_ctx.absolute_module_name = Some(om.specifier.clone());
                        module_ctx
                            .resolution_context
                            .clone_from(&om.resolution_context);
                        module_ctx.is_ambient = false;
                    }
                    return self.visit_type(module_type, &module_ctx);
                }
            }
        }

        if let Some(decl) = self.host.get_declaration_of_identifier(type_name)
            && self.host.is_class(decl.node)
        {
            let decl_ctx = context.with_declaration(type_name, &decl);
            return ResolvedValue::Reference(self.get_reference(decl.node, &decl_ctx));
        }

        ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_type(node)))
    }
}

#[derive(Debug, Clone)]
enum PropertyKey {
    String(String),
    Number(f64),
}

impl PropertyKey {
    fn as_string(&self) -> String {
        match self {
            Self::String(s) => s.clone(),
            Self::Number(n) => js_number_to_string(*n),
        }
    }

    fn into_resolved_value(self) -> ResolvedValue {
        match self {
            Self::String(s) => ResolvedValue::String(s),
            Self::Number(n) => ResolvedValue::Number(n),
        }
    }
}

fn right_most_entity_name(mut node: P<Node>) -> P<Node> {
    while tsrs_ast::is_qualified_name(node) {
        node = node.as_qualified_name().right();
    }
    node
}

fn is_function_or_method_reference(ref_: &Reference) -> bool {
    let n = ref_.node;
    tsrs_ast::is_function_declaration(n)
        || tsrs_ast::is_method_declaration(n)
        || tsrs_ast::is_function_expression(n)
        || tsrs_ast::is_arrow_function(n)
}

fn unwrap_enum(value: &ResolvedValue) -> &ResolvedValue {
    match value {
        ResolvedValue::Enum(ev) => ev.resolved.as_ref(),
        other => other,
    }
}

fn literal_value(
    value: ResolvedValue,
    reject: impl FnOnce(ResolvedValue) -> ResolvedValue,
) -> ResolvedValue {
    let unwrapped = match value {
        ResolvedValue::Enum(ev) => *ev.resolved,
        other => other,
    };
    match unwrapped {
        ResolvedValue::Dynamic(_)
        | ResolvedValue::Null
        | ResolvedValue::Undefined
        | ResolvedValue::String(_)
        | ResolvedValue::Number(_)
        | ResolvedValue::Boolean(_) => unwrapped,
        other => reject(other),
    }
}

fn is_variable_declaration_declared(node: P<Node>) -> bool {
    if is_from_dts_file(node) || node.flags().intersects(NodeFlags::Ambient) {
        return true;
    }
    let Some(decl_list) = node
        .parent()
        .filter(|&p| tsrs_ast::is_variable_declaration_list(p))
    else {
        return false;
    };
    let Some(var_stmt) = decl_list
        .parent()
        .filter(|&p| tsrs_ast::is_variable_statement(p))
    else {
        return false;
    };
    tsrs_ast::has_syntactic_modifier(var_stmt, ModifierFlags::Ambient)
}

fn owning_module(
    context: &EvalContext<'_>,
    override_module: Option<&OwningModule>,
) -> Option<OwningModule> {
    let specifier = match override_module {
        Some(om) => Some(om.specifier.as_str()),
        None => context.absolute_module_name.as_deref(),
    }?;
    Some(OwningModule::new(
        specifier,
        context.resolution_context.clone(),
    ))
}

fn parse_numeric_literal(raw: &str) -> Option<f64> {
    let clean: String;
    let s = if raw.contains('_') {
        clean = raw.replace('_', "");
        clean.as_str()
    } else {
        raw
    };
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u128::from_str_radix(hex, 16).ok().map(|v| v as f64)
    } else if let Some(bin) = s.strip_prefix("0b").or_else(|| s.strip_prefix("0B")) {
        u128::from_str_radix(bin, 2).ok().map(|v| v as f64)
    } else if let Some(oct) = s.strip_prefix("0o").or_else(|| s.strip_prefix("0O")) {
        u128::from_str_radix(oct, 8).ok().map(|v| v as f64)
    } else {
        s.parse::<f64>().ok()
    }
}

fn js_to_number(val: &ResolvedValue) -> f64 {
    match val {
        ResolvedValue::Number(n) => *n,
        ResolvedValue::Boolean(true) => 1.0,
        ResolvedValue::Boolean(false) | ResolvedValue::Null => 0.0,
        ResolvedValue::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                0.0
            } else {
                parse_numeric_literal(trimmed).unwrap_or(f64::NAN)
            }
        }
        ResolvedValue::Enum(ev) => js_to_number(&ev.resolved),
        _ => f64::NAN,
    }
}

/// ECMAScript `ToUint32` conversion (`n` modulo 2^32).
fn js_to_uint32(n: f64) -> u32 {
    if !n.is_finite() || n == 0.0 {
        return 0;
    }
    let int = n.trunc().rem_euclid(4_294_967_296.0);
    int as u32
}

/// ECMAScript `ToInt32` conversion.
fn js_to_int32(n: f64) -> i32 {
    js_to_uint32(n) as i32
}

fn js_strict_eq(a: &ResolvedValue, b: &ResolvedValue) -> bool {
    match (a, b) {
        (ResolvedValue::Number(x), ResolvedValue::Number(y)) => x == y,
        (ResolvedValue::String(x), ResolvedValue::String(y)) => x == y,
        (ResolvedValue::Boolean(x), ResolvedValue::Boolean(y)) => x == y,
        (ResolvedValue::Null, ResolvedValue::Null)
        | (ResolvedValue::Undefined, ResolvedValue::Undefined) => true,
        _ => false,
    }
}

fn js_abstract_eq(a: &ResolvedValue, b: &ResolvedValue) -> bool {
    match (a, b) {
        (ResolvedValue::Number(_), ResolvedValue::Number(_))
        | (ResolvedValue::String(_), ResolvedValue::String(_))
        | (ResolvedValue::Boolean(_), ResolvedValue::Boolean(_))
        | (ResolvedValue::Null, ResolvedValue::Null)
        | (ResolvedValue::Undefined, ResolvedValue::Undefined) => js_strict_eq(a, b),
        (ResolvedValue::Null, ResolvedValue::Undefined)
        | (ResolvedValue::Undefined, ResolvedValue::Null) => true,
        (ResolvedValue::Number(n), ResolvedValue::String(_)) => *n == js_to_number(b),
        (ResolvedValue::String(_), ResolvedValue::Number(n)) => js_to_number(a) == *n,
        (ResolvedValue::Boolean(_), _) => {
            js_abstract_eq(&ResolvedValue::Number(js_to_number(a)), b)
        }
        (_, ResolvedValue::Boolean(_)) => {
            js_abstract_eq(a, &ResolvedValue::Number(js_to_number(b)))
        }
        _ => false,
    }
}

fn evaluate_binary_op(op: Kind, lhs: ResolvedValue, rhs: ResolvedValue) -> ResolvedValue {
    match op {
        Kind::AmpersandAmpersandToken => {
            if lhs.is_truthy() {
                rhs
            } else {
                lhs
            }
        }
        Kind::BarBarToken => {
            if lhs.is_truthy() {
                lhs
            } else {
                rhs
            }
        }
        Kind::QuestionQuestionToken => {
            if lhs.is_null_or_undefined() {
                rhs
            } else {
                lhs
            }
        }
        Kind::PlusToken => {
            if matches!(lhs, ResolvedValue::String(_)) || matches!(rhs, ResolvedValue::String(_)) {
                let ls = js_primitive_to_string(&lhs).unwrap_or_default();
                let rs = js_primitive_to_string(&rhs).unwrap_or_default();
                ResolvedValue::String(format!("{ls}{rs}"))
            } else {
                ResolvedValue::Number(js_to_number(&lhs) + js_to_number(&rhs))
            }
        }
        Kind::MinusToken => ResolvedValue::Number(js_to_number(&lhs) - js_to_number(&rhs)),
        Kind::AsteriskToken => ResolvedValue::Number(js_to_number(&lhs) * js_to_number(&rhs)),
        Kind::SlashToken => ResolvedValue::Number(js_to_number(&lhs) / js_to_number(&rhs)),
        Kind::PercentToken => ResolvedValue::Number(js_to_number(&lhs) % js_to_number(&rhs)),
        Kind::AsteriskAsteriskToken => {
            ResolvedValue::Number(js_to_number(&lhs).powf(js_to_number(&rhs)))
        }
        Kind::AmpersandToken => {
            let res = js_to_int32(js_to_number(&lhs)) & js_to_int32(js_to_number(&rhs));
            ResolvedValue::Number(f64::from(res))
        }
        Kind::BarToken => {
            let res = js_to_int32(js_to_number(&lhs)) | js_to_int32(js_to_number(&rhs));
            ResolvedValue::Number(f64::from(res))
        }
        Kind::CaretToken => {
            let res = js_to_int32(js_to_number(&lhs)) ^ js_to_int32(js_to_number(&rhs));
            ResolvedValue::Number(f64::from(res))
        }
        Kind::LessThanLessThanToken => {
            let l = js_to_int32(js_to_number(&lhs));
            let r = js_to_uint32(js_to_number(&rhs)) & 0x1f;
            ResolvedValue::Number(f64::from(l.wrapping_shl(r)))
        }
        Kind::GreaterThanGreaterThanToken => {
            let l = js_to_int32(js_to_number(&lhs));
            let r = js_to_uint32(js_to_number(&rhs)) & 0x1f;
            ResolvedValue::Number(f64::from(l.wrapping_shr(r)))
        }
        Kind::GreaterThanGreaterThanGreaterThanToken => {
            let l = js_to_uint32(js_to_number(&lhs));
            let r = js_to_uint32(js_to_number(&rhs)) & 0x1f;
            ResolvedValue::Number(f64::from(l.wrapping_shr(r)))
        }
        Kind::LessThanToken => match (&lhs, &rhs) {
            (ResolvedValue::String(a), ResolvedValue::String(b)) => ResolvedValue::Boolean(a < b),
            _ => ResolvedValue::Boolean(js_to_number(&lhs) < js_to_number(&rhs)),
        },
        Kind::LessThanEqualsToken => match (&lhs, &rhs) {
            (ResolvedValue::String(a), ResolvedValue::String(b)) => ResolvedValue::Boolean(a <= b),
            _ => ResolvedValue::Boolean(js_to_number(&lhs) <= js_to_number(&rhs)),
        },
        Kind::GreaterThanToken => match (&lhs, &rhs) {
            (ResolvedValue::String(a), ResolvedValue::String(b)) => ResolvedValue::Boolean(a > b),
            _ => ResolvedValue::Boolean(js_to_number(&lhs) > js_to_number(&rhs)),
        },
        Kind::GreaterThanEqualsToken => match (&lhs, &rhs) {
            (ResolvedValue::String(a), ResolvedValue::String(b)) => ResolvedValue::Boolean(a >= b),
            _ => ResolvedValue::Boolean(js_to_number(&lhs) >= js_to_number(&rhs)),
        },
        Kind::EqualsEqualsEqualsToken => ResolvedValue::Boolean(js_strict_eq(&lhs, &rhs)),
        Kind::ExclamationEqualsEqualsToken => ResolvedValue::Boolean(!js_strict_eq(&lhs, &rhs)),
        Kind::EqualsEqualsToken => ResolvedValue::Boolean(js_abstract_eq(&lhs, &rhs)),
        Kind::ExclamationEqualsToken => ResolvedValue::Boolean(!js_abstract_eq(&lhs, &rhs)),
        _ => unreachable!(),
    }
}
