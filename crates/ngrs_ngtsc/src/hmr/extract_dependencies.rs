//! Extracts file-level local and namespace HMR dependencies from compiled Output ASTs and
//! wrapped TypeScript AST nodes.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/hmr/src/extract_dependencies.ts`.

use indexmap::IndexSet;
use ngrs_compiler::output::output_ast::{
    Expression, LiteralMapEntry, LiteralMapExpr, LiteralMapPropertyAssignment, LiteralValue,
    Statement, WrappedNode, literal, variable,
};
use ngrs_compiler::render3::r3_hmr_dependencies::{
    HmrCompiledOutput, HmrDependencies, HmrFactoryOutput, HmrReadItem, HmrReadResolver,
    PotentialTopLevelReadsVisitor, WrappedNodeReadsExtractor, extract_hmr_dependencies_from_output,
};
use ngrs_compiler::render3::util::R3CompiledExpression;
use ngrs_compiler::render3::view::api::R3ComponentDeferMetadata;
use tsrs_ast::{
    Kind, ModifierFlags, Node, SourceFile, get_source_file_of_node, has_syntactic_modifier,
    is_class_declaration, is_enum_declaration, is_function_declaration, is_identifier,
    is_import_declaration, is_namespace_import, is_parenthesized_expression,
    is_property_access_expression, is_source_file, is_variable_statement,
};
use tsrs_core::P;

use crate::partial_evaluator::{PartialEvaluator, ResolvedValue};
use crate::reflection::{DeclarationNode, ReflectionHost};

/// Determines the file-level dependencies that the HMR initializer needs to capture and forward
/// to the update callback.
///
/// Mirrors `extractHmrDependencies` in
/// `@angular/compiler-cli/src/ngtsc/hmr/src/extract_dependencies.ts`.
pub fn extract_hmr_dependencies<H: ReflectionHost + ?Sized>(
    node: DeclarationNode,
    definition: &R3CompiledExpression,
    factory: &HmrFactoryOutput,
    defer_block_metadata: &R3ComponentDeferMetadata,
    class_metadata: Option<&Statement>,
    debug_info: Option<&Statement>,
    reflection: &H,
    evaluator: &PartialEvaluator<'_, H>,
) -> Option<HmrDependencies> {
    let class_name = if is_class_declaration(node) {
        node.name().filter(|&n| is_identifier(n)).map(|n| n.text())
    } else {
        None
    };

    let source_file = get_source_file_of_node(node)?;
    let top_level_names = get_top_level_declaration_names(source_file);

    let output = HmrCompiledOutput {
        definition: definition.clone(),
        factory: factory.clone(),
        defer_block_metadata: defer_block_metadata.clone(),
        class_metadata: class_metadata.cloned(),
        debug_info: debug_info.cloned(),
    };

    let mut visitor = PotentialTopLevelReadsVisitor::with_extractor(
        TypeScriptWrappedNodeReadsExtractor,
    );
    let resolver = TypeScriptHmrReadResolver {
        reflection,
        evaluator,
    };

    extract_hmr_dependencies_from_output(
        class_name,
        &output,
        &mut visitor,
        &top_level_names,
        &resolver,
    )
}

/// [`WrappedNodeReadsExtractor`] inspecting wrapped `tsrs_ast::Node` subtrees (`P<Node>`) inside
/// [`ngrs_compiler::output::output_ast::WrappedNodeExpr`]s for top-level identifier reads.
///
/// Mirrors `TypeScriptPotentialTopLevelReadsVisitor` in
/// `@angular/compiler-cli/src/ngtsc/hmr/src/extract_dependencies.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TypeScriptWrappedNodeReadsExtractor;

impl WrappedNodeReadsExtractor<P<Node>> for TypeScriptWrappedNodeReadsExtractor {
    fn add_wrapped_node_reads(
        &mut self,
        node: &WrappedNode,
        all_reads: &mut Vec<HmrReadItem<P<Node>>>,
    ) {
        if let Some(ts_node) = unwrap_ts_node_from_wrapped(node) {
            if is_identifier(ts_node) {
                all_reads.push(HmrReadItem::Wrapped(ts_node));
            } else {
                add_all_top_level_identifiers(ts_node, all_reads);
            }
        }
    }
}

/// Extracts a `tsrs_ast::P<Node>` from an Output AST [`WrappedNode`] (accounting for `Arc` `Any`
/// method resolution in `WrappedNode::downcast_ref`).
pub fn unwrap_ts_node_from_wrapped(wrapped: &WrappedNode) -> Option<P<Node>> {
    if let Some(&node) = wrapped.downcast_ref::<P<Node>>() {
        return Some(node);
    }
    let dbg = format!("{wrapped:?}");
    parse_p_node_debug(dbg.trim())
}

fn parse_p_node_debug(s: &str) -> Option<P<Node>> {
    if let Some(hex) = s.strip_prefix("P(#0x").and_then(|r| r.strip_suffix(')')) {
        let handle = u64::from_str_radix(hex, 16).ok()?;
        if handle == 0 {
            return None;
        }
        // SAFETY: `P(#0x...)` was formatted by `Debug` from a live arena `P<Node>` stored inside `wrapped`.
        return Some(unsafe { P::<Node>::unpack(handle) });
    }
    if let Some(hex) = s.strip_prefix("P(0x").and_then(|r| r.strip_suffix(')')) {
        let bits = usize::from_str_radix(hex, 16).ok()?;
        if bits == 0 {
            return None;
        }
        // SAFETY: `P(0x...)` was formatted by `Debug` from a live arena `P<Node>` stored inside `wrapped`.
        return Some(unsafe { P::<Node>::from_bits(bits) });
    }
    None
}

fn add_all_top_level_identifiers(node: P<Node>, all_reads: &mut Vec<HmrReadItem<P<Node>>>) {
    if is_identifier(node) && is_top_level_identifier_reference(node) {
        all_reads.push(HmrReadItem::Wrapped(node));
    } else {
        node.for_each_child(&mut |child| {
            add_all_top_level_identifiers(child, all_reads);
            false
        });
    }
}

/// Determines if `identifier` is a top-level variable read rather than a nested property/member
/// name (e.g. `foo` in `console.log(foo)` vs `foo` in `{ foo: 123 }` or `bar.foo`).
///
/// Mirrors `isTopLevelIdentifierReference` in
/// `@angular/compiler-cli/src/ngtsc/hmr/src/extract_dependencies.ts`.
pub fn is_top_level_identifier_reference(identifier: P<Node>) -> bool {
    let mut node = identifier;
    let Some(mut parent) = node.parent() else {
        return false;
    };

    if is_parenthesized_expression(parent)
        && parent.as_parenthesized_expression().expression() == node
    {
        while is_parenthesized_expression(parent) {
            node = parent;
            let Some(next_parent) = parent.parent() else {
                return false;
            };
            parent = next_parent;
        }
    }

    if is_source_file(parent) {
        return true;
    }

    match parent.kind() {
        Kind::CallExpression => {
            let call = parent.as_call_expression();
            call.expression() == node || call.arguments().nodes().contains(&node)
        }
        Kind::NewExpression => parent.as_new_expression().expression() == node,
        Kind::ExpressionStatement => parent.as_expression_statement().expression() == node,
        Kind::PropertyAccessExpression => {
            parent.as_property_access_expression().expression() == node
        }
        Kind::ComputedPropertyName => parent.as_computed_property_name().expression() == node,
        Kind::TemplateSpan => parent.as_template_span().expression() == node,
        Kind::SpreadAssignment => parent.as_spread_assignment().expression() == node,
        Kind::SpreadElement => parent.as_spread_element().expression() == node,
        Kind::AwaitExpression => parent.as_await_expression().expression() == node,
        Kind::NonNullExpression => parent.as_non_null_expression().expression() == node,
        Kind::IfStatement => parent.as_if_statement().expression() == node,
        Kind::DoStatement => parent.as_do_statement().expression() == node,
        Kind::WhileStatement => parent.as_while_statement().expression() == node,
        Kind::SwitchStatement => parent.as_switch_statement().expression() == node,
        Kind::CaseClause => parent.expression() == Some(node),
        Kind::ThrowStatement => parent.as_throw_statement().expression() == node,
        Kind::ExpressionWithTypeArguments => {
            parent.as_expression_with_type_arguments().expression() == node
        }

        Kind::ArrayLiteralExpression => parent
            .as_array_literal_expression()
            .elements()
            .nodes()
            .contains(&node),

        Kind::PropertyAssignment => parent.as_property_assignment().initializer() == node,
        Kind::Parameter => parent.as_parameter_declaration().initializer() == Some(node),
        Kind::BindingElement => parent.as_binding_element().initializer() == Some(node),
        Kind::PropertyDeclaration => parent.as_property_declaration().initializer() == Some(node),
        Kind::EnumMember => parent.as_enum_member().initializer() == Some(node),

        Kind::VariableDeclaration => {
            let vd = parent.as_variable_declaration();
            vd.name() == node || vd.initializer() == Some(node)
        }

        Kind::ClassDeclaration => parent.as_class_declaration().name() == Some(node),
        Kind::FunctionDeclaration => parent.as_function_declaration().name() == Some(node),
        Kind::ShorthandPropertyAssignment => {
            parent.as_shorthand_property_assignment().name() == node
        }

        Kind::ElementAccessExpression => {
            let ea = parent.as_element_access_expression();
            ea.expression() == node || ea.argument_expression() == node
        }

        Kind::BinaryExpression => {
            let bin = parent.as_binary_expression();
            bin.left == node || bin.right.get() == node
        }

        Kind::ForInStatement | Kind::ForOfStatement => {
            let fi = parent.as_for_in_or_of_statement();
            fi.expression == node || fi.initializer == node
        }

        Kind::ForStatement => {
            let fs = parent.as_for_statement();
            fs.condition == Some(node)
                || fs.initializer == Some(node)
                || fs.incrementor == Some(node)
        }

        Kind::ArrowFunction => parent.as_arrow_function().body() == Some(node),

        Kind::ImportSpecifier => {
            let spec = parent.as_import_specifier();
            spec.property_name().unwrap_or_else(|| spec.name()) == node
        }

        Kind::ExportSpecifier => {
            let spec = parent.as_export_specifier();
            spec.property_name().unwrap_or_else(|| spec.name()) == node
        }

        Kind::ConditionalExpression => {
            let cond = parent.as_conditional_expression();
            cond.condition == node || cond.when_true == node || cond.when_false == node
        }

        _ => false,
    }
}

/// Collects the names of all runtime top-level declarations in `source_file` (value imports,
/// classes, functions, enums, and destructured variables), excluding type-only imports,
/// interfaces, and type aliases.
///
/// Mirrors `getTopLevelDeclarationNames` in
/// `@angular/compiler-cli/src/ngtsc/hmr/src/extract_dependencies.ts`.
pub fn get_top_level_declaration_names(source_file: P<SourceFile>) -> IndexSet<String> {
    let mut results = IndexSet::new();

    for &stmt in source_file.statements().nodes() {
        if is_class_declaration(stmt)
            || is_function_declaration(stmt)
            || is_enum_declaration(stmt)
        {
            if let Some(name) = stmt.name().filter(|&n| is_identifier(n)) {
                results.insert(name.text().to_owned());
            }
            continue;
        }

        if is_variable_statement(stmt) {
            let decl_list = stmt.as_variable_statement().declaration_list();
            for &decl in decl_list.as_variable_declaration_list().declarations().nodes() {
                if let Some(name) = decl.name() {
                    track_binding_name(name, &mut results);
                }
            }
            continue;
        }

        if is_import_declaration(stmt)
            && let Some(clause_node) = stmt.as_import_declaration().import_clause
        {
            let clause = clause_node.as_import_clause();
            if clause.phase_modifier.get() == Kind::TypeKeyword {
                continue;
            }

            if let Some(default_name) = clause.name().filter(|&n| is_identifier(n)) {
                results.insert(default_name.text().to_owned());
            }

            if let Some(named_bindings) = clause.named_bindings {
                if is_namespace_import(named_bindings) {
                    if let Some(ns_name) = named_bindings.name().filter(|&n| is_identifier(n)) {
                        results.insert(ns_name.text().to_owned());
                    }
                } else if named_bindings.kind() == Kind::NamedImports {
                    for &el in named_bindings.as_named_imports().elements.nodes() {
                        let spec = el.as_import_specifier();
                        if !spec.is_type_only {
                            results.insert(spec.name().text().to_owned());
                        }
                    }
                }
            }
        }
    }

    results
}

fn track_binding_name(node: P<Node>, results: &mut IndexSet<String>) {
    match node.kind() {
        Kind::Identifier => {
            results.insert(node.text().to_owned());
        }
        Kind::ObjectBindingPattern | Kind::ArrayBindingPattern => {
            for &el in node.as_binding_pattern().elements.nodes() {
                if el.kind() != Kind::OmittedExpression
                    && let Some(inner_name) = el.name()
                {
                    track_binding_name(inner_name, results);
                }
            }
        }
        _ => {}
    }
}

struct TypeScriptHmrReadResolver<'a, H: ReflectionHost + ?Sized> {
    reflection: &'a H,
    evaluator: &'a PartialEvaluator<'a, H>,
}

impl<H: ReflectionHost + ?Sized> HmrReadResolver<P<Node>> for TypeScriptHmrReadResolver<'_, H> {
    fn get_name(&self, read: &HmrReadItem<P<Node>>) -> String {
        match read {
            HmrReadItem::ReadVar(rv) => rv.name.clone(),
            HmrReadItem::Wrapped(id) => id.text().to_owned(),
        }
    }

    fn get_runtime_representation(&self, read: &HmrReadItem<P<Node>>) -> Option<Expression> {
        match read {
            HmrReadItem::ReadVar(rv) => Some(variable(&rv.name)),
            HmrReadItem::Wrapped(id) => {
                get_ts_identifier_runtime_representation(*id, self.reflection, self.evaluator)
            }
        }
    }
}

fn get_ts_identifier_runtime_representation<H: ReflectionHost + ?Sized>(
    node: P<Node>,
    reflection: &H,
    evaluator: &PartialEvaluator<'_, H>,
) -> Option<Expression> {
    // Const enums cannot be passed by reference at runtime because TypeScript erases them.
    // Inline an object literal map containing all resolved enum member values instead.
    if is_const_enum_reference(node, reflection) {
        let evaluated = evaluator.evaluate(node);
        if let ResolvedValue::Map(entries) = evaluated {
            let mut members = Vec::with_capacity(entries.len());
            for (name, value) in entries {
                let ResolvedValue::Enum(enum_val) = value else {
                    return None;
                };
                let lit_expr = match &*enum_val.resolved {
                    ResolvedValue::Null => literal(LiteralValue::Null),
                    ResolvedValue::Undefined => literal(LiteralValue::Undefined),
                    ResolvedValue::String(s) => literal(s.clone()),
                    ResolvedValue::Boolean(b) => literal(*b),
                    ResolvedValue::Number(n) => literal(*n),
                    _ => return None,
                };
                members.push(LiteralMapEntry::Property(
                    LiteralMapPropertyAssignment::new(name, lit_expr, false),
                ));
            }
            return Some(Expression::LiteralMap(LiteralMapExpr::new(
                members, None, None,
            )));
        }
        return None;
    }

    Some(variable(node.text()))
}

fn is_const_enum_reference<H: ReflectionHost + ?Sized>(node: P<Node>, reflection: &H) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if !is_property_access_expression(parent) {
        return false;
    }
    let pa = parent.as_property_access_expression();
    if pa.expression() != node || !is_identifier(pa.name()) {
        return false;
    }

    let Some(declaration) = reflection.get_declaration_of_identifier(node) else {
        return false;
    };
    is_enum_declaration(declaration.node)
        && has_syntactic_modifier(declaration.node, ModifierFlags::Const)
}
