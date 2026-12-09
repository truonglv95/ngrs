//! Conversion of TypeScript type-position AST nodes into runtime [`TypeValueReference`]s.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/reflection/src/type_to_value.ts`.

use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{Kind, Node, NodeFactory, NodeFlags, SourceFile, Symbol, SymbolFlags};
use tsrs_checker::Checker;
use tsrs_core::P;

use crate::reflection::host::{DeclarationNode, TypeValueReference, UnavailableValue};

/// Converts a constructor parameter `TypeNode` into a [`TypeValueReference`] using `tsrs_checker`.
///
/// Port of Angular's `typeToValue(typeNode, checker, isLocalCompilation)`.
pub fn type_to_value(
    type_node: Option<P<Node>>,
    checker: &mut Checker,
    is_local_compilation: bool,
) -> TypeValueReference {
    let Some(type_node) = type_node else {
        return missing_type();
    };

    if !tsrs_ast::is_type_reference_node(type_node) {
        return unsupported_type(type_node);
    }

    // Always check local import restrictions (`import type`, `import { type X }`, or bare `import * as ns`)
    // even when `tsrs_checker` rejects a namespace or type-only symbol in type position.
    if let Some((left_most, syn_names)) =
        destructure_entity_name(type_node.as_type_reference_node().type_name())
        && let Some(sf) = tsrs_ast::get_source_file_of_node(type_node)
        && let Some(syn_import_decl) = find_syntactic_import_binding(sf, left_most.text())
        && let Some(early) =
            check_local_import_restrictions(type_node, Some(syn_import_decl), &syn_names)
    {
        return early;
    }

    let Some(symbols) = resolve_type_symbols(type_node, checker) else {
        return unknown_reference(type_node);
    };

    let ResolvedTypeSymbols {
        local,
        decl,
        symbol_names,
    } = symbols;

    let first_local_decl = local.declarations().first().copied();

    if let Some(early) =
        check_local_import_restrictions(type_node, first_local_decl, &symbol_names)
    {
        return early;
    }

    // Whether we reached value emission in local compilation mode without confirming runtime value existence.
    let mut value_unverified = false;

    // A type reference can only be converted to a runtime value if it has a value declaration
    // and is not a `const enum` (which is erased at runtime unless `preserveConstEnums` is used,
    // matching Angular's check).
    if decl.value_declaration().is_none() || decl.flags().intersects(SymbolFlags::ConstEnum) {
        let type_only_decl = decl.declarations().first().copied();

        let is_known_type_only_syntax = type_only_decl.is_some_and(|d| {
            matches!(
                d.kind(),
                Kind::TypeParameter | Kind::TypeAliasDeclaration | Kind::InterfaceDeclaration
            )
        }) || decl.flags().intersects(SymbolFlags::ConstEnum);

        if !is_local_compilation || is_known_type_only_syntax {
            return no_value_declaration(type_node, type_only_decl);
        }

        value_unverified = true;
    }

    if let Some(first_decl) = first_local_decl
        && let Some(import_ref) = resolve_from_local_import_decl(
            type_node,
            first_decl,
            &symbol_names,
            decl.value_declaration(),
            value_unverified,
            is_local_compilation,
            Some(checker),
        ) {
            return import_ref;
        }

    if let Some(expression) = type_node_to_value_expr(type_node) {
        TypeValueReference::Local {
            expression,
            default_import_statement: None,
            value_unverified,
        }
    } else {
        unsupported_type(type_node)
    }
}

/// Syntactic fallback for [`type_to_value`] when running over parsed [`SourceFile`]s without a [`Checker`].
#[allow(clippy::implicit_hasher)]
pub fn type_to_value_syntactic(
    type_node: Option<P<Node>>,
    source_files: &FxHashMap<String, P<SourceFile>>,
    is_local_compilation: bool,
) -> TypeValueReference {
    let Some(type_node) = type_node else {
        return missing_type();
    };

    if !tsrs_ast::is_type_reference_node(type_node) {
        return unsupported_type(type_node);
    }

    let type_name = type_node.as_type_reference_node().type_name();
    let Some((left_most, symbol_names)) = destructure_entity_name(type_name) else {
        return unsupported_type(type_node);
    };

    let Some(sf) = tsrs_ast::get_source_file_of_node(type_node) else {
        return unknown_reference(type_node);
    };

    let root_name = left_most.text();

    // Check enclosing type parameters on class/method/function first (`T` has no runtime value).
    if symbol_names.len() == 1
        && let Some(tp_decl) = find_enclosing_type_parameter(type_node, root_name)
    {
        return no_value_declaration(type_node, Some(tp_decl));
    }

    // Check imports in the enclosing SourceFile.
    if let Some(local_import_decl) = find_syntactic_import_binding(sf, root_name) {
        if let Some(early) =
            check_local_import_restrictions(type_node, Some(local_import_decl), &symbol_names)
        {
            return early;
        }

        // Try to resolve the target declaration across `source_files` if available.
        let import_stmt = extract_enclosing_import_declaration(local_import_decl);
        let resolved_target = import_stmt.and_then(|imp| {
            let module_name = extract_module_name(imp)?;
            let exported_name = match local_import_decl.kind() {
                Kind::ImportClause => "default",
                Kind::ImportSpecifier => {
                    let spec = local_import_decl.as_import_specifier();
                    spec.property_name().unwrap_or_else(|| spec.name()).text()
                }
                Kind::NamespaceImport => symbol_names.get(1).map_or("", String::as_str),
                _ => return None,
            };
            let mut visited = FxHashSet::default();
            resolve_exported_decl_in_files(
                sf.file_name(),
                module_name,
                exported_name,
                source_files,
                &mut visited,
            )
        });

        let mut value_unverified = false;
        let mut value_decl: Option<DeclarationNode> = None;

        match resolved_target {
            Some(SyntacticDeclMatch::Value(d)) => {
                value_decl = Some(d);
            }
            Some(SyntacticDeclMatch::TypeOnly(d)) => {
                return no_value_declaration(type_node, Some(d));
            }
            None => {
                if !is_local_compilation && !source_files.is_empty() {
                    // If the target file IS in `source_files` and doesn't export it as a value, fail;
                    // if the module itself is external/unloaded, treat as unverified in local mode or imported if external.
                    if let Some(imp) = import_stmt
                        && let Some(spec) = extract_module_name(imp)
                        && resolve_module_in_map(sf.file_name(), spec, source_files).is_some()
                    {
                        return no_value_declaration(type_node, None);
                    }
                }
                value_unverified = is_local_compilation;
            }
        }

        if let Some(import_ref) = resolve_from_local_import_decl(
            type_node,
            local_import_decl,
            &symbol_names,
            value_decl,
            value_unverified,
            is_local_compilation,
            None,
        ) {
            return import_ref;
        }
    }

    // Check top-level declarations in the current SourceFile.
    if let Some(local_match) = find_syntactic_local_decl(sf, &symbol_names) {
        return match local_match {
            SyntacticDeclMatch::TypeOnly(decl) => no_value_declaration(type_node, Some(decl)),
            SyntacticDeclMatch::Value(_) => {
                if let Some(expression) = type_node_to_value_expr(type_node) {
                    TypeValueReference::Local {
                        expression,
                        default_import_statement: None,
                        value_unverified: false,
                    }
                } else {
                    unsupported_type(type_node)
                }
            }
        };
    }

    unknown_reference(type_node)
}

/// Converts a `TypeReferenceNode` into an equivalent expression node (`Identifier` or `PropertyAccessExpression`),
/// or `None` if `node` is not a `TypeReferenceNode`.
pub fn type_node_to_value_expr(node: P<Node>) -> Option<P<Node>> {
    if tsrs_ast::is_type_reference_node(node) {
        entity_name_to_value(node.as_type_reference_node().type_name())
    } else {
        None
    }
}

/// Converts a `ts.EntityName` (`Identifier` or `QualifiedName`) into a value-space expression
/// (`Identifier` or `PropertyAccessExpression`).
pub fn entity_name_to_value(node: P<Node>) -> Option<P<Node>> {
    let factory = NodeFactory::default();
    entity_name_to_value_with_factory(node, &factory)
}

fn entity_name_to_value_with_factory(node: P<Node>, factory: &NodeFactory) -> Option<P<Node>> {
    if tsrs_ast::is_qualified_name(node) {
        let qn = node.as_qualified_name();
        let left = entity_name_to_value_with_factory(qn.left(), factory)?;
        let right = qn.right().clone_node(factory);
        let prop = factory.new_property_access_expression(left, None, right, NodeFlags::None);
        left.set_parent(Some(prop));
        right.set_parent(Some(prop));
        prop.set_parent(node.parent());
        Some(prop)
    } else if tsrs_ast::is_identifier(node) {
        let clone = node.clone_node(factory);
        clone.set_parent(node.parent());
        Some(clone)
    } else {
        None
    }
}

struct ResolvedTypeSymbols {
    local: P<Symbol>,
    decl: P<Symbol>,
    symbol_names: Vec<String>,
}

fn resolve_type_symbols(type_ref: P<Node>, checker: &mut Checker) -> Option<ResolvedTypeSymbols> {
    let type_name = type_ref.as_type_reference_node().type_name();
    if !tsrs_ast::is_source_file(type_name) && type_name.parent().is_none() {
        return None;
    }

    let (left_most, symbol_names) = destructure_entity_name(type_name)?;

    let type_ref_symbol = checker
        .get_symbol_at_location_exported(type_name)
        .filter(|&s| !checker.is_unknown_symbol(s));
    let local_opt = if left_most == type_name {
        type_ref_symbol
    } else {
        checker
            .get_symbol_at_location_exported(left_most)
            .filter(|&s| !checker.is_unknown_symbol(s))
    };

    let (local, type_ref_sym) = match (local_opt, type_ref_symbol) {
        (Some(l), Some(t)) => (l, t),
        (None, Some(t)) => (t, t),
        (Some(_) | None, None) => {
            if left_most != type_name {
                return None;
            }
            // In tsrs_checker, `param: ns` where `import * as ns from '...'` (or `import type { Missing }`)
            // resolves to `unknown_symbol` in type position when the symbol has no type-space meaning.
            // Check the binder's file-level `locals()` table for an import binding symbol.
            let sf = tsrs_ast::get_source_file_of_node(type_name)?;
            if sf.as_node().locals().is_none() {
                tsrs_binder::bind_source_file(sf);
            }
            if let Some(locals) = sf.as_node().locals()
                && let Some(bound_sym) = locals.lookup(left_most.text())
                && bound_sym.declarations().first().is_some_and(|&d| {
                    tsrs_ast::is_namespace_import(d)
                        || tsrs_ast::is_import_specifier(d)
                        || tsrs_ast::is_import_clause(d)
                })
            {
                (bound_sym, checker.get_unknown_symbol())
            } else {
                return None;
            }
        }
    };

    let mut decl = type_ref_sym;
    if decl.flags().intersects(SymbolFlags::Alias) {
        decl = checker.get_aliased_symbol(decl);
    }

    Some(ResolvedTypeSymbols {
        local,
        decl,
        symbol_names,
    })
}

fn destructure_entity_name(type_name: P<Node>) -> Option<(P<Node>, Vec<String>)> {
    let mut current = type_name;
    let mut names = Vec::new();
    while tsrs_ast::is_qualified_name(current) {
        let qn = current.as_qualified_name();
        names.push(qn.right().text().to_string());
        current = qn.left();
    }
    if !tsrs_ast::is_identifier(current) {
        return None;
    }
    names.push(current.text().to_string());
    names.reverse();
    Some((current, names))
}

fn check_local_import_restrictions(
    type_node: P<Node>,
    first_decl: Option<P<Node>>,
    symbol_names: &[String],
) -> Option<TypeValueReference> {
    let first_decl = first_decl?;
    match first_decl.kind() {
        Kind::ImportClause if first_decl.name().is_some() => {
            if first_decl.as_import_clause().phase_modifier() == Kind::TypeKeyword {
                return Some(type_only_import(type_node, first_decl));
            }
        }
        Kind::ImportSpecifier => {
            if first_decl.as_import_specifier().is_type_only() {
                return Some(type_only_import(type_node, first_decl));
            }
            if let Some(clause) = first_decl.parent().and_then(|p| p.parent())
                && tsrs_ast::is_import_clause(clause)
                && clause.as_import_clause().phase_modifier() == Kind::TypeKeyword
            {
                return Some(type_only_import(type_node, clause));
            }
        }
        Kind::NamespaceImport => {
            if let Some(clause) = first_decl.parent()
                && tsrs_ast::is_import_clause(clause)
            {
                if clause.as_import_clause().phase_modifier() == Kind::TypeKeyword {
                    return Some(type_only_import(type_node, clause));
                }
                if symbol_names.len() == 1 {
                    return Some(namespace_import(type_node, clause));
                }
            }
        }
        _ => {}
    }
    None
}

fn is_local_name_shadowed_at(type_node: P<Node>, local_name: &str) -> bool {
    if matches!(local_name, "__ngFactoryType__" | "__ngConditionalFactory__") {
        return true;
    }
    let mut enclosing_class: Option<P<Node>> = None;
    let mut walk = type_node.parent();
    while let Some(node) = walk {
        if tsrs_ast::is_class_declaration(node) {
            enclosing_class = Some(node);
            if let Some(name) = node.name()
                && format!("{}_Factory", name.text()) == local_name
            {
                return true;
            }
            break;
        }
        walk = node.parent();
    }

    let mut curr = enclosing_class.or_else(|| type_node.parent());
    while let Some(node) = curr {
        if tsrs_ast::is_source_file(node) {
            break;
        }
        if let Some(locals) = node.locals()
            && let Some(sym) = locals.lookup(local_name)
            && sym
                .flags()
                .intersects(SymbolFlags::Value | SymbolFlags::Alias)
        {
            return true;
        }
        curr = node.parent();
    }
    false
}

fn has_value_export(
    import_decl: P<Node>,
    imported_name: &str,
    checker: &mut Checker,
) -> bool {
    let module_spec = import_decl.as_import_declaration().module_specifier();
    let Some(module_symbol) = checker
        .get_symbol_at_location_exported(module_spec)
        .filter(|&s| !checker.is_unknown_symbol(s))
    else {
        return false;
    };
    let exports = checker.get_exports_of_module_exported(module_symbol);
    let has_non_type_export = exports
        .iter()
        .any(|&sym| sym.name() == imported_name && !is_type_only_export_symbol(sym));
    if !has_non_type_export {
        return false;
    }
    let Some(module_type) = checker.get_type_of_symbol_at_location(module_symbol, Some(module_spec))
    else {
        return false;
    };
    checker
        .get_property_of_type_exported(module_type, imported_name)
        .is_some()
}

fn is_type_only_export_symbol(sym: P<Symbol>) -> bool {
    let decls = sym.declarations();
    if decls.is_empty() {
        return false;
    }
    decls.iter().all(|&d| {
        if tsrs_ast::is_export_specifier(d) {
            if d.as_export_specifier().is_type_only() {
                return true;
            }
            if let Some(ed) = d
                .parent()
                .and_then(|p| p.parent())
                .filter(|&n| tsrs_ast::is_export_declaration(n))
            {
                return ed.as_export_declaration().is_type_only();
            }
        } else if tsrs_ast::is_export_declaration(d) {
            return d.as_export_declaration().is_type_only();
        }
        false
    })
}

fn resolve_from_local_import_decl(
    type_node: P<Node>,
    first_decl: P<Node>,
    symbol_names: &[String],
    value_declaration: Option<DeclarationNode>,
    value_unverified: bool,
    is_local_compilation: bool,
    checker: Option<&mut Checker>,
) -> Option<TypeValueReference> {
    if tsrs_ast::is_import_clause(first_decl)
        && let Some(default_name) = first_decl.as_import_clause().name()
    {
        if first_decl.as_import_clause().phase_modifier() == Kind::TypeKeyword {
            return Some(type_only_import(type_node, first_decl));
        }
        let Some(import_decl) = first_decl.parent().filter(|&p| tsrs_ast::is_import_declaration(p))
        else {
            return Some(unsupported_type(type_node));
        };
        return Some(TypeValueReference::Local {
            expression: default_name,
            default_import_statement: Some(import_decl),
            value_unverified,
        });
    }

    if tsrs_ast::is_import_specifier(first_decl) {
        let spec = first_decl.as_import_specifier();
        if spec.is_type_only() {
            return Some(type_only_import(type_node, first_decl));
        }
        let Some(import_clause) = first_decl
            .parent()
            .and_then(|p| p.parent())
            .filter(|&n| tsrs_ast::is_import_clause(n))
        else {
            return Some(unsupported_type(type_node));
        };
        if import_clause.as_import_clause().phase_modifier() == Kind::TypeKeyword {
            return Some(type_only_import(type_node, import_clause));
        }
        let Some(import_decl) = import_clause
            .parent()
            .filter(|&n| tsrs_ast::is_import_declaration(n))
        else {
            return Some(unsupported_type(type_node));
        };
        let Some(module_name) = extract_module_name(import_decl) else {
            return Some(unsupported_type(type_node));
        };

        let imported_name = spec
            .property_name()
            .unwrap_or_else(|| spec.name())
            .text()
            .to_string();
        let rest: Vec<String> = symbol_names.iter().skip(1).cloned().collect();
        let nested_path = (!rest.is_empty()).then_some(rest);
        let local_name = spec.name().text();
        let can_reuse = !is_local_compilation
            && value_declaration.is_some()
            && !is_local_name_shadowed_at(type_node, local_name)
            && checker
                .map(|c| has_value_export(import_decl, &imported_name, c))
                .unwrap_or(false);

        return Some(TypeValueReference::Imported {
            module_name: module_name.to_string(),
            imported_name,
            nested_path,
            value_declaration,
            value_unverified,
            reusable_import: can_reuse.then_some(first_decl),
        });
    }

    if tsrs_ast::is_namespace_import(first_decl) {
        let Some(import_clause) = first_decl
            .parent()
            .filter(|&n| tsrs_ast::is_import_clause(n))
        else {
            return Some(unsupported_type(type_node));
        };
        if import_clause.as_import_clause().phase_modifier() == Kind::TypeKeyword {
            return Some(type_only_import(type_node, import_clause));
        }
        if symbol_names.len() == 1 {
            return Some(namespace_import(type_node, import_clause));
        }
        let Some(import_decl) = import_clause
            .parent()
            .filter(|&n| tsrs_ast::is_import_declaration(n))
        else {
            return Some(unsupported_type(type_node));
        };
        let Some(module_name) = extract_module_name(import_decl) else {
            return Some(unsupported_type(type_node));
        };

        let imported_name = symbol_names[1].clone();
        let rest: Vec<String> = symbol_names.iter().skip(2).cloned().collect();
        let nested_path = (!rest.is_empty()).then_some(rest);
        let local_name = first_decl.as_namespace_import().name().text();
        let can_reuse = !is_local_compilation
            && value_declaration.is_some()
            && !is_local_name_shadowed_at(type_node, local_name)
            && checker
                .map(|c| has_value_export(import_decl, &imported_name, c))
                .unwrap_or(false);

        return Some(TypeValueReference::Imported {
            module_name: module_name.to_string(),
            imported_name,
            nested_path,
            value_declaration,
            value_unverified,
            reusable_import: can_reuse.then_some(first_decl),
        });
    }

    None
}

fn extract_module_name(import_decl: P<Node>) -> Option<&'static str> {
    let spec = import_decl.as_import_declaration().module_specifier();
    tsrs_ast::is_string_literal(spec).then(|| spec.text())
}

fn extract_enclosing_import_declaration(node: P<Node>) -> Option<P<Node>> {
    tsrs_ast::find_ancestor(node, tsrs_ast::is_import_declaration)
}

fn find_enclosing_type_parameter(start: P<Node>, name: &str) -> Option<P<Node>> {
    let mut current = start.parent();
    while let Some(node) = current {
        let has_tps = matches!(
            node.kind(),
            Kind::ClassDeclaration
                | Kind::ClassExpression
                | Kind::InterfaceDeclaration
                | Kind::TypeAliasDeclaration
                | Kind::FunctionDeclaration
                | Kind::MethodDeclaration
                | Kind::FunctionExpression
                | Kind::ArrowFunction
        );
        if has_tps {
            for &tp in node.type_parameters() {
                if tp.name().is_some_and(|n| n.text() == name) {
                    return Some(tp);
                }
            }
        }
        current = node.parent();
    }
    None
}

#[derive(Clone, Copy)]
pub(crate) enum SyntacticDeclMatch {
    Value(P<Node>),
    TypeOnly(P<Node>),
}

impl SyntacticDeclMatch {
    pub(crate) fn node(self) -> P<Node> {
        match self {
            Self::Value(n) | Self::TypeOnly(n) => n,
        }
    }
}

pub(crate) fn find_syntactic_import_binding(sf: P<SourceFile>, local_name: &str) -> Option<P<Node>> {
    for &stmt in sf.statements.nodes() {
        if !tsrs_ast::is_import_declaration(stmt) {
            continue;
        }
        let Some(clause_node) = stmt.as_import_declaration().import_clause() else {
            continue;
        };
        let clause = clause_node.as_import_clause();
        if let Some(default_id) = clause.name()
            && default_id.text() == local_name
        {
            return Some(clause_node);
        }
        if let Some(bindings) = clause.named_bindings() {
            match bindings.kind() {
                Kind::NamespaceImport => {
                    if bindings.as_namespace_import().name().text() == local_name {
                        return Some(bindings);
                    }
                }
                Kind::NamedImports => {
                    for &elem in bindings.as_named_imports().elements().nodes() {
                        if tsrs_ast::is_import_specifier(elem)
                            && elem.as_import_specifier().name().text() == local_name
                        {
                            return Some(elem);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    None
}

pub(crate) fn find_syntactic_local_decl(
    sf: P<SourceFile>,
    symbol_names: &[String],
) -> Option<SyntacticDeclMatch> {
    find_decl_in_statements(sf.statements.nodes(), symbol_names)
}

fn find_decl_in_statements(
    statements: &[P<Node>],
    symbol_names: &[String],
) -> Option<SyntacticDeclMatch> {
    let target = symbol_names.first()?.as_str();
    let mut type_match: Option<P<Node>> = None;

    for &stmt in statements {
        match stmt.kind() {
            Kind::ClassDeclaration | Kind::FunctionDeclaration => {
                if stmt.name().is_some_and(|n| n.text() == target) && symbol_names.len() == 1 {
                    return Some(SyntacticDeclMatch::Value(stmt));
                }
            }
            Kind::EnumDeclaration => {
                if stmt.name().is_some_and(|n| n.text() == target) && symbol_names.len() == 1 {
                    if tsrs_ast::is_enum_const(stmt) {
                        return Some(SyntacticDeclMatch::TypeOnly(stmt));
                    }
                    return Some(SyntacticDeclMatch::Value(stmt));
                }
            }
            Kind::VariableStatement => {
                let list = stmt.as_variable_statement().declaration_list();
                for &decl in list.as_variable_declaration_list().declarations().nodes() {
                    if decl.name().is_some_and(|n| tsrs_ast::is_identifier(n) && n.text() == target)
                        && symbol_names.len() == 1
                    {
                        return Some(SyntacticDeclMatch::Value(decl));
                    }
                }
            }
            Kind::InterfaceDeclaration | Kind::TypeAliasDeclaration => {
                if stmt.name().is_some_and(|n| n.text() == target) && symbol_names.len() == 1 {
                    type_match = Some(stmt);
                }
            }
            Kind::ModuleDeclaration
                if stmt.name().is_some_and(|n| n.text() == target) => {
                    if symbol_names.len() == 1 {
                        return Some(SyntacticDeclMatch::Value(stmt));
                    }
                    if let Some(body) = stmt.body()
                        && body.kind() == Kind::ModuleBlock
                        && let Some(nested) =
                            find_decl_in_module_block(sf_of(stmt), body, &symbol_names[1..])
                    {
                        return Some(nested);
                    }
                }
            _ => {}
        }
    }

    type_match.map(SyntacticDeclMatch::TypeOnly)
}

fn sf_of(node: P<Node>) -> Option<P<SourceFile>> {
    tsrs_ast::get_source_file_of_node(node)
}

fn find_decl_in_module_block(
    sf: Option<P<SourceFile>>,
    module_block: P<Node>,
    symbol_names: &[String],
) -> Option<SyntacticDeclMatch> {
    let stmts = module_block.as_module_block().statements().nodes();
    if let Some(direct) = find_decl_in_statements(stmts, symbol_names) {
        return Some(direct);
    }
    // Also support `declare namespace i1 { export { Bar } }` referencing top-level `Bar`.
    if symbol_names.len() == 1 {
        let target = symbol_names[0].as_str();
        for &stmt in stmts {
            if tsrs_ast::is_export_declaration(stmt)
                && stmt.as_export_declaration().module_specifier().is_none()
                && let Some(clause) = stmt.as_export_declaration().export_clause()
                && clause.kind() == Kind::NamedExports
            {
                for &elem in clause.as_named_exports().elements().nodes() {
                    if tsrs_ast::is_export_specifier(elem) {
                        let spec = elem.as_export_specifier();
                        if spec.name().text() == target {
                            let local_name =
                                spec.property_name().unwrap_or_else(|| spec.name()).text();
                            if let Some(sf) = sf {
                                return find_syntactic_local_decl(sf, &[local_name.to_string()]);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

pub(crate) fn resolve_module_in_map(
    from_file: &str,
    module_specifier: &str,
    source_files: &FxHashMap<String, P<SourceFile>>,
) -> Option<P<SourceFile>> {
    if let Some(&sf) = source_files.get(module_specifier) {
        return Some(sf);
    }
    if module_specifier.starts_with('.') {
        let dir = tsrs_core::tspath::get_directory_path(from_file);
        let base = tsrs_core::tspath::normalize_path(&tsrs_core::tspath::combine_paths(
            &dir,
            &[module_specifier],
        ));
        for candidate in [
            base.clone(),
            format!("{base}.ts"),
            format!("{base}.d.ts"),
            format!("{base}/index.ts"),
            format!("{base}/index.d.ts"),
        ] {
            if let Some(&sf) = source_files.get(&candidate) {
                return Some(sf);
            }
        }
    } else {
        for candidate in [
            format!("/node_modules/{module_specifier}/index.d.ts"),
            format!("/node_modules/{module_specifier}/index.ts"),
            format!("/node_modules/{module_specifier}.d.ts"),
            format!("/node_modules/{module_specifier}.ts"),
        ] {
            if let Some(&sf) = source_files.get(&candidate) {
                return Some(sf);
            }
        }
    }
    None
}

pub(crate) fn resolve_exported_decl_in_files(
    from_file: &str,
    module_specifier: &str,
    exported_name: &str,
    source_files: &FxHashMap<String, P<SourceFile>>,
    visited: &mut FxHashSet<(String, String)>,
) -> Option<SyntacticDeclMatch> {
    let target_sf = resolve_module_in_map(from_file, module_specifier, source_files)?;
    resolve_export_from_sf(target_sf, exported_name, source_files, visited)
}

pub(crate) fn resolve_export_from_sf(
    sf: P<SourceFile>,
    exported_name: &str,
    source_files: &FxHashMap<String, P<SourceFile>>,
    visited: &mut FxHashSet<(String, String)>,
) -> Option<SyntacticDeclMatch> {
    let key = (sf.file_name().to_string(), exported_name.to_string());
    if !visited.insert(key) {
        return None;
    }

    for &stmt in sf.statements.nodes() {
        // `export default ...`
        if exported_name == "default" {
            if tsrs_ast::has_syntactic_modifier(stmt, tsrs_ast::ModifierFlags::ExportDefault) {
                return Some(SyntacticDeclMatch::Value(stmt));
            }
            if tsrs_ast::is_export_assignment(stmt) && !stmt.as_export_assignment().is_export_equals() {
                let expr = stmt.as_export_assignment().expression();
                if tsrs_ast::is_identifier(expr) {
                    return find_syntactic_local_decl(sf, &[expr.text().to_string()]);
                }
                return Some(SyntacticDeclMatch::Value(stmt));
            }
        }

        // Direct `export class/function/const/interface/type/enum`
        if tsrs_ast::has_syntactic_modifier(stmt, tsrs_ast::ModifierFlags::Export)
            && !tsrs_ast::has_syntactic_modifier(stmt, tsrs_ast::ModifierFlags::Default)
            && let Some(m) = find_decl_in_statements(&[stmt], &[exported_name.to_string()])
        {
            return Some(m);
        }

        // `export { ... }` or `export { ... } from '...'` or `export * from '...'`
        if tsrs_ast::is_export_declaration(stmt) {
            let export_decl = stmt.as_export_declaration();
            if let Some(clause) = export_decl.export_clause() {
                if clause.kind() == Kind::NamedExports {
                    for &elem in clause.as_named_exports().elements().nodes() {
                        if tsrs_ast::is_export_specifier(elem) {
                            let spec = elem.as_export_specifier();
                            if spec.name().text() == exported_name {
                                let target_name =
                                    spec.property_name().unwrap_or_else(|| spec.name()).text();
                                if let Some(mod_spec) = export_decl
                                    .module_specifier()
                                    .filter(|&m| tsrs_ast::is_string_literal(m))
                                {
                                    let resolved = resolve_exported_decl_in_files(
                                        sf.file_name(),
                                        mod_spec.text(),
                                        target_name,
                                        source_files,
                                        visited,
                                    )?;
                                    if export_decl.is_type_only() || spec.is_type_only() {
                                        return Some(SyntacticDeclMatch::TypeOnly(resolved.node()));
                                    }
                                    return Some(resolved);
                                }
                                let local =
                                    find_syntactic_local_decl(sf, &[target_name.to_string()])?;
                                if export_decl.is_type_only() || spec.is_type_only() {
                                    return Some(SyntacticDeclMatch::TypeOnly(local.node()));
                                }
                                return Some(local);
                            }
                        }
                    }
                }
            } else if exported_name != "default"
                && let Some(mod_spec) = export_decl
                    .module_specifier()
                    .filter(|&m| tsrs_ast::is_string_literal(m))
                && let Some(resolved) = resolve_exported_decl_in_files(
                    sf.file_name(),
                    mod_spec.text(),
                    exported_name,
                    source_files,
                    visited,
                )
            {
                if export_decl.is_type_only() {
                    return Some(SyntacticDeclMatch::TypeOnly(resolved.node()));
                }
                return Some(resolved);
            }
        }
    }

    None
}

#[inline]
fn missing_type() -> TypeValueReference {
    TypeValueReference::Unresolved {
        reason: UnavailableValue::MissingType,
    }
}

#[inline]
fn unsupported_type(type_node: P<Node>) -> TypeValueReference {
    TypeValueReference::Unresolved {
        reason: UnavailableValue::UnsupportedTypeNode { type_node },
    }
}

#[inline]
fn no_value_declaration(type_node: P<Node>, decl: Option<DeclarationNode>) -> TypeValueReference {
    TypeValueReference::Unresolved {
        reason: UnavailableValue::NoValueDeclaration { type_node, decl },
    }
}

#[inline]
fn type_only_import(type_node: P<Node>, node: P<Node>) -> TypeValueReference {
    TypeValueReference::Unresolved {
        reason: UnavailableValue::TypeOnlyImport { type_node, node },
    }
}

#[inline]
fn namespace_import(type_node: P<Node>, import_clause: P<Node>) -> TypeValueReference {
    TypeValueReference::Unresolved {
        reason: UnavailableValue::NamespaceImport {
            type_node,
            import_clause,
        },
    }
}

#[inline]
fn unknown_reference(type_node: P<Node>) -> TypeValueReference {
    TypeValueReference::Unresolved {
        reason: UnavailableValue::UnknownReference { type_node },
    }
}
