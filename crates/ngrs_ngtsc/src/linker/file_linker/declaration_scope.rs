//! Lexical scope resolution for partial declarations (`DeclarationScope`, `ConstantScopePath`,
//! `TsrsDeclarationScope`, `SourceType`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/declaration_scope.ts` and
//! `@angular/compiler-cli/linker/babel/src/babel_declaration_scope.ts`.

use tsrs_ast::{
    Kind, ModifierFlags, Node, NodeFlags, SourceFile, has_syntactic_modifier,
    is_array_binding_pattern, is_arrow_function, is_binding_element, is_block, is_catch_clause,
    is_class_declaration, is_class_static_block_declaration, is_constructor_declaration,
    is_element_access_expression, is_enum_declaration, is_export_assignment,
    is_export_declaration, is_for_in_statement, is_for_of_statement, is_for_statement,
    is_function_declaration, is_function_expression, is_get_accessor_declaration, is_identifier,
    is_import_declaration, is_method_declaration, is_named_imports, is_namespace_import,
    is_non_null_expression, is_object_binding_pattern, is_parenthesized_expression,
    is_property_access_expression, is_satisfies_expression, is_set_accessor_declaration,
    is_source_file, is_variable_statement,
};
use tsrs_core::P;

/// Represents the lexical scope of a partial declaration in the source code, used by
/// [`super::FileLinker`] to determine where shared `ConstantPool` statements can be emitted.
///
/// Mirrors `DeclarationScope<TSharedConstantScope, TExpression>` in
/// `@angular/compiler-cli/linker/src/file_linker/declaration_scope.ts`.
pub trait DeclarationScope<TSharedConstantScope, TExpression> {
    /// Returns a reference to the lexical scope where shared constant statements should be
    /// inserted for `expression` (the `ngImport` expression), or `None` if constants must be
    /// emitted locally inside an IIFE.
    fn get_constant_scope_ref(&self, expression: TExpression) -> Option<TSharedConstantScope>;
}

impl<S, E, D: DeclarationScope<S, E> + ?Sized> DeclarationScope<S, E> for &D {
    fn get_constant_scope_ref(&self, expression: E) -> Option<S> {
        (**self).get_constant_scope_ref(expression)
    }
}

/// How the linker determines whether a parsed file is an ECMAScript module or a script.
///
/// Mirrors Babel's `parserOpts.sourceType` (`'module' | 'script' | 'unambiguous'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SourceType {
    /// Detect automatically from `import`/`export` syntax (or `.mjs`/`.mts` extension).
    #[default]
    Unambiguous,
    /// Treat top-level program scope as an ECMAScript module even without `import`/`export` syntax.
    Module,
    /// Treat top-level program scope as a global script (constants cannot be shared at top level).
    Script,
}

/// Target AST scope where shared `ConstantPool` statements are inserted.
///
/// Mirrors `ConstantScopePath` in
/// `@angular/compiler-cli/linker/babel/src/babel_declaration_scope.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConstantScopePath {
    /// Top-level ECMAScript module (`SourceFile` node).
    Program(P<Node>),
    /// Enclosing `FunctionDeclaration` or `FunctionExpression` node (e.g. UMD factory).
    Function(P<Node>),
}

impl ConstantScopePath {
    /// Returns `true` if this scope is the top-level [`SourceFile`] program.
    #[inline]
    pub const fn is_program(self) -> bool {
        matches!(self, Self::Program(_))
    }

    /// Returns `true` if this scope is a `FunctionDeclaration` or `FunctionExpression`.
    #[inline]
    pub const fn is_function(self) -> bool {
        matches!(self, Self::Function(_))
    }

    /// Returns the underlying `tsrs_ast` [`Node`].
    #[inline]
    pub const fn node(self) -> P<Node> {
        match self {
            Self::Program(node) | Self::Function(node) => node,
        }
    }
}

/// `tsrs_ast` lexical scope analyzer mirroring `BabelDeclarationScope` in
/// `@angular/compiler-cli/linker/babel/src/babel_declaration_scope.ts`.
///
/// Walks the ancestor chain from a partial declaration call expression (or any inner node) up to
/// the `SourceFile`, resolving where the root identifier of `ngImport` is lexically bound.
#[derive(Debug, Clone)]
pub struct TsrsDeclarationScope {
    /// Ancestor chain from innermost enclosing node (`ancestors[0]`) up to `SourceFile`
    /// (`ancestors[last]`).
    ancestors: Vec<P<Node>>,
    /// Whether the containing `SourceFile` is an ECMAScript module.
    is_es_module: bool,
}

impl TsrsDeclarationScope {
    /// Constructs a [`TsrsDeclarationScope`] for `anchor_node` by walking `.parent()` pointers up
    /// to its containing [`SourceFile`].
    pub fn from_node(anchor_node: P<Node>, source_type: SourceType) -> Self {
        let mut ancestors = Vec::new();
        let mut cursor = Some(anchor_node);
        let mut root_sf: Option<P<SourceFile>> = None;
        while let Some(curr) = cursor {
            if is_source_file(curr) {
                root_sf = Some(curr.as_source_file_p());
            }
            ancestors.push(curr);
            cursor = curr.parent();
        }
        let is_es_module = root_sf.is_some_and(|sf| is_source_file_es_module(sf, source_type));
        Self {
            ancestors,
            is_es_module,
        }
    }

    /// Constructs a [`TsrsDeclarationScope`] from an explicit ancestor chain (innermost-first or
    /// outermost-first; normalized internally so index `0` is innermost and last is `SourceFile`).
    pub fn from_ancestor_chain(mut chain: Vec<P<Node>>, source_type: SourceType) -> Self {
        if chain.first().is_some_and(|&first| is_source_file(first)) && chain.len() > 1 {
            chain.reverse();
        }
        let is_es_module = chain
            .last()
            .copied()
            .filter(|&n| is_source_file(n))
            .is_some_and(|n| is_source_file_es_module(n.as_source_file_p(), source_type));
        Self {
            ancestors: chain,
            is_es_module,
        }
    }
}

impl DeclarationScope<ConstantScopePath, P<Node>> for TsrsDeclarationScope {
    fn get_constant_scope_ref(&self, expression: P<Node>) -> Option<ConstantScopePath> {
        // If the expression is of the form `a.b.c` or `a['b']`, extract the far LHS (`a`).
        let binding_ident = extract_root_binding_identifier(expression)?;
        let target_name = binding_ident.text();

        // Walk lexical scopes from innermost to outermost, finding the scope that declares
        // `target_name` (matching Babel's `this.declarationScope.getBinding(name)`).
        let declaring_scope_node = find_declaring_scope(&self.ancestors, target_name)?;

        if is_function_declaration(declaring_scope_node)
            || is_function_expression(declaring_scope_node)
        {
            return Some(ConstantScopePath::Function(declaring_scope_node));
        }

        if is_source_file(declaring_scope_node) && self.is_es_module {
            return Some(ConstantScopePath::Program(declaring_scope_node));
        }

        None
    }
}

/// Determines whether `sf` should be treated as an ECMAScript module under `source_type`.
pub fn is_source_file_es_module(sf: P<SourceFile>, source_type: SourceType) -> bool {
    match source_type {
        SourceType::Module => true,
        SourceType::Script => false,
        SourceType::Unambiguous => {
            if std::path::Path::new(sf.file_name())
                .extension()
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("mjs") || ext.eq_ignore_ascii_case("mts")
                })
            {
                return true;
            }
            sf.statements().nodes().iter().any(|&stmt| {
                is_import_declaration(stmt)
                    || is_export_declaration(stmt)
                    || is_export_assignment(stmt)
                    || has_syntactic_modifier(stmt, ModifierFlags::Export)
            })
        }
    }
}

fn extract_root_binding_identifier(mut expr: P<Node>) -> Option<P<Node>> {
    loop {
        if is_property_access_expression(expr) {
            expr = expr.as_property_access_expression().expression();
        } else if is_element_access_expression(expr) {
            expr = expr.as_element_access_expression().expression();
        } else if is_parenthesized_expression(expr) {
            expr = expr.as_parenthesized_expression().expression();
        } else if expr.kind() == Kind::AsExpression {
            expr = expr.as_as_expression().expression();
        } else if expr.kind() == Kind::TypeAssertionExpression {
            expr = expr.as_type_assertion().expression();
        } else if is_satisfies_expression(expr) {
            expr = expr.as_satisfies_expression().expression();
        } else if is_non_null_expression(expr) {
            expr = expr.as_non_null_expression().expression();
        } else {
            break;
        }
    }
    is_identifier(expr).then_some(expr)
}

/// Returns `true` if `node` is a function-like or static-block hoisting boundary for `var`
/// declarations.
fn is_var_hoist_scope(node: P<Node>) -> bool {
    is_function_declaration(node)
        || is_function_expression(node)
        || is_arrow_function(node)
        || is_method_declaration(node)
        || is_constructor_declaration(node)
        || is_get_accessor_declaration(node)
        || is_set_accessor_declaration(node)
        || is_class_static_block_declaration(node)
        || is_source_file(node)
}

fn is_function_body_block(block_idx: usize, ancestors: &[P<Node>]) -> bool {
    ancestors
        .get(block_idx + 1)
        .copied()
        .is_some_and(|parent| is_var_hoist_scope(parent) && !is_source_file(parent))
}

/// Resolves the AST scope node where `name` is bound, walking `ancestors` from innermost (`0`) to
/// outermost (`SourceFile`).
fn find_declaring_scope(ancestors: &[P<Node>], name: &str) -> Option<P<Node>> {
    for (idx, &scope_node) in ancestors.iter().enumerate() {
        if is_source_file(scope_node) {
            if source_file_declares_name(scope_node.as_source_file_p(), name) {
                return Some(scope_node);
            }
        } else if is_var_hoist_scope(scope_node) {
            if function_like_declares_name(scope_node, name) {
                return Some(scope_node);
            }
        } else if is_block(scope_node) {
            // Skip function body blocks here; their bindings belong to the enclosing function
            // scope in Babel (`binding.scope.path` is the Function node, not its body Block).
            if !is_function_body_block(idx, ancestors)
                && statements_declare_lexical_name(scope_node.statements(), name)
            {
                return Some(scope_node);
            }
        } else if scope_node.kind() == Kind::CaseBlock {
            for &clause in scope_node.as_case_block().clauses().nodes() {
                let stmts = match clause.kind() {
                    Kind::CaseClause | Kind::DefaultClause => clause
                        .case_or_default_clause_data()
                        .map_or(&[][..], |d| d.statements().nodes()),
                    _ => &[],
                };
                if statements_declare_lexical_name(stmts, name) {
                    return Some(scope_node);
                }
            }
        } else if is_catch_clause(scope_node) {
            if let Some(var_decl) = scope_node.as_catch_clause().variable_declaration()
                && binding_name_contains(var_decl.as_variable_declaration().name(), name)
            {
                return Some(scope_node);
            }
        } else if is_for_statement(scope_node) {
            if let Some(init) = scope_node.as_for_statement().initializer()
                && init.kind() == Kind::VariableDeclarationList
                && is_lexical_var_list(init)
                && var_decl_list_contains(init, name)
            {
                return Some(scope_node);
            }
        } else if is_for_in_statement(scope_node) || is_for_of_statement(scope_node) {
            let init = scope_node.as_for_in_or_of_statement().initializer();
            if init.kind() == Kind::VariableDeclarationList
                && is_lexical_var_list(init)
                && var_decl_list_contains(init, name)
            {
                return Some(scope_node);
            }
        }
    }
    None
}

fn source_file_declares_name(sf: P<SourceFile>, name: &str) -> bool {
    let stmts = sf.statements().nodes();
    for &stmt in stmts {
        if is_import_declaration(stmt) && import_declares_name(stmt, name) {
            return true;
        }
    }
    if statements_declare_lexical_name(stmts, name) {
        return true;
    }
    for &stmt in stmts {
        if subtree_hoists_var_name(stmt, name) {
            return true;
        }
    }
    false
}

fn function_like_declares_name(fn_node: P<Node>, name: &str) -> bool {
    // Named function expression binds its own name inside its body.
    if is_function_expression(fn_node)
        && let Some(fn_name) = fn_node.as_function_expression().name()
        && is_identifier(fn_name)
        && fn_name.text() == name
    {
        return true;
    }

    // Parameters
    let params: &[P<Node>] = if is_function_declaration(fn_node) {
        fn_node
            .as_function_declaration()
            .parameters()
            .map_or(&[], |l| l.nodes())
    } else if is_function_expression(fn_node) {
        fn_node
            .as_function_expression()
            .parameters()
            .map_or(&[], |l| l.nodes())
    } else if is_arrow_function(fn_node) {
        fn_node
            .as_arrow_function()
            .parameters()
            .map_or(&[], |l| l.nodes())
    } else if is_method_declaration(fn_node) {
        fn_node
            .as_method_declaration()
            .parameters()
            .map_or(&[], |l| l.nodes())
    } else if is_constructor_declaration(fn_node) {
        fn_node
            .as_constructor_declaration()
            .parameters()
            .map_or(&[], |l| l.nodes())
    } else if is_set_accessor_declaration(fn_node) {
        fn_node
            .as_set_accessor_declaration()
            .parameters()
            .map_or(&[], |l| l.nodes())
    } else {
        &[]
    };

    for &param in params {
        if binding_name_contains(param.as_parameter_declaration().name(), name) {
            return true;
        }
    }

    // Body top-level lexical declarations + hoisted `var` declarations
    let body = if is_function_declaration(fn_node) {
        fn_node.as_function_declaration().body()
    } else if is_function_expression(fn_node) {
        fn_node.as_function_expression().body()
    } else if is_arrow_function(fn_node) {
        fn_node.as_arrow_function().body()
    } else if is_method_declaration(fn_node) {
        fn_node.as_method_declaration().body()
    } else if is_constructor_declaration(fn_node) {
        fn_node.as_constructor_declaration().body()
    } else if is_get_accessor_declaration(fn_node) {
        fn_node.as_get_accessor_declaration().body()
    } else if is_set_accessor_declaration(fn_node) {
        fn_node.as_set_accessor_declaration().body()
    } else if is_class_static_block_declaration(fn_node) {
        Some(fn_node.as_class_static_block_declaration().body())
    } else {
        None
    };

    if let Some(body_node) = body
        && is_block(body_node)
    {
        let stmts = body_node.statements();
        if statements_declare_lexical_name(stmts, name) {
            return true;
        }
        for &stmt in stmts {
            if subtree_hoists_var_name(stmt, name) {
                return true;
            }
        }
    }

    false
}

fn import_declares_name(import_stmt: P<Node>, name: &str) -> bool {
    let Some(clause) = import_stmt.as_import_declaration().import_clause() else {
        return false;
    };
    let ic = clause.as_import_clause();
    if ic.phase_modifier() == Kind::TypeKeyword {
        return false;
    }
    if let Some(default_ident) = ic.name()
        && is_identifier(default_ident)
        && default_ident.text() == name
    {
        return true;
    }
    if let Some(bindings) = ic.named_bindings() {
        if is_namespace_import(bindings) {
            let ns_ident = bindings.as_namespace_import().name();
            if is_identifier(ns_ident) && ns_ident.text() == name {
                return true;
            }
        } else if is_named_imports(bindings) {
            for &spec in bindings.as_named_imports().elements().nodes() {
                let is = spec.as_import_specifier();
                if !is.is_type_only() && is.name().text() == name {
                    return true;
                }
            }
        }
    }
    false
}

fn statements_declare_lexical_name(stmts: &[P<Node>], name: &str) -> bool {
    for &stmt in stmts {
        if is_variable_statement(stmt) {
            let decl_list = stmt.as_variable_statement().declaration_list();
            if is_lexical_var_list(decl_list) && var_decl_list_contains(decl_list, name) {
                return true;
            }
        } else if is_function_declaration(stmt) {
            if let Some(fn_name) = stmt.as_function_declaration().name()
                && is_identifier(fn_name)
                && fn_name.text() == name
            {
                return true;
            }
        } else if is_class_declaration(stmt) {
            if let Some(cls_name) = stmt.name()
                && is_identifier(cls_name)
                && cls_name.text() == name
            {
                return true;
            }
        } else if is_enum_declaration(stmt) {
            let enum_name = stmt.as_enum_declaration().name();
            if is_identifier(enum_name) && enum_name.text() == name {
                return true;
            }
        }
    }
    false
}

fn subtree_hoists_var_name(node: P<Node>, name: &str) -> bool {
    if is_var_hoist_scope(node) {
        // Do not cross nested function/static-block boundaries when hoisting `var`.
        return false;
    }
    if is_variable_statement(node) {
        let decl_list = node.as_variable_statement().declaration_list();
        if !is_lexical_var_list(decl_list) && var_decl_list_contains(decl_list, name) {
            return true;
        }
    } else if node.kind() == Kind::VariableDeclarationList
        && !is_lexical_var_list(node)
        && var_decl_list_contains(node, name)
    {
        return true;
    }

    let mut found = false;
    node.for_each_child(&mut |child| {
        if subtree_hoists_var_name(child, name) {
            found = true;
            return true;
        }
        false
    });
    found
}

#[inline]
fn is_lexical_var_list(decl_list: P<Node>) -> bool {
    decl_list
        .flags()
        .intersects(NodeFlags::Let | NodeFlags::Const)
}

fn var_decl_list_contains(decl_list: P<Node>, name: &str) -> bool {
    decl_list
        .as_variable_declaration_list()
        .declarations()
        .nodes()
        .iter()
        .any(|&decl| binding_name_contains(decl.as_variable_declaration().name(), name))
}

fn binding_name_contains(binding: P<Node>, name: &str) -> bool {
    if is_identifier(binding) {
        return binding.text() == name;
    }
    if is_object_binding_pattern(binding) || is_array_binding_pattern(binding) {
        return binding
            .as_binding_pattern()
            .elements()
            .nodes()
            .iter()
            .any(|&elem| {
                is_binding_element(elem)
                    && elem
                        .as_binding_element()
                        .name()
                        .is_some_and(|n| binding_name_contains(n, name))
            });
    }
    false
}
