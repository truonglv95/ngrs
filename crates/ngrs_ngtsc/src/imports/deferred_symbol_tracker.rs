//! Deferrable symbol usage tracking for `@defer` blocks (`DeferredSymbolTracker`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/deferred_symbol_tracker.ts`.

use std::cell::RefCell;

use indexmap::{IndexMap, IndexSet};
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Kind, Node, SourceFile, is_class_declaration, is_class_expression,
    is_expression_with_type_arguments, is_heritage_clause, is_identifier, is_import_declaration,
    is_named_imports, is_namespace_import, is_type_node,
};
use tsrs_checker::Checker;
use tsrs_compiler::{Context, Program};
use tsrs_core::P;

use crate::reflection::{ClassDeclaration, get_containing_import_declaration};
use crate::util::typescript::get_source_file;

enum SymbolUsage {
    AssumeEager,
    References(FxHashSet<P<Node>>),
}

type SymbolMap = IndexMap<String, SymbolUsage>;

enum TrackerBackend<'a> {
    Program(&'static Program),
    Borrowed(RefCell<&'a mut Checker>),
}

/// Registers imported symbols as deferrable candidates and tracks whether all eager value
/// references to an `ImportDeclaration` have been accounted for by `@defer` blocks so the regular
/// top-level import can be dropped in favor of a dynamic `import(...)`.
///
/// Mirrors `DeferredSymbolTracker` in
/// `@angular/compiler-cli/src/ngtsc/imports/src/deferred_symbol_tracker.ts`.
pub struct DeferredSymbolTracker<'a> {
    backend: TrackerBackend<'a>,
    only_explicit_defer_dependency_imports: bool,
    imports: IndexMap<P<Node>, SymbolMap>,
    explicitly_deferred_imports: FxHashMap<ClassDeclaration, Vec<P<Node>>>,
}

impl<'a> DeferredSymbolTracker<'a> {
    /// Creates a [`DeferredSymbolTracker`] backed by a borrowed [`Checker`].
    pub fn new(checker: &'a mut Checker, only_explicit_defer_dependency_imports: bool) -> Self {
        Self {
            backend: TrackerBackend::Borrowed(RefCell::new(checker)),
            only_explicit_defer_dependency_imports,
            imports: IndexMap::new(),
            explicitly_deferred_imports: FxHashMap::default(),
        }
    }

    /// Creates a [`DeferredSymbolTracker`] backed by `program`, acquiring the [`Checker`] only
    /// transiently during identifier lookup (never holding a `CheckerHandle` across calls).
    pub fn from_program(
        program: &'static Program,
        only_explicit_defer_dependency_imports: bool,
    ) -> Self {
        Self {
            backend: TrackerBackend::Program(program),
            only_explicit_defer_dependency_imports,
            imports: IndexMap::new(),
            explicitly_deferred_imports: FxHashMap::default(),
        }
    }

    /// Extracts all non-type-only imported local binding names from `import_decl`, initialized to
    /// `AssumeEager`.
    fn extract_imported_symbols(import_decl: P<Node>) -> SymbolMap {
        assert!(
            is_import_declaration(import_decl),
            "extract_imported_symbols expects an ImportDeclaration"
        );
        let mut symbol_map = IndexMap::new();

        let clause = import_decl
            .as_import_declaration()
            .import_clause()
            .expect("Provided import declaration doesn't have any symbols.");

        let ic = clause.as_import_clause();
        if ic.phase_modifier() == Kind::TypeKeyword {
            return symbol_map;
        }

        let mut recognized = false;
        if let Some(default_name) = ic.name() {
            symbol_map.insert(default_name.text().to_owned(), SymbolUsage::AssumeEager);
            recognized = true;
        }

        if let Some(bindings) = ic.named_bindings() {
            if is_named_imports(bindings) {
                for &element in bindings.as_named_imports().elements().nodes() {
                    let spec = element.as_import_specifier();
                    if !spec.is_type_only() {
                        symbol_map.insert(spec.name().text().to_owned(), SymbolUsage::AssumeEager);
                    }
                }
                recognized = true;
            } else if is_namespace_import(bindings) {
                symbol_map.insert(
                    bindings.as_namespace_import().name().text().to_owned(),
                    SymbolUsage::AssumeEager,
                );
                recognized = true;
            }
        }

        assert!(recognized, "Unrecognized import structure.");
        symbol_map
    }

    /// Retrieves `ImportDeclaration`s used in `@Component.deferredImports` of `class_decl` within
    /// `source_file` that cannot be removed because other symbols from the same import statement
    /// remain eagerly referenced.
    pub fn get_non_removable_deferred_imports(
        &self,
        source_file: P<SourceFile>,
        class_decl: &ClassDeclaration,
    ) -> Vec<P<Node>> {
        let Some(import_decls) = self.explicitly_deferred_imports.get(class_decl) else {
            return Vec::new();
        };

        import_decls
            .iter()
            .copied()
            .filter(|&decl| get_source_file(decl) == Some(source_file) && !self.can_defer(decl))
            .collect()
    }

    /// Marks `identifier` and its `import_decl` as a candidate for deferred loading.
    pub fn mark_as_deferrable_candidate(
        &mut self,
        identifier: P<Node>,
        import_decl: P<Node>,
        component_class_decl: &ClassDeclaration,
        is_explicitly_deferred: bool,
    ) {
        if self.only_explicit_defer_dependency_imports && !is_explicitly_deferred {
            return;
        }

        if is_explicitly_deferred {
            self.explicitly_deferred_imports
                .entry(component_class_decl.clone())
                .or_default()
                .push(import_decl);
        }

        if !self.imports.contains_key(&import_decl) {
            let extracted = Self::extract_imported_symbols(import_decl);
            self.imports.insert(import_decl, extracted);
        }

        let ident_name = identifier.text();
        let is_assume_eager = {
            let symbol_map = self.imports.get(&import_decl).expect("inserted above");
            let usage = symbol_map.get(ident_name).unwrap_or_else(|| {
                panic!(
                    "The '{ident_name}' identifier doesn't belong to the provided import declaration."
                )
            });
            matches!(usage, SymbolUsage::AssumeEager)
        };

        if is_assume_eager {
            let refs = self.lookup_identifiers_in_source_file(ident_name, import_decl);
            self.imports
                .get_mut(&import_decl)
                .expect("inserted above")
                .insert(ident_name.to_owned(), SymbolUsage::References(refs));
        }

        if let Some(SymbolUsage::References(identifiers)) = self
            .imports
            .get_mut(&import_decl)
            .and_then(|m| m.get_mut(ident_name))
        {
            identifiers.remove(&identifier);
        }
    }

    /// Returns `true` if every symbol in `import_decl` has zero remaining eager value references in
    /// its source file, making it safe to drop `import_decl` in favor of dynamic `import(...)`.
    pub fn can_defer(&self, import_decl: P<Node>) -> bool {
        let Some(symbols_map) = self.imports.get(&import_decl) else {
            return false;
        };

        for usage in symbols_map.values() {
            match usage {
                SymbolUsage::AssumeEager => return false,
                SymbolUsage::References(refs) if !refs.is_empty() => return false,
                SymbolUsage::References(_) => {}
            }
        }

        true
    }

    /// Returns the ordered set of `ImportDeclaration`s that can be safely removed from their source
    /// files and replaced with dynamic imports.
    pub fn get_deferrable_import_decls(&self) -> IndexSet<P<Node>> {
        self.imports
            .keys()
            .copied()
            .filter(|&decl| self.can_defer(decl))
            .collect()
    }

    /// Fast `O(imports_in_sf)` variant returning only the deferrable `ImportDeclaration`s belonging
    /// to `class_node`'s enclosing `SourceFile`, avoiding `O(N * D)` cross-program cloning.
    pub fn get_deferrable_import_decls_for_node(&self, class_node: P<Node>) -> Option<IndexSet<P<Node>>> {
        if self.imports.is_empty() {
            return None;
        }
        let sf = get_source_file(class_node)?;
        let mut out: Option<IndexSet<P<Node>>> = None;
        for &stmt in sf.statements().nodes() {
            if is_import_declaration(stmt) && self.can_defer(stmt) {
                out.get_or_insert_with(IndexSet::new).insert(stmt);
            }
        }
        out
    }

    fn lookup_identifiers_in_source_file(
        &self,
        name: &str,
        import_decl: P<Node>,
    ) -> FxHashSet<P<Node>> {
        let Some(sf) = get_source_file(import_decl) else {
            return FxHashSet::default();
        };

        let mut candidate_identifiers = Vec::new();
        collect_value_identifiers(sf.as_node(), name, import_decl, &mut candidate_identifiers);

        let mut results = FxHashSet::default();
        if candidate_identifiers.is_empty() {
            return results;
        }

        let mut remaining_for_checker: Vec<P<Node>> = Vec::new();
        if sf.symbol().is_some() {
            for &ident in &candidate_identifiers {
                // Declaration-name sites (`const Foo = ...`, `function Foo()`, `class Foo {}`,
                // parameter `Foo`) declare a binding rather than referencing `import { Foo }`.
                let is_decl_site = ident.parent().is_some_and(|p| {
                    matches!(
                        p.kind(),
                        Kind::VariableDeclaration
                            | Kind::FunctionDeclaration
                            | Kind::FunctionExpression
                            | Kind::ClassDeclaration
                            | Kind::ClassExpression
                            | Kind::Parameter
                            | Kind::BindingElement
                            | Kind::PropertyDeclaration
                            | Kind::MethodDeclaration
                            | Kind::GetAccessor
                            | Kind::SetAccessor
                            | Kind::EnumDeclaration
                            | Kind::ImportSpecifier
                            | Kind::ImportClause
                            | Kind::NamespaceImport
                    ) && p.name() == Some(ident)
                });
                if is_decl_site {
                    continue;
                }
                match crate::reflection::typescript::try_bound_direct_import_lookup(ident, false) {
                    Some(Some(imp)) => {
                        if imp.node == import_decl {
                            results.insert(ident);
                        }
                    }
                    Some(None) => {}
                    None => remaining_for_checker.push(ident),
                }
            }
        } else {
            remaining_for_checker = candidate_identifiers;
        }

        if remaining_for_checker.is_empty() {
            return results;
        }

        match &self.backend {
            TrackerBackend::Program(program) => {
                let mut checker = program.get_type_checker(&Context::default());
                filter_identifiers_for_import(
                    &mut checker,
                    &remaining_for_checker,
                    import_decl,
                    &mut results,
                );
            }
            TrackerBackend::Borrowed(cell) => {
                let mut checker = cell.borrow_mut();
                filter_identifiers_for_import(
                    &mut checker,
                    &remaining_for_checker,
                    import_decl,
                    &mut results,
                );
            }
        }

        results
    }
}

fn collect_value_identifiers(
    node: P<Node>,
    name: &str,
    _import_decl: P<Node>,
    out: &mut Vec<P<Node>>,
) {
    // Skip `ImportDeclaration`s (both `import_decl` itself and any other `import` statements, whose
    // specifiers belong to their own declaration rather than referencing `import_decl`) and
    // TypeScript type annotations (except `class ... extends Base`, which is an
    // `ExpressionWithTypeArguments` that survives in emitted JS).
    if is_import_declaration(node) || (is_type_node(node) && !is_class_extends_clause(node)) {
        return;
    }

    if is_identifier(node) && node.text() == name {
        out.push(node);
    }

    node.for_each_child(&mut |child| {
        collect_value_identifiers(child, name, _import_decl, out);
        false
    });
}

fn filter_identifiers_for_import(
    checker: &mut Checker,
    candidates: &[P<Node>],
    import_decl: P<Node>,
    results: &mut FxHashSet<P<Node>>,
) {
    for &ident in candidates {
        let Some(sym) = checker.get_symbol_at_location_exported(ident) else {
            continue;
        };
        if checker.is_unknown_symbol(sym) {
            continue;
        }
        let Some(&import_clause) = sym.declarations().first() else {
            continue;
        };
        if get_containing_import_declaration(import_clause) == Some(import_decl) {
            results.insert(ident);
        }
    }
}

fn is_class_extends_clause(node: P<Node>) -> bool {
    if !is_expression_with_type_arguments(node) {
        return false;
    }
    let Some(heritage_clause) = node.parent() else {
        return false;
    };
    if !is_heritage_clause(heritage_clause)
        || heritage_clause.as_heritage_clause().token() != Kind::ExtendsKeyword
    {
        return false;
    }
    heritage_clause
        .parent()
        .is_some_and(|p| is_class_declaration(p) || is_class_expression(p))
}
