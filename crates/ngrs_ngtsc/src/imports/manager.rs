//! Import generation, deduplication, aliasing, type-only vs value tracking, and AST
//! transformation (`ImportManager`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/import_manager/`.

use indexmap::{IndexMap, IndexSet};
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Kind, Node, NodeFactory, NodeFlags, SourceFile, TokenFlags, is_import_clause,
    is_import_declaration, is_import_equals_declaration, is_named_imports, is_namespace_import,
    is_string_literal,
};
use tsrs_core::P;
use tsrs_printer::EmitContext;

use super::core::ImportRewriter;
use super::patch_alias_reference_resolution::{
    AliasImportDeclaration, ReferencedAliasDeclarations,
};

/// A request to import a symbol (or namespace) from `export_module_specifier` into
/// `requested_file`.
///
/// Mirrors `ImportRequest<ts.SourceFile>` in
/// `@angular/compiler-cli/src/ngtsc/translator/src/api/import_generator.ts` and `import_manager.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRequest {
    /// Exported symbol name to import, or `None` for a namespace import (`import * as i0`).
    pub export_symbol_name: Option<String>,
    /// Module specifier to import from.
    pub export_module_specifier: String,
    /// Target [`SourceFile`] into which the import should be emitted/reused.
    pub requested_file: P<SourceFile>,
    /// Optional explicit local alias (`import { sym as alias }`), bypassing collision checks.
    pub unsafe_alias_override: Option<String>,
    /// Whether the returned AST reference is used in a TypeScript type position (`QualifiedName`
    /// `i0.Sym` rather than `PropertyAccessExpression` `i0.Sym`).
    pub as_type_reference: bool,
    /// Whether a newly generated import should be emitted with the `type` modifier (`import type` /
    /// `import { type Sym }`) unless also requested as a runtime value import in the same file.
    pub is_type_only: bool,
}

impl ImportRequest {
    /// Creates a value named-import request (`import { symbol } from 'specifier'`).
    pub fn named(
        requested_file: P<SourceFile>,
        export_module_specifier: impl Into<String>,
        export_symbol_name: impl Into<String>,
    ) -> Self {
        Self {
            export_symbol_name: Some(export_symbol_name.into()),
            export_module_specifier: export_module_specifier.into(),
            requested_file,
            unsafe_alias_override: None,
            as_type_reference: false,
            is_type_only: false,
        }
    }

    /// Creates a namespace-import request (`import * as i0 from 'specifier'`).
    pub fn namespace(
        requested_file: P<SourceFile>,
        export_module_specifier: impl Into<String>,
    ) -> Self {
        Self {
            export_symbol_name: None,
            export_module_specifier: export_module_specifier.into(),
            requested_file,
            unsafe_alias_override: None,
            as_type_reference: false,
            is_type_only: false,
        }
    }

    /// Creates a type-only named-import request (`import { type symbol } from 'specifier'`,
    /// emitting a type-position reference).
    pub fn type_only(
        requested_file: P<SourceFile>,
        export_module_specifier: impl Into<String>,
        export_symbol_name: impl Into<String>,
    ) -> Self {
        Self {
            export_symbol_name: Some(export_symbol_name.into()),
            export_module_specifier: export_module_specifier.into(),
            requested_file,
            unsafe_alias_override: None,
            as_type_reference: true,
            is_type_only: true,
        }
    }

    /// Sets `unsafe_alias_override` on this request.
    #[must_use]
    pub fn with_unsafe_alias(mut self, alias: impl Into<String>) -> Self {
        self.unsafe_alias_override = Some(alias.into());
        self
    }

    /// Marks the returned AST reference as a type-position reference (`QualifiedName` when
    /// namespaced).
    #[must_use]
    pub const fn as_type_reference(mut self, value: bool) -> Self {
        self.as_type_reference = value;
        self
    }

    /// Marks whether a newly generated import should carry the `type` modifier unless promoted to a
    /// value import.
    #[must_use]
    pub const fn with_type_only(mut self, value: bool) -> Self {
        self.is_type_only = value;
        self
    }
}

/// Trait abstracting `ImportGenerator<ts.SourceFile, ts.Node>`.
pub trait ImportGenerator {
    /// Registers `request` and returns an AST node (`Identifier`, `PropertyAccessExpression`, or
    /// `QualifiedName`) referring to the imported symbol/namespace.
    fn add_import(&mut self, request: ImportRequest) -> P<Node>;
}

/// Configuration for [`ImportManager`].
///
/// Mirrors `ImportManagerConfig` in `import_manager.ts`.
pub struct ImportManagerConfig {
    /// Custom unique-identifier generator returning `Some(unique_identifier)` on collision or
    /// `None` if `base_name` is already unique in `file`. When `None`, the built-in AST identifier
    /// collision tracker is used.
    pub generate_unique_identifier: Option<Box<dyn FnMut(P<SourceFile>, &str, &NodeFactory) -> Option<P<Node>>>>,
    /// Predicate deciding whether new string-literal module specifiers in `file` use single quotes.
    pub should_use_single_quotes: Box<dyn Fn(P<SourceFile>) -> bool>,
    /// Optional [`ImportRewriter`] applied to symbol names, module specifiers, and namespace names.
    pub rewriter: Option<Box<dyn ImportRewriter>>,
    /// Prefix for generated namespace imports (defaults to `"i"`, yielding `i0`, `i1`, ...).
    pub namespace_import_prefix: String,
    /// Disables reusing or appending to existing `ImportDeclaration`s in the original `SourceFile`.
    pub disable_original_source_file_reuse: bool,
    /// Forces all newly generated imports to be namespace imports (`import * as i0 from '...'`).
    pub force_generate_namespaces_for_new_imports: bool,
}

impl Default for ImportManagerConfig {
    fn default() -> Self {
        Self {
            generate_unique_identifier: None,
            should_use_single_quotes: Box::new(|_| false),
            rewriter: None,
            namespace_import_prefix: "i".to_owned(),
            disable_original_source_file_reuse: false,
            force_generate_namespaces_for_new_imports: false,
        }
    }
}

impl ImportManagerConfig {
    /// Preset configuration forcing namespace imports (`import * as i0`) with no original
    /// source-file import reuse.
    ///
    /// Mirrors `presetImportManagerForceNamespaceImports` in `import_manager.ts`.
    pub fn force_namespace_imports() -> Self {
        Self {
            disable_original_source_file_reuse: true,
            force_generate_namespaces_for_new_imports: true,
            ..Self::default()
        }
    }

    /// Attaches an [`ImportRewriter`] to this configuration.
    #[must_use]
    pub fn with_rewriter(mut self, rewriter: impl ImportRewriter + 'static) -> Self {
        self.rewriter = Some(Box::new(rewriter));
        self
    }

    /// Configures single-quote emission for module specifiers.
    #[must_use]
    pub fn with_single_quotes(mut self, use_single_quotes: bool) -> Self {
        self.should_use_single_quotes = Box::new(move |_| use_single_quotes);
        self
    }
}

#[derive(Debug, Clone, Copy)]
enum GeneratedImportRef {
    Direct(P<Node>),
    Namespaced(P<Node>, P<Node>),
}

#[derive(Debug, Clone)]
struct PendingNamedSpecifier {
    is_type_only: bool,
    property_name: Option<P<Node>>,
    name: P<Node>,
    exported_name: String,
}

#[derive(Debug, Clone)]
struct PendingNamespaceImport {
    node: P<Node>,
    is_type_only: bool,
}

#[derive(Default)]
#[allow(clippy::struct_field_names)]
struct FileNewImports {
    namespace_imports: IndexMap<String, PendingNamespaceImport>,
    named_imports: IndexMap<String, Vec<PendingNamedSpecifier>>,
    side_effect_imports: IndexSet<String>,
}

#[derive(Debug, Clone)]
struct AppendedImportSymbol {
    property_name: P<Node>,
    file_unique_alias: Option<P<Node>>,
    is_type_only: bool,
}

#[derive(Default)]
struct ScannedFileIdentifiers {
    binding_names: FxHashSet<String>,
    all_names: FxHashSet<String>,
}

#[derive(Default)]
struct UniqueIdentifierTracker {
    parsed_identifiers_per_file: FxHashMap<P<SourceFile>, ScannedFileIdentifiers>,
    generated_identifiers: FxHashSet<(String, String)>,
}

impl UniqueIdentifierTracker {
    fn ensure_file_scanned(&mut self, sf: P<SourceFile>) {
        if self.parsed_identifiers_per_file.contains_key(&sf) {
            return;
        }
        let mut scanned = ScannedFileIdentifiers::default();
        collect_file_identifiers(sf.as_node(), &mut scanned);
        self.parsed_identifiers_per_file.insert(sf, scanned);
    }

    fn generate(
        &mut self,
        sf: P<SourceFile>,
        symbol_name: &str,
        factory: &NodeFactory,
    ) -> Option<P<Node>> {
        self.ensure_file_scanned(sf);
        let file_name = sf.file_name().to_owned();
        let parsed = self
            .parsed_identifiers_per_file
            .get(&sf)
            .expect("scanned above");

        if !parsed.binding_names.contains(symbol_name)
            && !self
                .generated_identifiers
                .contains(&(file_name.clone(), symbol_name.to_owned()))
        {
            self.generated_identifiers
                .insert((file_name, symbol_name.to_owned()));
            return None;
        }

        let mut counter = 1usize;
        let unique_name = loop {
            let candidate = format!("{symbol_name}_{counter}");
            counter += 1;
            if !parsed.all_names.contains(&candidate)
                && !self
                    .generated_identifiers
                    .contains(&(file_name.clone(), candidate.clone()))
            {
                break candidate;
            }
        };

        self.generated_identifiers
            .insert((file_name, unique_name.clone()));
        Some(factory.new_identifier(factory.alloc_text(&unique_name)))
    }
}

fn collect_file_identifiers(node: P<Node>, out: &mut ScannedFileIdentifiers) {
    match node.kind() {
        Kind::Identifier => {
            let text = node.text().to_owned();
            out.all_names.insert(text.clone());
            if !node.parent().is_some_and(|p| is_non_binding_name(node, p)) {
                out.binding_names.insert(text);
            }
        }
        Kind::PrivateIdentifier
        | Kind::StringLiteral
        | Kind::NumericLiteral
        | Kind::BigIntLiteral
        | Kind::NoSubstitutionTemplateLiteral => {
            let text = node.text().to_owned();
            out.all_names.insert(text.clone());
            out.binding_names.insert(text);
        }
        Kind::ExportDeclaration if node.as_export_declaration().module_specifier().is_some() => {
            node.for_each_child(&mut |child| {
                collect_all_identifiers(child, &mut out.all_names);
                false
            });
            return;
        }
        _ => {}
    }
    node.for_each_child(&mut |child| {
        collect_file_identifiers(child, out);
        false
    });
}

fn collect_all_identifiers(node: P<Node>, out: &mut FxHashSet<String>) {
    match node.kind() {
        Kind::Identifier
        | Kind::PrivateIdentifier
        | Kind::StringLiteral
        | Kind::NumericLiteral
        | Kind::BigIntLiteral
        | Kind::NoSubstitutionTemplateLiteral => {
            out.insert(node.text().to_owned());
        }
        _ => {}
    }
    node.for_each_child(&mut |child| {
        collect_all_identifiers(child, out);
        false
    });
}

fn is_non_binding_name(node: P<Node>, parent: P<Node>) -> bool {
    match parent.kind() {
        Kind::QualifiedName => parent.as_qualified_name().right() == node,
        Kind::BindingElement => parent.as_binding_element().property_name() == Some(node),
        Kind::ImportSpecifier => parent.as_import_specifier().property_name() == Some(node),
        Kind::ExportSpecifier => {
            let es = parent.as_export_specifier();
            es.property_name().is_some() && es.name() == node
        }
        Kind::LabeledStatement => parent.as_labeled_statement().label() == node,
        Kind::BreakStatement => parent.as_break_statement().label() == Some(node),
        Kind::ContinueStatement => parent.as_continue_statement().label() == Some(node),
        Kind::PropertyAccessExpression => {
            parent.as_property_access_expression().name() == node
        }
        Kind::PropertyAssignment => parent.as_property_assignment().name() == node,
        Kind::PropertyDeclaration => parent.as_property_declaration().name() == node,
        Kind::PropertySignature => parent.as_property_signature_declaration().name() == node,
        Kind::MethodDeclaration => parent.as_method_declaration().name() == node,
        Kind::MethodSignature => parent.as_method_signature_declaration().name() == node,
        Kind::GetAccessor => parent.as_get_accessor_declaration().name() == node,
        Kind::SetAccessor => parent.as_set_accessor_declaration().name() == node,
        Kind::EnumMember => parent.as_enum_member().name() == node,
        Kind::NamedTupleMember => parent.as_named_tuple_member().name() == node,
        Kind::JsxAttribute => parent.as_jsx_attribute().name() == node,
        _ => false,
    }
}

/// Finalized import edits computed by [`ImportManager::finalize`].
#[derive(Debug, Clone)]
pub struct FinalizedImports {
    /// File names of [`SourceFile`]s whose import declarations changed.
    pub affected_files: FxHashSet<String>,
    /// Existing `NamedImports` AST nodes mapped to their updated `NamedImports` replacements.
    pub updated_imports: IndexMap<P<Node>, P<Node>>,
    /// Newly synthesized `ImportDeclaration` AST nodes per file name.
    pub new_imports: IndexMap<String, Vec<P<Node>>>,
    /// Original `ImportSpecifier` / `NamespaceImport` / `ImportClause` nodes reused in value
    /// positions.
    pub reused_original_alias_declarations: FxHashSet<AliasImportDeclaration>,
    /// Existing `ImportDeclaration` AST nodes whose specifiers were all removed.
    pub deleted_imports: FxHashSet<P<Node>>,
}

/// Manages named imports, namespace imports (`i0`, `i1`, ...), side-effect imports, import
/// removal, existing source-file import reuse, and type-only vs value import emission per
/// [`SourceFile`].
///
/// Mirrors `ImportManager` in
/// `@angular/compiler-cli/src/ngtsc/translator/src/import_manager/import_manager.ts`.
pub struct ImportManager {
    config: ImportManagerConfig,
    factory: NodeFactory,
    new_imports: IndexMap<P<SourceFile>, FileNewImports>,
    removed_imports: IndexMap<P<SourceFile>, IndexMap<String, FxHashSet<String>>>,
    next_unique_index: usize,
    unique_tracker: UniqueIdentifierTracker,
    updated_existing_imports: IndexMap<P<Node>, Vec<AppendedImportSymbol>>,
    reused_alias_declarations: FxHashSet<AliasImportDeclaration>,
    direct_reuse_cache: FxHashMap<String, GeneratedImportRef>,
    /// Keyed by `(file_name, module_specifier)` so namespace imports are never shared across
    /// distinct files!
    namespace_import_reuse_cache: FxHashMap<(String, String), P<Node>>,
}

impl Default for ImportManager {
    fn default() -> Self {
        Self::new(ImportManagerConfig::default())
    }
}

impl ImportManager {
    /// Creates a new [`ImportManager`] with `config`.
    pub fn new(config: ImportManagerConfig) -> Self {
        Self::with_factory(config, NodeFactory::default())
    }

    /// Returns `true` if no import additions, removals, or updates have been recorded yet.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.new_imports.is_empty()
            && self.removed_imports.is_empty()
            && self.updated_existing_imports.is_empty()
    }

    /// Creates a new [`ImportManager`] using a specific [`NodeFactory`].
    pub fn with_factory(config: ImportManagerConfig, factory: NodeFactory) -> Self {
        Self {
            config,
            factory,
            new_imports: IndexMap::new(),
            removed_imports: IndexMap::new(),
            next_unique_index: 0,
            unique_tracker: UniqueIdentifierTracker::default(),
            updated_existing_imports: IndexMap::new(),
            reused_alias_declarations: FxHashSet::default(),
            direct_reuse_cache: FxHashMap::default(),
            namespace_import_reuse_cache: FxHashMap::default(),
        }
    }

    /// Returns a reference to the underlying [`NodeFactory`].
    #[inline]
    pub fn factory(&self) -> &NodeFactory {
        &self.factory
    }

    /// Adds a side-effect import (`import 'moduleSpecifier';`) to `requested_file`.
    pub fn add_side_effect_import(
        &mut self,
        requested_file: P<SourceFile>,
        module_specifier: &str,
    ) {
        let rewritten = if let Some(rewriter) = &self.config.rewriter {
            rewriter.rewrite_specifier(module_specifier, requested_file.file_name())
        } else {
            module_specifier.to_owned()
        };

        self.new_imports
            .entry(requested_file)
            .or_default()
            .side_effect_imports
            .insert(rewritten);
    }

    /// Convenience helper to add a value named import (`import { symbol } from 'module'`) or
    /// namespace import (`symbol == None`).
    pub fn add_named_import(
        &mut self,
        requested_file: P<SourceFile>,
        module_specifier: &str,
        symbol_name: &str,
    ) -> P<Node> {
        self.add_import(ImportRequest::named(
            requested_file,
            module_specifier,
            symbol_name,
        ))
    }

    /// Convenience helper to add a namespace import (`import * as i0 from 'module'`).
    pub fn add_namespace_import(
        &mut self,
        requested_file: P<SourceFile>,
        module_specifier: &str,
    ) -> P<Node> {
        self.add_import(ImportRequest::namespace(requested_file, module_specifier))
    }

    /// Convenience helper to add a type-only import (`import { type symbol } from 'module'`).
    pub fn add_type_only_import(
        &mut self,
        requested_file: P<SourceFile>,
        module_specifier: &str,
        symbol_name: &str,
    ) -> P<Node> {
        self.add_import(ImportRequest::type_only(
            requested_file,
            module_specifier,
            symbol_name,
        ))
    }

    /// Adds an import according to `request` and returns a TypeScript expression/type name
    /// (`Identifier`, `PropertyAccessExpression`, or `QualifiedName` when
    /// `request.as_type_reference` is `true`).
    pub fn add_import(&mut self, mut request: ImportRequest) -> P<Node> {
        if let Some(rewriter) = &self.config.rewriter {
            if let Some(sym) = &request.export_symbol_name {
                request.export_symbol_name =
                    Some(rewriter.rewrite_symbol(sym, &request.export_module_specifier));
            }
            request.export_module_specifier = rewriter.rewrite_specifier(
                &request.export_module_specifier,
                request.requested_file.file_name(),
            );
        }

        // Remove newly-added value imports from `removed_imports`.
        if let Some(sym) = &request.export_symbol_name
            && !request.as_type_reference
            && !request.is_type_only
            && let Some(file_map) = self.removed_imports.get_mut(&request.requested_file)
            && let Some(symbols) = file_map.get_mut(&request.export_module_specifier)
        {
            symbols.remove(sym.as_str());
        }

        // Promote any previously generated type-only import to a value import when requested as a value!
        if !request.is_type_only {
            self.promote_to_value_import(&request);
        }

        if let Some(reused) = self.attempt_to_reuse_generated_imports(&request) {
            return self.create_import_reference(request.as_type_reference, reused);
        }

        let generated = self.generate_new_import(&request);
        self.capture_generated_import(&request, generated);
        self.create_import_reference(request.as_type_reference, generated)
    }

    /// Marks all imported symbols with exported name `export_symbol_name` from `module_specifier`
    /// in `requested_file` for removal (undone if a subsequent value [`Self::add_import`] imports
    /// the same symbol).
    pub fn remove_import(
        &mut self,
        requested_file: P<SourceFile>,
        export_symbol_name: &str,
        module_specifier: &str,
    ) {
        self.removed_imports
            .entry(requested_file)
            .or_default()
            .entry(module_specifier.to_owned())
            .or_default()
            .insert(export_symbol_name.to_owned());
    }

    /// Fast path for `ReferenceEmitEnvironment::reference_external_symbol`: returns the rendered
    /// expression string (`"i0.Sym"` or `"Sym"`) directly, avoiding intermediate `ImportRequest`
    /// and `PropertyAccessExpression` AST allocations when generating namespace imports in an
    /// empty `.ngtypecheck.ts` shim file.
    pub fn add_value_import_expr_str(
        &mut self,
        requested_file: P<SourceFile>,
        module_specifier: &str,
        symbol_name: &str,
    ) -> String {
        if self.config.force_generate_namespaces_for_new_imports
            && self.config.rewriter.is_none()
            && requested_file.text().is_empty()
            && self.removed_imports.is_empty()
            && self.updated_existing_imports.is_empty()
        {
            if let Some(file_imports) = self.new_imports.get_mut(&requested_file)
                && let Some(ns) = file_imports.namespace_imports.get_mut(module_specifier)
            {
                ns.is_type_only = false;
                let ns_text = ns.node.as_namespace_import().name().text();
                let mut out = String::with_capacity(ns_text.len() + 1 + symbol_name.len());
                out.push_str(ns_text);
                out.push('.');
                out.push_str(symbol_name);
                return out;
            }

            let index = self.next_unique_index;
            self.next_unique_index += 1;
            let namespace_import_name =
                format!("{}{index}", self.config.namespace_import_prefix);
            let ns_ident = self
                .generate_unique_identifier(requested_file, &namespace_import_name)
                .unwrap_or_else(|| {
                    self.factory
                        .new_identifier(self.factory.alloc_text(&namespace_import_name))
                });
            let ns_text = ns_ident.text().to_owned();
            let namespace_import = self.factory.new_namespace_import(ns_ident);

            self.new_imports
                .entry(requested_file)
                .or_default()
                .namespace_imports
                .insert(
                    module_specifier.to_owned(),
                    PendingNamespaceImport {
                        node: namespace_import,
                        is_type_only: false,
                    },
                );
            self.namespace_import_reuse_cache.insert(
                (
                    requested_file.file_name().to_owned(),
                    module_specifier.to_owned(),
                ),
                ns_ident,
            );

            let mut out = String::with_capacity(ns_text.len() + 1 + symbol_name.len());
            out.push_str(&ns_text);
            out.push('.');
            out.push_str(symbol_name);
            return out;
        }

        let import_result = self.add_import(ImportRequest::named(
            requested_file,
            module_specifier,
            symbol_name,
        ));
        if tsrs_ast::is_identifier(import_result) {
            import_result.text().to_owned()
        } else if tsrs_ast::is_property_access_expression(import_result) {
            let pa = import_result.as_property_access_expression();
            let lhs = pa.expression();
            assert!(
                tsrs_ast::is_identifier(lhs),
                "Unexpected non-identifier receiver in import property access"
            );
            format!("{}.{}", lhs.text(), pa.name().text())
        } else {
            panic!(
                "Unexpected value returned by ImportManager: {:?}",
                import_result.kind()
            );
        }
    }

    /// Directly renders newly generated side-effect and namespace imports for a fresh file (such as
    /// `.ngtypecheck.ts`) into `out` without allocating `ImportDeclaration` AST nodes or spawning
    /// `tsrs_printer::Printer` instances. Returns `false` if named imports, updated imports, or
    /// deleted imports require the full [`Self::finalize`] AST printer path.
    pub fn try_render_fresh_file_imports(
        &self,
        source_file: P<SourceFile>,
        out: &mut String,
    ) -> bool {
        if !self.updated_existing_imports.is_empty() || !self.removed_imports.is_empty() {
            return false;
        }
        let Some(file_imports) = self.new_imports.get(&source_file) else {
            return true;
        };
        if !file_imports.named_imports.is_empty() {
            return false;
        }
        // Bail out to full `tsrs_printer` if any module specifier contains characters needing
        // escape handling beyond simple quotes.
        let has_special_chars = |s: &str| {
            s.bytes()
                .any(|b| b < 0x20 || b == b'\\' || b == b'\'' || b == b'"' || b >= 0x7F)
        };
        if file_imports
            .side_effect_imports
            .iter()
            .any(|m| has_special_chars(m))
            || file_imports
                .namespace_imports
                .keys()
                .any(|m| has_special_chars(m))
        {
            return false;
        }

        let single_quote = (self.config.should_use_single_quotes)(source_file);
        let q = if single_quote { '\'' } else { '"' };
        let mut first = true;

        for module_name in &file_imports.side_effect_imports {
            if !first {
                out.push('\n');
            }
            first = false;
            out.push_str("import \"");
            out.push_str(module_name);
            out.push_str("\";");
        }

        for (module_name, ns_import) in &file_imports.namespace_imports {
            if !first {
                out.push('\n');
            }
            first = false;
            if ns_import.is_type_only {
                out.push_str("import type * as ");
            } else {
                out.push_str("import * as ");
            }
            out.push_str(ns_import.node.as_namespace_import().name().text());
            out.push_str(" from ");
            out.push(q);
            out.push_str(module_name);
            out.push(q);
            out.push(';');
        }

        true
    }

    /// Finalizes all pending import additions, updates, reuse records, and deletions across all
    /// affected [`SourceFile`]s.
    pub fn finalize(&self) -> FinalizedImports {
        let mut affected_files = FxHashSet::default();
        let mut updated_imports = IndexMap::new();
        let mut new_imports: IndexMap<String, Vec<P<Node>>> = IndexMap::new();
        let mut deleted_imports = FxHashSet::default();

        // 1. Update original source file imports that received appended symbols.
        for (&import_decl, appended) in &self.updated_existing_imports {
            let Some(source_file) = tsrs_ast::get_source_file_of_node(import_decl) else {
                continue;
            };
            let Some(clause) = import_decl.as_import_declaration().import_clause() else {
                continue;
            };
            let Some(named_bindings) = clause.as_import_clause().named_bindings() else {
                continue;
            };
            if !is_named_imports(named_bindings) {
                continue;
            }
            let module_name = import_decl.as_import_declaration().module_specifier().text();

            let mut new_elements: Vec<P<Node>> =
                named_bindings.as_named_imports().elements().nodes().to_vec();
            for item in appended {
                let spec = self.factory.new_import_specifier(
                    item.is_type_only,
                    item.file_unique_alias.map(|_| item.property_name),
                    item.file_unique_alias.unwrap_or(item.property_name),
                );
                new_elements.push(spec);
            }
            new_elements
                .retain(|&spec| self.can_add_specifier(source_file, module_name, spec));

            affected_files.insert(source_file.file_name().to_owned());
            if new_elements.is_empty() {
                deleted_imports.insert(import_decl);
            } else {
                let updated_named = self
                    .factory
                    .update_named_imports(named_bindings, self.factory.new_node_list(new_elements));
                updated_imports.insert(named_bindings, updated_named);
            }
        }

        // 2. Process `removed_imports` on untouched original source file import declarations.
        for (&source_file, remove_map) in &self.removed_imports {
            if remove_map.is_empty() {
                continue;
            }

            for &node in source_file.statements().nodes() {
                if !is_import_declaration(node)
                    || self.updated_existing_imports.contains_key(&node)
                    || deleted_imports.contains(&node)
                {
                    continue;
                }
                let Some(clause) = node.as_import_declaration().import_clause() else {
                    continue;
                };
                let Some(named_bindings) = clause.as_import_clause().named_bindings() else {
                    continue;
                };
                if !is_named_imports(named_bindings) {
                    continue;
                }

                let module_name = node.as_import_declaration().module_specifier().text();
                let orig_elements = named_bindings.as_named_imports().elements().nodes();
                let filtered: Vec<P<Node>> = orig_elements
                    .iter()
                    .copied()
                    .filter(|&spec| self.can_add_specifier(source_file, module_name, spec))
                    .collect();

                if filtered.is_empty() {
                    affected_files.insert(source_file.file_name().to_owned());
                    deleted_imports.insert(node);
                } else if filtered.len() != orig_elements.len() {
                    affected_files.insert(source_file.file_name().to_owned());
                    let updated_named = self
                        .factory
                        .update_named_imports(named_bindings, self.factory.new_node_list(filtered));
                    updated_imports.insert(named_bindings, updated_named);
                }
            }
        }

        // 3. Emit newly synthesized side-effect, namespace, and named imports.
        let mut add_new_import = |file_name: &str, import_decl: P<Node>| {
            affected_files.insert(file_name.to_owned());
            new_imports
                .entry(file_name.to_owned())
                .or_default()
                .push(import_decl);
        };
        for (&source_file, file_imports) in &self.new_imports {
            let use_single_quotes = (self.config.should_use_single_quotes)(source_file);
            let quote_flags = if use_single_quotes {
                TokenFlags::SingleQuote
            } else {
                TokenFlags::None
            };
            let file_name = source_file.file_name();

            for module_name in &file_imports.side_effect_imports {
                let mod_lit = self.factory.new_string_literal(
                    self.factory.alloc_text(module_name),
                    TokenFlags::None,
                );
                let decl = self.factory.new_import_declaration(None, None, mod_lit, None);
                add_new_import(file_name, decl);
            }

            for (module_name, ns_import) in &file_imports.namespace_imports {
                let phase_modifier = if ns_import.is_type_only {
                    Kind::TypeKeyword
                } else {
                    Kind::Unknown
                };
                let clause = self
                    .factory
                    .new_import_clause(phase_modifier, None, Some(ns_import.node));
                let mod_lit = self.factory.new_string_literal(
                    self.factory.alloc_text(module_name),
                    quote_flags,
                );
                let decl = self
                    .factory
                    .new_import_declaration(None, Some(clause), mod_lit, None);
                add_new_import(file_name, decl);
            }

            for (module_name, specifiers) in &file_imports.named_imports {
                let kept: Vec<&PendingNamedSpecifier> = specifiers
                    .iter()
                    .filter(|s| {
                        self.can_add_exported_name(source_file, module_name, &s.exported_name)
                    })
                    .collect();

                if kept.is_empty() {
                    continue;
                }

                // If every specifier in this new declaration is type-only, emit `import type { ... }`;
                // otherwise emit a value import with individual `type` modifiers on type-only specifiers.
                let all_type_only = kept.iter().all(|s| s.is_type_only);
                let phase_modifier = if all_type_only {
                    Kind::TypeKeyword
                } else {
                    Kind::Unknown
                };
                let spec_nodes: Vec<P<Node>> = kept
                    .iter()
                    .map(|s| {
                        self.factory.new_import_specifier(
                            !all_type_only && s.is_type_only,
                            s.property_name,
                            s.name,
                        )
                    })
                    .collect();

                let named = self
                    .factory
                    .new_named_imports(self.factory.new_node_list(spec_nodes));
                let clause =
                    self.factory
                        .new_import_clause(phase_modifier, None, Some(named));
                let mod_lit = self.factory.new_string_literal(
                    self.factory.alloc_text(module_name),
                    quote_flags,
                );
                let decl = self
                    .factory
                    .new_import_declaration(None, Some(clause), mod_lit, None);
                add_new_import(file_name, decl);
            }
        }

        FinalizedImports {
            affected_files,
            updated_imports,
            new_imports,
            reused_original_alias_declarations: self.reused_alias_declarations.clone(),
            deleted_imports,
        }
    }

    /// Applies finalized import edits (and optional `extra_statements_after_imports`) to `file`,
    /// returning the updated [`SourceFile`].
    pub fn transform_ts_file(
        &self,
        file: P<SourceFile>,
        extra_statements_after_imports: &[P<Node>],
    ) -> P<SourceFile> {
        let mut referenced = ReferencedAliasDeclarations::new();
        self.transform_ts_file_with_aliases(file, extra_statements_after_imports, &mut referenced, None)
    }

    /// Applies finalized import edits to `file`, recording any reused alias declarations into
    /// `referenced_aliases` and optionally updating original-node links on `emit_context`.
    pub fn transform_ts_file_with_aliases(
        &self,
        file: P<SourceFile>,
        extra_statements_after_imports: &[P<Node>],
        referenced_aliases: &mut ReferencedAliasDeclarations,
        emit_context: Option<P<EmitContext>>,
    ) -> P<SourceFile> {
        let finalized = self.finalize();
        referenced_aliases.extend(finalized.reused_original_alias_declarations.iter().copied());

        if !finalized.affected_files.contains(file.file_name())
            && extra_statements_after_imports.is_empty()
        {
            return file;
        }

        let factory = match emit_context {
            Some(ctx) => ctx.factory.as_node_factory().clone(),
            None => self.factory.clone(),
        };

        let mut existing_imports = Vec::new();
        let mut body = Vec::new();

        for &stmt in file.statements().nodes() {
            if finalized.deleted_imports.contains(&stmt) {
                continue;
            }

            let visited_stmt = if is_import_declaration(stmt)
                && let Some(clause) = stmt.as_import_declaration().import_clause()
                && is_import_clause(clause)
                && let Some(named_bindings) = clause.as_import_clause().named_bindings()
                && is_named_imports(named_bindings)
                && let Some(&replacement_named) = finalized.updated_imports.get(&named_bindings)
            {
                let ic = clause.as_import_clause();
                let new_clause = factory.update_import_clause(
                    clause,
                    ic.phase_modifier(),
                    ic.name(),
                    Some(replacement_named),
                );
                let id = stmt.as_import_declaration();
                factory.update_import_declaration(
                    stmt,
                    id.modifiers(),
                    Some(new_clause),
                    id.module_specifier(),
                    id.attributes(),
                )
            } else {
                stmt
            };

            if is_import_statement(visited_stmt) {
                existing_imports.push(visited_stmt);
            } else {
                body.push(visited_stmt);
            }
        }

        let file_new_imports = finalized
            .new_imports
            .get(file.file_name())
            .map_or(&[][..], Vec::as_slice);

        let mut combined = Vec::with_capacity(
            existing_imports.len()
                + file_new_imports.len()
                + extra_statements_after_imports.len()
                + body.len(),
        );
        combined.extend(existing_imports);
        combined.extend_from_slice(file_new_imports);
        combined.extend_from_slice(extra_statements_after_imports);
        combined.extend(body);

        factory
            .update_source_file(
                file.as_node(),
                factory.new_node_list(combined),
                file.end_of_file_token,
            )
            .as_source_file_p()
    }

    fn promote_to_value_import(&mut self, request: &ImportRequest) {
        let Some(file_imports) = self.new_imports.get_mut(&request.requested_file) else {
            return;
        };

        if let Some(ns) = file_imports
            .namespace_imports
            .get_mut(&request.export_module_specifier)
        {
            ns.is_type_only = false;
        }

        if let Some(sym_name) = &request.export_symbol_name
            && let Some(specs) = file_imports
                .named_imports
                .get_mut(&request.export_module_specifier)
        {
            for spec in specs {
                if spec.exported_name == *sym_name {
                    spec.is_type_only = false;
                }
            }
        }

        if let Some(sym_name) = &request.export_symbol_name {
            for items in self.updated_existing_imports.values_mut() {
                for item in items {
                    if item.property_name.text() == sym_name.as_str() {
                        item.is_type_only = false;
                    }
                }
            }
        }
    }

    fn attempt_to_reuse_generated_imports(
        &self,
        request: &ImportRequest,
    ) -> Option<GeneratedImportRef> {
        let hash = hash_import_request(request);
        if let Some(&existing) = self.direct_reuse_cache.get(&hash) {
            return Some(existing);
        }

        let ns_key = (
            request.requested_file.file_name().to_owned(),
            request.export_module_specifier.clone(),
        );
        let ns_ident = *self.namespace_import_reuse_cache.get(&ns_key)?;

        match &request.export_symbol_name {
            None => Some(GeneratedImportRef::Direct(ns_ident)),
            Some(sym) => {
                let sym_ident = self.factory.new_identifier(self.factory.alloc_text(sym));
                Some(GeneratedImportRef::Namespaced(ns_ident, sym_ident))
            }
        }
    }

    fn capture_generated_import(&mut self, request: &ImportRequest, generated: GeneratedImportRef) {
        self.direct_reuse_cache
            .insert(hash_import_request(request), generated);

        if request.export_symbol_name.is_none()
            && let GeneratedImportRef::Direct(ns_ident) = generated
        {
            self.namespace_import_reuse_cache.insert(
                (
                    request.requested_file.file_name().to_owned(),
                    request.export_module_specifier.clone(),
                ),
                ns_ident,
            );
        }
    }

    fn generate_new_import(&mut self, request: &ImportRequest) -> GeneratedImportRef {
        let source_file = request.requested_file;

        if !self.config.disable_original_source_file_reuse
            && let Some(reused) = self.attempt_to_reuse_existing_source_file_imports(request)
        {
            return reused;
        }

        // Namespace import requested or forced.
        if request.export_symbol_name.is_none()
            || self.config.force_generate_namespaces_for_new_imports
        {
            let index = self.next_unique_index;
            self.next_unique_index += 1;
            let mut namespace_import_name =
                format!("{}{index}", self.config.namespace_import_prefix);

            if let Some(rewriter) = &self.config.rewriter {
                namespace_import_name = rewriter.rewrite_namespace_import_identifier(
                    &namespace_import_name,
                    &request.export_module_specifier,
                );
            }

            let ns_ident = self
                .generate_unique_identifier(source_file, &namespace_import_name)
                .unwrap_or_else(|| {
                    self.factory
                        .new_identifier(self.factory.alloc_text(&namespace_import_name))
                });
            let namespace_import = self.factory.new_namespace_import(ns_ident);

            self.new_imports
                .entry(source_file)
                .or_default()
                .namespace_imports
                .insert(
                    request.export_module_specifier.clone(),
                    PendingNamespaceImport {
                        node: namespace_import,
                        is_type_only: request.is_type_only,
                    },
                );

            // Capture bare namespace import for reuse by subsequent symbol requests from the same module.
            let ns_only_req = ImportRequest {
                export_symbol_name: None,
                export_module_specifier: request.export_module_specifier.clone(),
                requested_file: source_file,
                unsafe_alias_override: None,
                as_type_reference: request.as_type_reference,
                is_type_only: request.is_type_only,
            };
            self.capture_generated_import(&ns_only_req, GeneratedImportRef::Direct(ns_ident));

            if let Some(sym) = &request.export_symbol_name {
                let sym_ident = self.factory.new_identifier(self.factory.alloc_text(sym));
                return GeneratedImportRef::Namespaced(ns_ident, sym_ident);
            }
            return GeneratedImportRef::Direct(ns_ident);
        }

        let symbol_str = request
            .export_symbol_name
            .as_deref()
            .expect("checked above");
        let export_symbol_ident = self
            .factory
            .new_identifier(self.factory.alloc_text(symbol_str));

        let file_unique_name = if request.unsafe_alias_override.is_some() {
            None
        } else {
            self.generate_unique_identifier(source_file, symbol_str)
        };

        let (needs_alias, specifier_name) = if let Some(override_alias) =
            &request.unsafe_alias_override
        {
            (
                true,
                self.factory
                    .new_identifier(self.factory.alloc_text(override_alias)),
            )
        } else if let Some(unique_ident) = file_unique_name {
            (true, unique_ident)
        } else {
            (false, export_symbol_ident)
        };

        self.new_imports
            .entry(source_file)
            .or_default()
            .named_imports
            .entry(request.export_module_specifier.clone())
            .or_default()
            .push(PendingNamedSpecifier {
                is_type_only: request.is_type_only,
                property_name: needs_alias.then_some(export_symbol_ident),
                name: specifier_name,
                exported_name: symbol_str.to_owned(),
            });

        GeneratedImportRef::Direct(specifier_name)
    }

    fn attempt_to_reuse_existing_source_file_imports(
        &mut self,
        request: &ImportRequest,
    ) -> Option<GeneratedImportRef> {
        let source_file = request.requested_file;
        let statements = source_file.statements().nodes();
        let mut candidate_import_to_be_updated: Option<P<Node>> = None;

        for &statement in statements.iter().rev() {
            if !is_import_declaration(statement) {
                continue;
            }
            let import_decl = statement.as_import_declaration();
            let mod_spec = import_decl.module_specifier();
            if !is_string_literal(mod_spec) {
                continue;
            }

            let Some(clause) = import_decl.import_clause() else {
                continue;
            };
            let ic = clause.as_import_clause();
            // Side-effect imports and `import type ...` clauses cannot be reused for value imports.
            if ic.phase_modifier() == Kind::TypeKeyword && !request.is_type_only {
                continue;
            }

            if mod_spec.text() != request.export_module_specifier.as_str() {
                continue;
            }

            let Some(named_bindings) = ic.named_bindings() else {
                continue;
            };

            if is_namespace_import(named_bindings) {
                let ns_name = named_bindings.as_namespace_import().name();
                if !request.is_type_only {
                    self.reused_alias_declarations.insert(named_bindings);
                }
                return match &request.export_symbol_name {
                    None => Some(GeneratedImportRef::Direct(ns_name)),
                    Some(sym) => {
                        let sym_ident = self.factory.new_identifier(self.factory.alloc_text(sym));
                        Some(GeneratedImportRef::Namespaced(ns_name, sym_ident))
                    }
                };
            }

            if is_named_imports(named_bindings)
                && let Some(export_sym) = &request.export_symbol_name
            {
                let existing_element = named_bindings
                    .as_named_imports()
                    .elements()
                    .nodes()
                    .iter()
                    .copied()
                    .find(|&elem| {
                        let spec = elem.as_import_specifier();
                        if spec.is_type_only() && !request.is_type_only {
                            return false;
                        }
                        if let Some(override_alias) = &request.unsafe_alias_override {
                            spec.property_name()
                                .is_some_and(|p| p.text() == export_sym.as_str())
                                && spec.name().text() == override_alias.as_str()
                        } else if let Some(prop_name) = spec.property_name() {
                            prop_name.text() == export_sym.as_str()
                        } else {
                            spec.name().text() == export_sym.as_str()
                        }
                    });

                if let Some(existing_elem) = existing_element {
                    if !request.is_type_only {
                        self.reused_alias_declarations.insert(existing_elem);
                    }
                    return Some(GeneratedImportRef::Direct(
                        existing_elem.as_import_specifier().name(),
                    ));
                }

                // Only append to non-`import type` clauses (or type-only clauses when request is type-only).
                if ic.phase_modifier() != Kind::TypeKeyword || request.is_type_only {
                    candidate_import_to_be_updated = Some(statement);
                }
            }
        }

        let candidate = candidate_import_to_be_updated?;
        let export_sym = request.export_symbol_name.as_deref()?;

        let property_name = self
            .factory
            .new_identifier(self.factory.alloc_text(export_sym));
        let file_unique_alias = if let Some(override_alias) = &request.unsafe_alias_override {
            Some(
                self.factory
                    .new_identifier(self.factory.alloc_text(override_alias)),
            )
        } else {
            self.generate_unique_identifier(source_file, export_sym)
        };

        self.updated_existing_imports
            .entry(candidate)
            .or_default()
            .push(AppendedImportSymbol {
                property_name,
                file_unique_alias,
                is_type_only: request.is_type_only,
            });

        Some(GeneratedImportRef::Direct(
            file_unique_alias.unwrap_or(property_name),
        ))
    }

    fn generate_unique_identifier(
        &mut self,
        file: P<SourceFile>,
        base_name: &str,
    ) -> Option<P<Node>> {
        if let Some(custom) = &mut self.config.generate_unique_identifier {
            custom(file, base_name, &self.factory)
        } else {
            self.unique_tracker.generate(file, base_name, &self.factory)
        }
    }

    fn create_import_reference(
        &self,
        as_type_reference: bool,
        import_ref: GeneratedImportRef,
    ) -> P<Node> {
        match import_ref {
            GeneratedImportRef::Direct(ident) => ident,
            GeneratedImportRef::Namespaced(ns_ident, sym_ident) => {
                if as_type_reference {
                    self.factory.new_qualified_name(ns_ident, sym_ident)
                } else {
                    self.factory.new_property_access_expression(
                        ns_ident,
                        None,
                        sym_ident,
                        NodeFlags::None,
                    )
                }
            }
        }
    }

    fn can_add_specifier(
        &self,
        source_file: P<SourceFile>,
        module_specifier: &str,
        specifier: P<Node>,
    ) -> bool {
        let spec = specifier.as_import_specifier();
        let exported_name = spec.property_name().unwrap_or_else(|| spec.name()).text();
        self.can_add_exported_name(source_file, module_specifier, exported_name)
    }

    fn can_add_exported_name(
        &self,
        source_file: P<SourceFile>,
        module_specifier: &str,
        exported_name: &str,
    ) -> bool {
        !self
            .removed_imports
            .get(&source_file)
            .and_then(|m| m.get(module_specifier))
            .is_some_and(|set| set.contains(exported_name))
    }
}

impl ImportGenerator for ImportManager {
    fn add_import(&mut self, request: ImportRequest) -> P<Node> {
        Self::add_import(self, request)
    }
}

fn hash_import_request(req: &ImportRequest) -> String {
    let sym = req.export_symbol_name.as_deref().unwrap_or("null");
    match &req.unsafe_alias_override {
        Some(alias) => format!(
            "{}:{}:{sym}:{alias}",
            req.requested_file.file_name(),
            req.export_module_specifier
        ),
        None => format!(
            "{}:{}:{sym}",
            req.requested_file.file_name(),
            req.export_module_specifier
        ),
    }
}

fn is_import_statement(stmt: P<Node>) -> bool {
    is_import_declaration(stmt) || is_import_equals_declaration(stmt) || is_namespace_import(stmt)
}
