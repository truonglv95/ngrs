//! Angular JIT transforms (`downlevel_decorators_transform`, `initializer_api_jit_transform`,
//! and `angular_jit_application_transform`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/transform/jit/src/`.

use std::cell::RefCell;
use std::rc::Rc;

use indexmap::IndexMap;
use tsrs_ast::{
    Kind, Node, NodeFactory, NodeFlags, NodeVisitorHooks, SourceFile, SymbolFlags, TokenFlags,
    is_call_expression, is_class_declaration, is_identifier, is_literal_type_node,
    is_no_substitution_template_literal, is_object_literal_expression, is_property_declaration,
    is_qualified_name, is_string_literal, new_node_visitor,
};
use tsrs_compiler::{Context as CheckerContext, Program};
use tsrs_core::{P, TextRange};
use tsrs_printer::EmitContext;

use crate::diagnostics::{NgDiagnostic, NgDiagnosticCategory};
use crate::imports::{
    ImportRequest, ImportedSymbolsTracker, ReferencedAliasDeclarations,
    is_alias_import_declaration,
};
use crate::reflection::{Decorator, ReflectionHost, reflect_class_member};
use crate::translator::{
    ImportManager, create_ts_transform_for_import_manager, default_translator_emit_context,
    preserve_reused_import_declaration,
};
use crate::util::typescript::{get_source_file, is_value_declaration, node_start_and_width};
use crate::validation::rules::initializer_api::{
    INPUT_INITIALIZER_FN, MODEL_INITIALIZER_FN, OUTPUT_INITIALIZER_FNS, QUERY_INITIALIZER_FNS,
    try_parse_initializer_api,
};

const DECORATOR_INVOCATION_JSDOC_TYPE: &str =
    "!Array<{type: !Function, args: (undefined|!Array<?>)}>";

fn is_angular_decorator(decorator: &Decorator, is_core: bool) -> bool {
    is_core
        || decorator
            .import
            .as_ref()
            .is_some_and(|imp| imp.from == "@angular/core")
}

fn is_specific_angular_decorator(decorator: &Decorator, name: &str, is_core: bool) -> bool {
    if is_core {
        decorator.name == name
    } else {
        decorator
            .import
            .as_ref()
            .is_some_and(|imp| imp.from == "@angular/core" && imp.name == name)
    }
}

fn make_jit_error_diagnostic(node: P<Node>, message: impl Into<String>) -> NgDiagnostic {
    let file = get_source_file(node);
    let (start, length) = match node_start_and_width(node, file) {
        Some((s, w)) => (Some(s), Some(w)),
        None => (None, None),
    };
    NgDiagnostic {
        category: NgDiagnosticCategory::Error,
        code: 0,
        file,
        file_name: file.map(|sf| sf.file_name().to_owned()),
        start,
        length,
        message_text: message.into().into(),
        related_information: Vec::new(),
        source: "ngtsc",
        reports_unnecessary: false,
        reports_deprecated: false,
    }
}

fn extract_metadata_from_single_decorator(
    factory: &NodeFactory,
    decorator: P<Node>,
    diagnostics: &mut Vec<NgDiagnostic>,
) -> P<Node> {
    let mut props = Vec::with_capacity(2);
    let expr = if tsrs_ast::is_decorator(decorator) {
        decorator.as_decorator().expression()
    } else {
        decorator
    };

    match expr.kind() {
        Kind::Identifier | Kind::PropertyAccessExpression => {
            props.push(factory.new_property_assignment(
                None,
                factory.new_identifier("type"),
                None,
                None,
                expr,
            ));
        }
        Kind::CallExpression => {
            let call = expr.as_call_expression();
            props.push(factory.new_property_assignment(
                None,
                factory.new_identifier("type"),
                None,
                None,
                call.expression(),
            ));
            let args = call.arguments().nodes();
            if !args.is_empty() {
                let arg_vec = args.to_vec();
                if let Some(last) = arg_vec.last() {
                    last.mark_trailing_comma();
                }
                let args_list = factory.new_node_list(arg_vec);
                args_list.loc.set(TextRange::new(0, u32::MAX / 4));
                let args_arr = factory.new_array_literal_expression(args_list, false);
                props.push(factory.new_property_assignment(
                    None,
                    factory.new_identifier("args"),
                    None,
                    None,
                    args_arr,
                ));
            }
        }
        _ => {
            diagnostics.push(make_jit_error_diagnostic(
                decorator,
                format!(
                    "{:?} not implemented in gathering decorator metadata.",
                    decorator.kind()
                ),
            ));
        }
    }

    factory.new_object_literal_expression(factory.new_node_list(props), false)
}

struct ParameterDecorationInfo {
    type_node: Option<P<Node>>,
    decorators: Vec<P<Node>>,
}

fn type_reference_to_expression(
    factory: &NodeFactory,
    entity_name_to_expr: &mut dyn FnMut(P<Node>) -> Option<P<Node>>,
    node: P<Node>,
) -> Option<P<Node>> {
    let kind = if is_literal_type_node(node) {
        node.as_literal_type_node().literal().kind()
    } else {
        node.kind()
    };

    match kind {
        Kind::FunctionType | Kind::ConstructorType => Some(factory.new_identifier("Function")),
        Kind::ArrayType | Kind::TupleType => Some(factory.new_identifier("Array")),
        Kind::TypePredicate | Kind::TrueKeyword | Kind::FalseKeyword | Kind::BooleanKeyword => {
            Some(factory.new_identifier("Boolean"))
        }
        Kind::StringLiteral | Kind::StringKeyword => Some(factory.new_identifier("String")),
        Kind::ObjectKeyword => Some(factory.new_identifier("Object")),
        Kind::NumberKeyword | Kind::NumericLiteral => Some(factory.new_identifier("Number")),
        Kind::TypeReference => {
            let type_name = node.as_type_reference_node().type_name();
            entity_name_to_expr(type_name)
        }
        Kind::UnionType => {
            let child_types: Vec<P<Node>> = node
                .as_union_type_node()
                .types()
                .nodes()
                .iter()
                .copied()
                .filter(|&t| {
                    !(is_literal_type_node(t)
                        && t.as_literal_type_node().literal().kind() == Kind::NullKeyword)
                })
                .collect();
            if child_types.len() == 1 {
                type_reference_to_expression(factory, entity_name_to_expr, child_types[0])
            } else {
                None
            }
        }
        _ => None,
    }
}

fn entity_name_to_expression(
    factory: &NodeFactory,
    ctx: P<EmitContext>,
    program: Option<&'static Program>,
    host: &dyn ReflectionHost,
    referenced_aliases: &mut ReferencedAliasDeclarations,
    name: P<Node>,
) -> Option<P<Node>> {
    if let Some(prog) = program {
        let (is_runtime_val, first_decl) = {
            let mut ch = prog.get_type_checker(&CheckerContext::default());
            let sym = ch.get_symbol_at_location_exported(name)?;
            if ch.is_unknown_symbol(sym) {
                return None;
            }
            let resolved_sym = if sym.flags().intersects(SymbolFlags::Alias) {
                ch.get_aliased_symbol(sym)
            } else {
                sym
            };
            let is_val = ch.is_unknown_symbol(resolved_sym)
                || resolved_sym
                    .flags()
                    .intersects(SymbolFlags::Value & SymbolFlags::ConstEnumExcludes);
            let decl = sym.declarations().first().copied();
            (is_val, decl)
        };

        if !is_runtime_val {
            return None;
        }
        let decl = first_decl?;

        if is_qualified_name(name) {
            let qn = name.as_qualified_name();
            let container_expr = entity_name_to_expression(
                factory,
                ctx,
                program,
                host,
                referenced_aliases,
                qn.left(),
            )?;
            return Some(factory.new_property_access_expression(
                container_expr,
                None,
                qn.right(),
                NodeFlags::None,
            ));
        }

        if is_alias_import_declaration(decl) {
            referenced_aliases.add(decl);
            if let Some(decl_name) = decl.name() {
                let ident = factory.new_identifier(decl_name.text());
                ctx.set_original_ex(ident, decl_name, true);
                return Some(ident);
            }
        }

        let ident = factory.new_identifier(name.text());
        ctx.set_original_ex(ident, name, true);
        return Some(ident);
    }

    if is_qualified_name(name) {
        let qn = name.as_qualified_name();
        let right_decl = host.get_declaration_of_identifier(qn.right())?;
        if right_decl.node.kind() == Kind::EnumDeclaration
            && tsrs_ast::has_syntactic_modifier(right_decl.node, tsrs_ast::ModifierFlags::Const)
        {
            return None;
        }
        if !is_value_declaration(right_decl.node)
            && right_decl.node.kind() != Kind::SourceFile
            && !is_alias_import_declaration(right_decl.node)
        {
            return None;
        }
        let container_expr =
            entity_name_to_expression(factory, ctx, None, host, referenced_aliases, qn.left())?;
        return Some(factory.new_property_access_expression(
            container_expr,
            None,
            qn.right(),
            NodeFlags::None,
        ));
    }

    if !is_identifier(name) {
        return None;
    }

    let decl = host.get_declaration_of_identifier(name)?;
    // Const enums have no runtime value object.
    if decl.node.kind() == Kind::EnumDeclaration
        && tsrs_ast::has_syntactic_modifier(decl.node, tsrs_ast::ModifierFlags::Const)
    {
        return None;
    }
    if !is_value_declaration(decl.node)
        && decl.node.kind() != Kind::SourceFile
        && !is_alias_import_declaration(decl.node)
    {
        return None;
    }

    let mut alias_name_node: Option<P<Node>> = None;
    if let Some(imp) = host.get_import_of_identifier(name)
        && let Some(clause) = imp.node.as_import_declaration().import_clause()
    {
        if let Some(ns_bindings) = clause.as_import_clause().named_bindings() {
            if tsrs_ast::is_namespace_import(ns_bindings) {
                referenced_aliases.add(ns_bindings);
                alias_name_node = ns_bindings.name();
            } else if tsrs_ast::is_named_imports(ns_bindings) {
                for &spec in ns_bindings.as_named_imports().elements().nodes() {
                    if spec.name().is_some_and(|n| n.text() == name.text()) {
                        referenced_aliases.add(spec);
                        alias_name_node = spec.name();
                    }
                }
            }
        } else if clause.name().is_some() {
            referenced_aliases.add(clause);
            alias_name_node = clause.name();
        }
    }

    let orig_target = alias_name_node.unwrap_or(name);
    let ident = factory.new_identifier(orig_target.text());
    ctx.set_original_ex(ident, orig_target, true);
    Some(ident)
}

fn create_ctor_parameters_class_property(
    factory: &NodeFactory,
    ctx: P<EmitContext>,
    diagnostics: &mut Vec<NgDiagnostic>,
    entity_name_to_expr: &mut dyn FnMut(P<Node>) -> Option<P<Node>>,
    ctor_parameters: &[ParameterDecorationInfo],
    is_closure_compiler_enabled: bool,
) -> P<Node> {
    let mut params = Vec::with_capacity(ctor_parameters.len());

    for ctor_param in ctor_parameters {
        if ctor_param.type_node.is_none() && ctor_param.decorators.is_empty() {
            params.push(factory.new_token(Kind::NullKeyword));
            continue;
        }

        let param_type = ctor_param
            .type_node
            .and_then(|tn| type_reference_to_expression(factory, entity_name_to_expr, tn))
            .unwrap_or_else(|| factory.new_identifier("undefined"));

        let mut members = vec![factory.new_property_assignment(
            None,
            factory.new_identifier("type"),
            None,
            None,
            param_type,
        )];

        if !ctor_param.decorators.is_empty() {
            let decos: Vec<P<Node>> = ctor_param
                .decorators
                .iter()
                .map(|&deco| extract_metadata_from_single_decorator(factory, deco, diagnostics))
                .collect();
            members.push(factory.new_property_assignment(
                None,
                factory.new_identifier("decorators"),
                None,
                None,
                factory.new_array_literal_expression(factory.new_node_list(decos), false),
            ));
        }

        params.push(factory.new_object_literal_expression(factory.new_node_list(members), false));
    }

    let initializer = factory.new_arrow_function(
        None,
        None,
        Some(factory.new_node_list(Vec::new())),
        None,
        None,
        Some(factory.new_token(Kind::EqualsGreaterThanToken)),
        Some(factory.new_array_literal_expression(factory.new_node_list(params), true)),
    );
    let ctor_prop = factory.new_property_declaration(
        Some(factory.new_modifier_list(vec![factory.new_modifier(Kind::StaticKeyword)])),
        factory.new_identifier("ctorParameters"),
        None,
        None,
        Some(initializer),
    );

    if is_closure_compiler_enabled {
        let jsdoc = format!(
            "*\n * @type {{function(): !Array<(null|{{\n *   type: ?,\n *   decorators: (undefined|{DECORATOR_INVOCATION_JSDOC_TYPE}),\n * }})>}}\n * @nocollapse\n "
        );
        super::transform::add_tracked_synthetic_leading_comment(
            ctx,
            ctor_prop,
            Kind::MultiLineCommentTrivia,
            &jsdoc,
            true,
        );
    }

    ctor_prop
}

fn create_prop_decorators_class_property(
    factory: &NodeFactory,
    ctx: P<EmitContext>,
    diagnostics: &mut Vec<NgDiagnostic>,
    properties: &IndexMap<String, Vec<P<Node>>>,
    is_closure_compiler_enabled: bool,
) -> P<Node> {
    let mut entries = Vec::with_capacity(properties.len());
    for (name, decorators) in properties {
        let decos: Vec<P<Node>> = decorators
            .iter()
            .map(|&deco| extract_metadata_from_single_decorator(factory, deco, diagnostics))
            .collect();
        entries.push(factory.new_property_assignment(
            None,
            factory.new_identifier(factory.alloc_text(name)),
            None,
            None,
            factory.new_array_literal_expression(factory.new_node_list(decos), false),
        ));
    }

    let initializer = factory.new_object_literal_expression(factory.new_node_list(entries), true);
    let prop = factory.new_property_declaration(
        Some(factory.new_modifier_list(vec![factory.new_modifier(Kind::StaticKeyword)])),
        factory.new_identifier("propDecorators"),
        None,
        None,
        Some(initializer),
    );
    if is_closure_compiler_enabled {
        let jsdoc = format!("* @type {{!Object<string, {DECORATOR_INVOCATION_JSDOC_TYPE}>}} ");
        super::transform::add_tracked_synthetic_leading_comment(
            ctx,
            prop,
            Kind::MultiLineCommentTrivia,
            &jsdoc,
            true,
        );
    }
    prop
}

fn non_decorator_modifiers(node: P<Node>) -> Vec<P<Node>> {
    node.modifier_nodes()
        .iter()
        .copied()
        .filter(|&m| !tsrs_ast::is_decorator(m))
        .collect()
}

fn clone_class_element_with_modifiers(
    factory: &NodeFactory,
    ctx: P<EmitContext>,
    node: P<Node>,
    modifiers_vec: Vec<P<Node>>,
) -> P<Node> {
    let modifiers = (!modifiers_vec.is_empty()).then(|| factory.new_modifier_list(modifiers_vec));
    let cloned = match node.kind() {
        Kind::MethodDeclaration => {
            let md = node.as_method_declaration();
            factory.new_method_declaration(
                modifiers,
                md.asterisk_token(),
                md.name(),
                md.postfix_token(),
                md.type_parameters(),
                md.parameters(),
                md.type_(),
                None,
                md.body(),
            )
        }
        Kind::PropertyDeclaration => {
            let pd = node.as_property_declaration();
            factory.new_property_declaration(
                modifiers,
                pd.name(),
                pd.postfix_token(),
                pd.type_(),
                pd.initializer(),
            )
        }
        Kind::GetAccessor => {
            let ga = node.as_get_accessor_declaration();
            factory.new_get_accessor_declaration(
                modifiers,
                ga.name(),
                ga.type_parameters(),
                ga.parameters(),
                ga.type_(),
                None,
                ga.body(),
            )
        }
        Kind::SetAccessor => {
            let sa = node.as_set_accessor_declaration();
            factory.new_set_accessor_declaration(
                modifiers,
                sa.name(),
                sa.type_parameters(),
                sa.parameters(),
                sa.type_(),
                None,
                sa.body(),
            )
        }
        other => panic!("Unsupported decorated member with kind {other:?}"),
    };
    ctx.set_original_ex(cloned, node, true);
    cloned
}

/// Downlevels Angular constructor parameter types/decorators into `static ctorParameters = () => [...]`
/// and Angular member decorators into `static propDecorators = { ... }` for JIT compilation,
/// leaving Angular class decorators intact.
///
/// Mirrors `getDownlevelDecoratorsTransform` in
/// `@angular/compiler-cli/src/ngtsc/transform/jit/src/downlevel_decorators_transform.ts`.
#[allow(clippy::items_after_statements)]
pub fn downlevel_decorators_transform(
    sf: P<SourceFile>,
    host: &dyn ReflectionHost,
    diagnostics: &mut Vec<NgDiagnostic>,
    is_core: bool,
    is_closure_compiler_enabled: bool,
    should_transform_class: Option<&mut dyn FnMut(P<Node>) -> bool>,
    referenced_aliases: Option<&mut ReferencedAliasDeclarations>,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    downlevel_decorators_transform_with_program(
        sf,
        None,
        host,
        diagnostics,
        is_core,
        is_closure_compiler_enabled,
        should_transform_class,
        referenced_aliases,
        emit_context,
    )
}

/// Full variant of [`downlevel_decorators_transform`] accepting `program: Option<&'static Program>`
/// for exact TypeScript `TypeChecker` runtime-value symbol checks (`symbolIsRuntimeValue`) on
/// qualified names, const enums, interfaces, and unresolved external module imports.
#[allow(clippy::items_after_statements)]
pub fn downlevel_decorators_transform_with_program(
    sf: P<SourceFile>,
    program: Option<&'static Program>,
    host: &dyn ReflectionHost,
    diagnostics: &mut Vec<NgDiagnostic>,
    is_core: bool,
    is_closure_compiler_enabled: bool,
    mut should_transform_class: Option<&mut dyn FnMut(P<Node>) -> bool>,
    referenced_aliases: Option<&mut ReferencedAliasDeclarations>,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let factory = ctx.factory.as_node_factory().clone();
    let mut local_aliases = ReferencedAliasDeclarations::new();
    let aliases_ref: &mut ReferencedAliasDeclarations =
        referenced_aliases.unwrap_or(&mut local_aliases);

    let mut core_namespace_idents: Vec<&str> = Vec::new();
    for &stmt in sf.statements().nodes() {
        if tsrs_ast::is_import_declaration(stmt) {
            let id = stmt.as_import_declaration();
            if is_string_literal(id.module_specifier())
                && id.module_specifier().text() == "@angular/core"
                && let Some(clause) = id.import_clause()
                && let Some(bindings) = clause.as_import_clause().named_bindings()
                && tsrs_ast::is_namespace_import(bindings)
            {
                core_namespace_idents.push(bindings.as_namespace_import().name().text());
            }
        }
    }

    struct DownlevelState<'a, 'f> {
        factory: NodeFactory,
        ctx: P<EmitContext>,
        program: Option<&'static Program>,
        host: &'a dyn ReflectionHost,
        diagnostics: &'a mut Vec<NgDiagnostic>,
        is_core: bool,
        is_closure_compiler_enabled: bool,
        core_namespace_idents: Vec<&'a str>,
        should_transform_class: Option<&'a mut (dyn FnMut(P<Node>) -> bool + 'f)>,
        referenced_aliases: &'a mut ReferencedAliasDeclarations,
    }

    impl DownlevelState<'_, '_> {
        fn is_synthetic_core_decorator(&self, dec_node: P<Node>) -> bool {
            if !tsrs_ast::is_decorator(dec_node) {
                return false;
            }
            let expr = dec_node.as_decorator().expression();
            let callee = if is_call_expression(expr) {
                expr.as_call_expression().expression()
            } else {
                expr
            };
            if tsrs_ast::is_property_access_expression(callee) {
                let pa = callee.as_property_access_expression();
                if is_identifier(pa.expression())
                    && self.core_namespace_idents.contains(&pa.expression().text())
                {
                    return true;
                }
                if let Some(orig_name) = self.ctx.most_original(Some(pa.name()))
                    && orig_name != pa.name()
                    && self
                        .host
                        .get_import_of_identifier(orig_name)
                        .is_some_and(|imp| imp.from == "@angular/core")
                {
                    return true;
                }
            }
            false
        }

        fn transform_class_element(
            &mut self,
            visited_element: P<Node>,
            original_element: P<Node>,
        ) -> (Option<String>, P<Node>, Vec<P<Node>>) {
            let mut decorators_to_keep = Vec::new();
            let mut to_lower = Vec::new();
            let orig_decorators = self
                .host
                .get_decorators_of_declaration(original_element)
                .unwrap_or_default();

            for &mod_node in visited_element.modifier_nodes() {
                if !tsrs_ast::is_decorator(mod_node) {
                    continue;
                }
                let orig_mod = self.ctx.most_original(Some(mod_node)).unwrap_or(mod_node);
                if let Some(reflected) = orig_decorators
                    .iter()
                    .find(|d| d.node == mod_node || d.node == orig_mod)
                {
                    if is_angular_decorator(reflected, self.is_core) {
                        to_lower.push(mod_node);
                    } else {
                        decorators_to_keep.push(mod_node);
                    }
                } else if self.is_core || self.is_synthetic_core_decorator(mod_node) {
                    to_lower.push(mod_node);
                } else {
                    decorators_to_keep.push(mod_node);
                }
            }

            if to_lower.is_empty() {
                return (None, visited_element, Vec::new());
            }

            let Some(name_node) = visited_element.name().filter(|&n| is_identifier(n)) else {
                self.diagnostics.push(make_jit_error_diagnostic(
                    original_element,
                    "Cannot process decorators for class element with non-analyzable name.",
                ));
                return (None, visited_element, Vec::new());
            };

            let mut combined_mods = decorators_to_keep;
            combined_mods.extend(non_decorator_modifiers(visited_element));
            let updated = clone_class_element_with_modifiers(
                &self.factory,
                self.ctx,
                visited_element,
                combined_mods,
            );
            (Some(name_node.text().to_owned()), updated, to_lower)
        }

        fn transform_constructor(
            &mut self,
            visited_ctor: P<Node>,
            _original_ctor: P<Node>,
        ) -> (P<Node>, Vec<ParameterDecorationInfo>) {
            let visited_params = visited_ctor
                .as_constructor_declaration()
                .parameters()
                .map_or(&[][..], |l| l.nodes());

            let mut new_params = Vec::with_capacity(visited_params.len());
            let mut params_info = Vec::with_capacity(visited_params.len());

            for &param in visited_params {
                let orig_param = self.ctx.most_original(Some(param)).unwrap_or(param);
                let mut decorators_to_keep = Vec::new();
                let mut lowered_decorators = Vec::new();
                let orig_decorators = self
                    .host
                    .get_decorators_of_declaration(orig_param)
                    .unwrap_or_default();

                for &mod_node in param.modifier_nodes() {
                    if !tsrs_ast::is_decorator(mod_node) {
                        continue;
                    }
                    let orig_mod = self.ctx.most_original(Some(mod_node)).unwrap_or(mod_node);
                    if let Some(reflected) = orig_decorators
                        .iter()
                        .find(|d| d.node == mod_node || d.node == orig_mod)
                    {
                        if is_angular_decorator(reflected, self.is_core) {
                            lowered_decorators.push(mod_node);
                        } else {
                            decorators_to_keep.push(mod_node);
                        }
                    } else if self.is_core || self.is_synthetic_core_decorator(mod_node) {
                        lowered_decorators.push(mod_node);
                    } else {
                        decorators_to_keep.push(mod_node);
                    }
                }

                let pd = param.as_parameter_declaration();
                params_info.push(ParameterDecorationInfo {
                    type_node: pd.type_(),
                    decorators: lowered_decorators,
                });

                let mut combined_mods = decorators_to_keep;
                combined_mods.extend(non_decorator_modifiers(param));
                let modifiers = (!combined_mods.is_empty())
                    .then(|| self.factory.new_modifier_list(combined_mods));

                new_params.push(self.factory.update_parameter_declaration(
                    param,
                    modifiers,
                    pd.dot_dot_dot_token(),
                    pd.name(),
                    pd.question_token(),
                    pd.type_(),
                    pd.initializer(),
                ));
            }

            let cd = visited_ctor.as_constructor_declaration();
            let updated_ctor = self.factory.update_constructor_declaration(
                visited_ctor,
                visited_ctor.modifiers(),
                cd.type_parameters(),
                Some(self.factory.new_node_list(new_params)),
                cd.type_(),
                None,
                cd.body(),
            );
            (updated_ctor, params_info)
        }

        fn transform_class_declaration(
            &mut self,
            visited_class: P<Node>,
            original_class: P<Node>,
        ) -> P<Node> {
            let visited_members = visited_class.members();
            let mut new_members = Vec::with_capacity(visited_members.len() + 2);
            let mut decorated_properties: IndexMap<String, Vec<P<Node>>> = IndexMap::new();
            let mut class_parameters: Option<Vec<ParameterDecorationInfo>> = None;

            for &member in visited_members {
                let orig_member = self.ctx.most_original(Some(member)).unwrap_or(member);
                match member.kind() {
                    Kind::PropertyDeclaration
                    | Kind::GetAccessor
                    | Kind::SetAccessor
                    | Kind::MethodDeclaration => {
                        let (name, new_member, decos) =
                            self.transform_class_element(member, orig_member);
                        new_members.push(new_member);
                        if let Some(prop_name) = name {
                            decorated_properties.insert(prop_name, decos);
                        }
                    }
                    Kind::Constructor
                        if member.as_constructor_declaration().body().is_some() =>
                    {
                        let (new_ctor, params_info) =
                            self.transform_constructor(member, orig_member);
                        class_parameters = Some(params_info);
                        new_members.push(new_ctor);
                    }
                    _ => {
                        new_members.push(member);
                    }
                }
            }

            let possible_ng_decorators = self
                .host
                .get_decorators_of_declaration(original_class)
                .unwrap_or_default();
            let has_ng_decorator = visited_class.modifier_nodes().iter().any(|&mod_node| {
                if !tsrs_ast::is_decorator(mod_node) {
                    return false;
                }
                let orig_mod = self.ctx.most_original(Some(mod_node)).unwrap_or(mod_node);
                possible_ng_decorators
                    .iter()
                    .find(|d| d.node == mod_node || d.node == orig_mod)
                    .map_or_else(
                        || self.is_core || self.is_synthetic_core_decorator(mod_node),
                        |d| is_angular_decorator(d, self.is_core),
                    )
            });

            if let Some(params) = &class_parameters
                && (has_ng_decorator || params.iter().any(|p| !p.decorators.is_empty()))
            {
                let factory = &self.factory;
                let ctx = self.ctx;
                let program = self.program;
                let host = self.host;
                let referenced_aliases = &mut *self.referenced_aliases;
                let mut to_expr = |entity_name: P<Node>| {
                    entity_name_to_expression(
                        factory,
                        ctx,
                        program,
                        host,
                        referenced_aliases,
                        entity_name,
                    )
                };
                new_members.push(create_ctor_parameters_class_property(
                    factory,
                    ctx,
                    self.diagnostics,
                    &mut to_expr,
                    params,
                    self.is_closure_compiler_enabled,
                ));
            }

            if !decorated_properties.is_empty() {
                new_members.push(create_prop_decorators_class_property(
                    &self.factory,
                    self.ctx,
                    self.diagnostics,
                    &decorated_properties,
                    self.is_closure_compiler_enabled,
                ));
            }

            let cd = visited_class.as_class_declaration();
            self.factory.update_class_declaration(
                visited_class,
                visited_class.modifiers(),
                cd.name(),
                cd.type_parameters(),
                cd.heritage_clauses(),
                self.factory.new_node_list(new_members),
            )
        }
    }

    let state = DownlevelState {
        factory: factory.clone(),
        ctx,
        program,
        host,
        diagnostics,
        is_core,
        is_closure_compiler_enabled,
        core_namespace_idents,
        should_transform_class: match should_transform_class {
            Some(ref mut cb) => Some(&mut **cb),
            None => None,
        },
        referenced_aliases: aliases_ref,
    };

    // SAFETY: `node_visitor` and `state_rc` are dropped before this function returns.
    let state_static: DownlevelState<'static, 'static> = unsafe { std::mem::transmute(state) };
    let state_rc = Rc::new(RefCell::new(state_static));
    let cb_state = Rc::clone(&state_rc);

    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node| {
        let orig = ctx.most_original(Some(node)).unwrap_or(node);
        let visited = ts_visitor.visit_each_child(Some(node))?;
        let mut st = cb_state.borrow_mut();
        if is_class_declaration(visited)
            && st
                .should_transform_class
                .as_deref_mut()
                .is_none_or(|pred| pred(orig))
        {
            Some(st.transform_class_declaration(visited, orig))
        } else {
            Some(visited)
        }
    });

    let mut node_visitor =
        new_node_visitor(Some(visit_fn), Some(factory.clone()), NodeVisitorHooks::default());
    let mut transformed = node_visitor
        .visit_node(Some(sf.as_node()))
        .map_or(sf, |n| n.as_source_file_p());
    drop(node_visitor);
    drop(state_rc);

    if !aliases_ref.is_empty() {
        let mut changed = false;
        let updated_stmts: Vec<P<Node>> = transformed
            .statements()
            .nodes()
            .iter()
            .map(|&stmt| {
                let next = preserve_reused_import_declaration(stmt, aliases_ref.as_set(), &factory);
                if next != stmt {
                    changed = true;
                }
                next
            })
            .collect();
        if changed {
            transformed = factory
                .update_source_file(
                    transformed.as_node(),
                    factory.new_node_list(updated_stmts),
                    transformed.end_of_file_token,
                )
                .as_source_file_p();
        }
    }

    transformed
}

fn create_synthetic_angular_core_decorator_access(
    factory: &NodeFactory,
    ctx: P<EmitContext>,
    import_manager: &mut ImportManager,
    ng_class_decorator: &Decorator,
    source_file: P<SourceFile>,
    decorator_name: &str,
) -> P<Node> {
    let class_dec_ident = if is_identifier(ng_class_decorator.identifier) {
        ng_class_decorator.identifier
    } else {
        ng_class_decorator
            .identifier
            .expression()
            .unwrap_or(ng_class_decorator.identifier)
    };
    let ns_expr = import_manager.add_import(ImportRequest::namespace(source_file, "@angular/core"));
    let dec_ident = factory.new_identifier(factory.alloc_text(decorator_name));
    ctx.set_original_ex(dec_ident, class_dec_ident, true);
    factory.new_property_access_expression(ns_expr, None, dec_ident, NodeFlags::None)
}

fn cast_as_any(factory: &NodeFactory, expr: P<Node>) -> P<Node> {
    factory.new_as_expression(expr, factory.new_keyword_type_node(Kind::AnyKeyword))
}

fn extract_alias_option_from_call(call: P<Node>, config_arg_idx: usize) -> Option<String> {
    let args = call.as_call_expression().arguments().nodes();
    let config = args.get(config_arg_idx).copied()?;
    if !is_object_literal_expression(config) {
        return None;
    }
    let props = crate::reflection::reflect_object_literal(config);
    let alias_expr = props.get("alias").copied()?;
    (is_string_literal(alias_expr) || is_no_substitution_template_literal(alias_expr))
        .then(|| alias_expr.text().to_owned())
}

fn parse_initializer_api_with_original(
    apis: &[crate::validation::rules::initializer_api::InitializerApiFunction],
    init_expr: P<Node>,
    ctx: P<EmitContext>,
    host: &dyn ReflectionHost,
    tracker: &ImportedSymbolsTracker,
) -> Option<crate::validation::rules::initializer_api::InitializerFunctionMetadata> {
    if let Some(meta) = try_parse_initializer_api(apis, init_expr, host, tracker) {
        return Some(meta);
    }
    let orig_init = ctx.most_original(Some(init_expr))?;
    if orig_init == init_expr {
        return None;
    }
    let mut meta = try_parse_initializer_api(apis, orig_init, host, tracker)?;
    if is_call_expression(init_expr) {
        meta.call = init_expr;
    }
    Some(meta)
}

fn prepend_decorators_to_property(
    factory: &NodeFactory,
    prop_node: P<Node>,
    mut new_decorators: Vec<P<Node>>,
) -> P<Node> {
    new_decorators.extend_from_slice(prop_node.modifier_nodes());
    let pd = prop_node.as_property_declaration();
    factory.update_property_declaration(
        prop_node,
        Some(factory.new_modifier_list(new_decorators)),
        pd.name(),
        pd.postfix_token(),
        pd.type_(),
        pd.initializer(),
    )
}

/// Transforms signal/initializer-based Angular class properties (`input()`, `model()`,
/// `output()`, `outputFromObservable()`, `viewChild()`, `viewChildren()`, `contentChild()`,
/// `contentChildren()`) on `@Directive`/`@Component` classes by attaching synthetic `@Input`,
/// `@Output`, and query decorators for JIT compatibility.
///
/// Mirrors `getInitializerApiJitTransform` in
/// `@angular/compiler-cli/src/ngtsc/transform/jit/src/initializer_api_transforms/transform.ts`.
pub fn initializer_api_jit_transform(
    sf: P<SourceFile>,
    host: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
    is_core: bool,
    should_transform_class: Option<&mut dyn FnMut(P<Node>) -> bool>,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let factory = ctx.factory.as_node_factory().clone();
    let import_manager = Rc::new(RefCell::new(ImportManager::with_factory(
        crate::translator::ImportManagerConfig::default(),
        factory.clone(),
    )));

    // SAFETY: `node_visitor` is dropped before returning from this function.
    let host_static: &'static dyn ReflectionHost = unsafe { std::mem::transmute(host) };
    let tracker_static: &'static ImportedSymbolsTracker =
        unsafe { std::mem::transmute(import_tracker) };
    let pred_erased: Option<&'static mut dyn FnMut(P<Node>) -> bool> = unsafe {
        std::mem::transmute::<
            Option<&mut dyn FnMut(P<Node>) -> bool>,
            Option<&'static mut dyn FnMut(P<Node>) -> bool>,
        >(should_transform_class)
    };
    let pred_rc = Rc::new(RefCell::new(pred_erased));

    let im_cb = Rc::clone(&import_manager);
    let factory_cb = factory.clone();
    let pred_cb = Rc::clone(&pred_rc);

    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node| {
        if is_class_declaration(node) && node.name().is_some() {
            let orig = ctx.most_original(Some(node)).unwrap_or(node);
            let ng_decorator = host_static
                .get_decorators_of_declaration(orig)
                .and_then(|decs| {
                    decs.into_iter().find(|d| {
                        is_specific_angular_decorator(d, "Directive", is_core)
                            || is_specific_angular_decorator(d, "Component", is_core)
                    })
                });

            let allowed = pred_cb
                .borrow_mut()
                .as_deref_mut()
                .is_none_or(|pred| pred(node));

            if let Some(class_dec) = ng_decorator
                && allowed
                && let Some(orig_sf) = get_source_file(orig)
            {
                let mut has_changed = false;
                let mut members = Vec::with_capacity(node.members().len());

                for &member_node in node.members() {
                    if !is_property_declaration(member_node) {
                        members.push(member_node);
                        continue;
                    }
                    let Some(member) = reflect_class_member(member_node) else {
                        members.push(member_node);
                        continue;
                    };
                    let Some(init_expr) = member.value else {
                        members.push(member_node);
                        continue;
                    };
                    let orig_member = ctx.most_original(Some(member_node)).unwrap_or(member_node);
                    let existing_decs = host_static
                        .get_decorators_of_declaration(orig_member)
                        .unwrap_or_default();

                    // 1. `input()` / `input.required()`
                    if !existing_decs
                        .iter()
                        .any(|d| is_specific_angular_decorator(d, "Input", is_core))
                        && let Some(meta) = parse_initializer_api_with_original(
                            &[INPUT_INITIALIZER_FN],
                            init_expr,
                            ctx,
                            host_static,
                            tracker_static,
                        )
                    {
                        let cfg_idx = usize::from(!meta.is_required);
                        let alias = extract_alias_option_from_call(meta.call, cfg_idx)
                            .unwrap_or_else(|| member.name.clone());
                        let obj = factory_cb.new_object_literal_expression(
                            factory_cb.new_node_list(vec![
                                factory_cb.new_property_assignment(
                                    None,
                                    factory_cb.new_identifier("isSignal"),
                                    None,
                                    None,
                                    factory_cb.new_token(Kind::TrueKeyword),
                                ),
                                factory_cb.new_property_assignment(
                                    None,
                                    factory_cb.new_identifier("alias"),
                                    None,
                                    None,
                                    factory_cb.new_string_literal(
                                        factory_cb.alloc_text(&alias),
                                        TokenFlags::None,
                                    ),
                                ),
                                factory_cb.new_property_assignment(
                                    None,
                                    factory_cb.new_identifier("required"),
                                    None,
                                    None,
                                    factory_cb.new_token(if meta.is_required {
                                        Kind::TrueKeyword
                                    } else {
                                        Kind::FalseKeyword
                                    }),
                                ),
                            ]),
                            false,
                        );
                        let access = create_synthetic_angular_core_decorator_access(
                            &factory_cb,
                            ctx,
                            &mut im_cb.borrow_mut(),
                            &class_dec,
                            orig_sf,
                            "Input",
                        );
                        let call = factory_cb.new_call_expression(
                            access,
                            None,
                            None,
                            factory_cb.new_node_list(vec![cast_as_any(&factory_cb, obj)]),
                            NodeFlags::None,
                        );
                        let dec = factory_cb.new_decorator(call);
                        members.push(prepend_decorators_to_property(
                            &factory_cb,
                            member_node,
                            vec![dec],
                        ));
                        has_changed = true;
                        continue;
                    }

                    // 2. `output()` / `outputFromObservable()`
                    if !existing_decs
                        .iter()
                        .any(|d| is_specific_angular_decorator(d, "Output", is_core))
                        && let Some(meta) = parse_initializer_api_with_original(
                            OUTPUT_INITIALIZER_FNS,
                            init_expr,
                            ctx,
                            host_static,
                            tracker_static,
                        )
                    {
                        let cfg_idx = usize::from(meta.api.function_name == "outputFromObservable");
                        let alias = extract_alias_option_from_call(meta.call, cfg_idx)
                            .unwrap_or_else(|| member.name.clone());
                        let access = create_synthetic_angular_core_decorator_access(
                            &factory_cb,
                            ctx,
                            &mut im_cb.borrow_mut(),
                            &class_dec,
                            orig_sf,
                            "Output",
                        );
                        let call = factory_cb.new_call_expression(
                            access,
                            None,
                            None,
                            factory_cb.new_node_list(vec![factory_cb.new_string_literal(
                                factory_cb.alloc_text(&alias),
                                TokenFlags::None,
                            )]),
                            NodeFlags::None,
                        );
                        let dec = factory_cb.new_decorator(call);
                        members.push(prepend_decorators_to_property(
                            &factory_cb,
                            member_node,
                            vec![dec],
                        ));
                        has_changed = true;
                        continue;
                    }

                    // 3. `viewChild` / `viewChildren` / `contentChild` / `contentChildren`
                    let has_query_dec = existing_decs.iter().any(|d| {
                        ["ViewChild", "ViewChildren", "ContentChild", "ContentChildren"]
                            .iter()
                            .any(|q| is_specific_angular_decorator(d, q, is_core))
                    });
                    if !has_query_dec
                        && let Some(meta) = parse_initializer_api_with_original(
                            QUERY_INITIALIZER_FNS,
                            init_expr,
                            ctx,
                            host_static,
                            tracker_static,
                        )
                        && is_call_expression(meta.call)
                    {
                        let call_args = meta.call.as_call_expression().arguments().nodes();
                        if let Some(&predicate) = call_args.first() {
                            let dec_name = match meta.api.function_name {
                                "viewChild" => "ViewChild",
                                "viewChildren" => "ViewChildren",
                                "contentChild" => "ContentChild",
                                "contentChildren" => "ContentChildren",
                                _ => unreachable!(),
                            };
                            let mut opts_props = Vec::with_capacity(2);
                            if let Some(&opts_arg) = call_args.get(1) {
                                opts_props.push(factory_cb.new_spread_assignment(opts_arg));
                            }
                            opts_props.push(factory_cb.new_property_assignment(
                                None,
                                factory_cb.new_identifier("isSignal"),
                                None,
                                None,
                                factory_cb.new_token(Kind::TrueKeyword),
                            ));
                            let opts_obj = factory_cb.new_object_literal_expression(
                                factory_cb.new_node_list(opts_props),
                                false,
                            );
                            let access = create_synthetic_angular_core_decorator_access(
                                &factory_cb,
                                ctx,
                                &mut im_cb.borrow_mut(),
                                &class_dec,
                                orig_sf,
                                dec_name,
                            );
                            let call = factory_cb.new_call_expression(
                                access,
                                None,
                                None,
                                factory_cb.new_node_list(vec![
                                    predicate,
                                    cast_as_any(&factory_cb, opts_obj),
                                ]),
                                NodeFlags::None,
                            );
                            let dec = factory_cb.new_decorator(call);
                            members.push(prepend_decorators_to_property(
                                &factory_cb,
                                member_node,
                                vec![dec],
                            ));
                            has_changed = true;
                            continue;
                        }
                    }

                    // 4. `model()` / `model.required()`
                    if !existing_decs.iter().any(|d| {
                        is_specific_angular_decorator(d, "Input", is_core)
                            || is_specific_angular_decorator(d, "Output", is_core)
                    }) && let Some(meta) = parse_initializer_api_with_original(
                        &[MODEL_INITIALIZER_FN],
                        init_expr,
                        ctx,
                        host_static,
                        tracker_static,
                    ) {
                        let cfg_idx = usize::from(!meta.is_required);
                        let alias = extract_alias_option_from_call(meta.call, cfg_idx)
                            .unwrap_or_else(|| member.name.clone());
                        let output_alias = format!("{alias}Change");

                        let input_cfg = factory_cb.new_object_literal_expression(
                            factory_cb.new_node_list(vec![
                                factory_cb.new_property_assignment(
                                    None,
                                    factory_cb.new_identifier("isSignal"),
                                    None,
                                    None,
                                    factory_cb.new_token(Kind::TrueKeyword),
                                ),
                                factory_cb.new_property_assignment(
                                    None,
                                    factory_cb.new_identifier("alias"),
                                    None,
                                    None,
                                    factory_cb.new_string_literal(
                                        factory_cb.alloc_text(&alias),
                                        TokenFlags::None,
                                    ),
                                ),
                                factory_cb.new_property_assignment(
                                    None,
                                    factory_cb.new_identifier("required"),
                                    None,
                                    None,
                                    factory_cb.new_token(if meta.is_required {
                                        Kind::TrueKeyword
                                    } else {
                                        Kind::FalseKeyword
                                    }),
                                ),
                            ]),
                            false,
                        );
                        let input_access = create_synthetic_angular_core_decorator_access(
                            &factory_cb,
                            ctx,
                            &mut im_cb.borrow_mut(),
                            &class_dec,
                            orig_sf,
                            "Input",
                        );
                        let input_dec = factory_cb.new_decorator(factory_cb.new_call_expression(
                            input_access,
                            None,
                            None,
                            factory_cb.new_node_list(vec![cast_as_any(&factory_cb, input_cfg)]),
                            NodeFlags::None,
                        ));

                        let output_access = create_synthetic_angular_core_decorator_access(
                            &factory_cb,
                            ctx,
                            &mut im_cb.borrow_mut(),
                            &class_dec,
                            orig_sf,
                            "Output",
                        );
                        let output_dec = factory_cb.new_decorator(factory_cb.new_call_expression(
                            output_access,
                            None,
                            None,
                            factory_cb.new_node_list(vec![factory_cb.new_string_literal(
                                factory_cb.alloc_text(&output_alias),
                                TokenFlags::None,
                            )]),
                            NodeFlags::None,
                        ));

                        members.push(prepend_decorators_to_property(
                            &factory_cb,
                            member_node,
                            vec![input_dec, output_dec],
                        ));
                        has_changed = true;
                        continue;
                    }

                    members.push(member_node);
                }

                if has_changed {
                    let cd = node.as_class_declaration();
                    return Some(factory_cb.update_class_declaration(
                        node,
                        node.modifiers(),
                        cd.name(),
                        cd.type_parameters(),
                        cd.heritage_clauses(),
                        factory_cb.new_node_list(members),
                    ));
                }
            }
        }

        ts_visitor.visit_each_child(Some(node))
    });

    let mut node_visitor =
        new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
    let visited = node_visitor
        .visit_node(Some(sf.as_node()))
        .map_or(sf, |n| n.as_source_file_p());
    drop(node_visitor);
    drop(pred_rc);

    let im = import_manager.borrow();
    create_ts_transform_for_import_manager(&im, None, Some(ctx)).transform_source_file(visited)
}

/// Combined Angular JIT application transform running [`initializer_api_jit_transform`] followed
/// by [`downlevel_decorators_transform`].
///
/// Mirrors `angularJitApplicationTransform` in
/// `@angular/compiler-cli/src/ngtsc/transform/jit/src/index.ts`.
pub fn angular_jit_application_transform(
    sf: P<SourceFile>,
    host: &dyn ReflectionHost,
    is_core: bool,
    mut should_transform_class: Option<&mut dyn FnMut(P<Node>) -> bool>,
    diagnostics: &mut Vec<NgDiagnostic>,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let tracker = ImportedSymbolsTracker::new();
    let sf = initializer_api_jit_transform(
        sf,
        host,
        &tracker,
        is_core,
        match should_transform_class {
            Some(ref mut cb) => Some(&mut **cb),
            None => None,
        },
        Some(ctx),
    );
    downlevel_decorators_transform(
        sf,
        host,
        diagnostics,
        is_core,
        false,
        should_transform_class,
        None,
        Some(ctx),
    )
}
