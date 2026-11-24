//! Top-level `DocsExtractor` orchestrator extracting `Vec<DocEntry>` and `@angular/*` symbol maps
//! from a TypeScript `SourceFile` / `Program` (or `NgCompiler`), with JSON serialization helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/extractor.ts`.

use std::collections::HashSet;

use indexmap::IndexMap;
use rustc_hash::FxHashMap;
use tsrs_ast::{
    Node, NodeId, SourceFile, SymbolFlags, get_node_id, get_source_file_of_node,
    is_enum_declaration, is_function_declaration, is_interface_declaration, is_module_declaration,
    is_type_alias_declaration, is_variable_declaration,
};
use tsrs_compiler::{Context, Program};
use tsrs_core::P;

use crate::core::{CompiledClassMetadata, NgCompiler};
use crate::imports::Reference;
use crate::metadata::{DirectiveMeta, MetadataReader, NgModuleMeta, PipeMeta};
use crate::reflection::{ClassDeclaration, is_named_class_declaration};
use crate::util::typescript::{line_and_character_of_position, node_start};

use super::class_extractor::{
    ResolvedAngularClassMeta, extract_class_with_resolved_meta, resolve_angular_class_meta,
};
use super::constant_extractor::{extract_constant, is_synthetic_angular_constant};
use super::decorator_extractor::{
    extract_decorator, is_decorator_declaration, is_decorator_options_interface,
};
use super::entities::{
    DocEntry, DocsError, DocsExtractionResult, EntryCollection, EntryType, InterfaceMemberEntry,
    MemberEntry, SourceEntry, TypeAliasMemberEntry,
};
use super::enum_extractor::extract_enum;
use super::filters::{declaration_name_text, is_angular_private_name};
use super::function_extractor::FunctionExtractor;
use super::import_extractor::get_imported_symbols;
use super::initializer_api_function_extractor::{
    extract_initializer_api_function, is_initializer_api_function,
};
use super::interface_extractor::extract_interface;
use super::namespace_extractor::extract_namespace;
use super::type_alias_extractor::extract_type_alias;

/// Extracts public API documentation entries from a TypeScript [`SourceFile`] and [`Program`].
///
/// **Safety**: Strictly adheres to `tsrs` single-threaded checker rules — never holds a
/// `CheckerHandle` (`program.get_type_checker(...)`) across calls into [`MetadataReader`] or
/// [`crate::reflection::TypeScriptReflectionHost`]!
pub struct DocsExtractor<'a> {
    program: &'static Program,
    metadata_reader: Option<&'a dyn MetadataReader>,
}

impl<'a> DocsExtractor<'a> {
    /// Creates a new [`DocsExtractor`] backed by `program` and `metadata_reader`.
    pub fn new(program: &'static Program, metadata_reader: &'a dyn MetadataReader) -> Self {
        Self {
            program,
            metadata_reader: Some(metadata_reader),
        }
    }

    /// Creates a [`DocsExtractor`] directly over `program` without an external [`MetadataReader`]
    /// (automatically reading `.d.ts` Ivy declarations via `DtsMetadataReader` and `.ts` Angular
    /// decorators + signal `input()`/`output()`/`model()` initializers via `TypeScriptReflectionHost`).
    pub fn from_program(program: &'static Program) -> Self {
        Self {
            program,
            metadata_reader: None,
        }
    }

    /// Runs Angular analysis on `compiler` and extracts all public API documentation from
    /// `entry_point_path`.
    pub fn extract_from_compiler(
        compiler: &mut NgCompiler,
        entry_point_path: &str,
        root_dir: &str,
        private_modules: &HashSet<String>,
    ) -> Result<DocsExtractionResult, DocsError> {
        compiler.ensure_analyzed();
        let program = compiler.program();
        let sf = find_source_file_in_program(program, entry_point_path)
            .ok_or_else(|| DocsError::SourceFileNotFound(entry_point_path.to_owned()))?;

        // Snapshot exported declarations first (short-lived checker scope), then pre-collect
        // analyzed class metadata from `NgCompiler` while NO `CheckerHandle` is alive!
        let exported = get_exported_declarations_from_program(program, sf);
        let mut snapshot = PrecollectedMetadataReader::default();
        for (_, decl) in &exported {
            if is_named_class_declaration(*decl)
                && let Some(cls) = ClassDeclaration::try_from_node(*decl)
                && let Some(meta) = compiler.get_meta(&cls)
            {
                snapshot.insert(cls.id, meta);
            }
        }

        let extractor = DocsExtractor::new(program, &snapshot);
        extractor.extract_all(sf, root_dir, private_modules)
    }

    /// Extracts all documentable [`DocEntry`] items (and referenced `@angular/*` symbols) exported
    /// or re-exported from `source_file`.
    pub fn extract_all(
        &self,
        source_file: P<SourceFile>,
        root_dir: &str,
        private_modules: &HashSet<String>,
    ) -> Result<DocsExtractionResult, DocsError> {
        // Step 1: Resolve all exported symbols & declarations using a short-lived `CheckerHandle`
        // and immediately drop it BEFORE resolving any Angular class metadata!
        let exported_declarations =
            get_exported_declarations_from_program(self.program, source_file);

        let mut grouped_declarations: IndexMap<String, Vec<P<Node>>> = IndexMap::new();
        for (export_name, declaration) in exported_declarations {
            grouped_declarations
                .entry(export_name)
                .or_default()
                .push(declaration);
        }

        // Step 2: Pre-resolve Angular class metadata (`DirectiveMeta` / `PipeMeta` / `NgModule`)
        // for every named class declaration while NO `CheckerHandle` is alive!
        let mut class_meta_map: FxHashMap<NodeId, ResolvedAngularClassMeta> = FxHashMap::default();
        for (export_name, declarations) in &grouped_declarations {
            if is_angular_private_name(export_name) {
                continue;
            }
            for &decl in declarations {
                if is_named_class_declaration(decl) {
                    let id = get_node_id(decl);
                    class_meta_map.entry(id).or_insert_with(|| {
                        resolve_angular_class_meta(decl, self.program, self.metadata_reader)
                    });
                }
            }
        }

        // Step 3: Extract all declarations inside a single `CheckerHandle` scope (no calls into
        // `MetadataReader` or `TypeScriptReflectionHost` occur below!).
        let mut checker = self.program.get_type_checker(&Context::default());
        let mut entries = Vec::new();
        let mut symbols: IndexMap<String, String> = IndexMap::new();

        for (export_name, declarations) in grouped_declarations {
            if is_angular_private_name(&export_name) {
                continue;
            }

            let Some(mut entry) =
                extract_declarations(&declarations, &mut class_meta_map, &mut checker)?
            else {
                continue;
            };

            if is_ignored_doc_entry(&entry)? {
                continue;
            }

            let first_decl = declarations[0];
            if let Some(real_sf) = get_source_file_of_node(first_decl) {
                let imported_symbols = get_imported_symbols(real_sf);
                for (symbol_name, module_name) in imported_symbols {
                    if symbol_name.starts_with('ɵ') || private_modules.contains(&module_name) {
                        continue;
                    }
                    if let Some(existing_mod) = symbols.get(&symbol_name)
                        && existing_mod != &module_name
                    {
                        return Err(DocsError::AmbiguousImportedSymbol {
                            symbol: symbol_name,
                            first_module: existing_mod.clone(),
                            second_module: module_name,
                        });
                    }
                    symbols.insert(symbol_name, module_name);
                }

                let start_pos = node_start(first_decl, Some(real_sf)).unwrap_or(0);
                let end_pos = first_decl.end().source_offset().unwrap_or(start_pos);
                let (start_line0, _) = line_and_character_of_position(real_sf.get(), start_pos);
                let (end_line0, _) = line_and_character_of_position(real_sf.get(), end_pos);

                entry.set_source(SourceEntry {
                    file_path: get_relative_file_path(real_sf, root_dir),
                    start_line: start_line0 + 1,
                    end_line: end_line0 + 1,
                });
            }

            entry.set_name(export_name);
            entries.push(entry);
        }

        Ok(DocsExtractionResult { entries, symbols })
    }

    /// Convenience helper returning only the extracted `Vec<DocEntry>` from `source_file`.
    pub fn extract_entries(&self, source_file: P<SourceFile>) -> Result<Vec<DocEntry>, DocsError> {
        Ok(self
            .extract_all(source_file, "", &HashSet::new())?
            .entries)
    }

    /// Extracts all entries from `source_file` and serializes them to a pretty-printed JSON array.
    pub fn extract_to_json(&self, source_file: P<SourceFile>) -> Result<String, DocsError> {
        self.extract_all(source_file, "", &HashSet::new())?
            .entries_to_json_pretty()
    }

    /// Extracts an [`EntryCollection`] manifest for `source_file` and serializes it to JSON.
    pub fn extract_collection_to_json(
        &self,
        source_file: P<SourceFile>,
        root_dir: &str,
        private_modules: &HashSet<String>,
        module_name: &str,
        normalized_module_name: &str,
        module_label: &str,
        repo: &str,
    ) -> Result<String, DocsError> {
        let collection: EntryCollection = self
            .extract_all(source_file, root_dir, private_modules)?
            .into_entry_collection(module_name, normalized_module_name, module_label, repo);
        collection.to_json_pretty()
    }
}

// ============================================================================
// Internal Extraction Helpers
// ============================================================================

fn get_exported_declarations_from_program(
    program: &'static Program,
    source_file: P<SourceFile>,
) -> Vec<(String, P<Node>)> {
    if source_file.symbol().is_none() {
        tsrs_binder::bind_source_file(source_file);
    }
    let mut checker = program.get_type_checker(&Context::default());
    let Some(module_symbol) = checker
        .get_symbol_at_location_exported(source_file.as_node())
        .filter(|&sym| !checker.is_unknown_symbol(sym))
        .or_else(|| source_file.symbol())
    else {
        return Vec::new();
    };

    let exported_symbols = checker.get_exports_of_module_exported(module_symbol);
    let mut result: Vec<(String, P<Node>)> = Vec::new();

    for symbol in exported_symbols {
        let resolved = if symbol.flags().intersects(SymbolFlags::Alias) {
            let aliased = checker.get_aliased_symbol(symbol);
            if checker.is_unknown_symbol(aliased) {
                symbol
            } else {
                aliased
            }
        } else {
            symbol
        };

        let export_name = symbol.name().to_owned();
        for &decl in resolved.declarations() {
            result.push((export_name.clone(), decl));
        }
    }

    result.sort_by_key(|(_, decl)| decl.pos().source_offset().unwrap_or(0));
    result
}

fn extract_declarations(
    nodes: &[P<Node>],
    class_meta_map: &mut FxHashMap<NodeId, ResolvedAngularClassMeta>,
    checker: &mut tsrs_checker::Checker,
) -> Result<Option<DocEntry>, DocsError> {
    let mut extracted: Vec<Option<DocEntry>> = Vec::with_capacity(nodes.len());
    for &node in nodes {
        extracted.push(extract_single_declaration(node, class_meta_map, checker)?);
    }

    if let Some(dec_idx) = extracted
        .iter()
        .position(|e| e.as_ref().is_some_and(|d| d.entry_type() == EntryType::Decorator))
    {
        return Ok(extracted.swap_remove(dec_idx));
    }

    if extracted.len() > 1 {
        let ns_members: Option<Vec<MemberEntry>> = extracted
            .iter()
            .find_map(|e| match e {
                Some(DocEntry::Namespace(ns)) => Some(get_type_members_from_namespace(&ns.members)),
                _ => None,
            });

        if let Some(extra_members) = ns_members {
            if let Some(ta_pos) = extracted
                .iter()
                .position(|e| matches!(e, Some(DocEntry::TypeAlias(_))))
                && let Some(DocEntry::TypeAlias(mut ta)) = extracted.swap_remove(ta_pos)
            {
                ta.members.extend(extra_members);
                return Ok(Some(DocEntry::TypeAlias(ta)));
            }
            if let Some(Some(DocEntry::Interface(iface))) = extracted
                .iter_mut()
                .find(|e| matches!(e, Some(DocEntry::Interface(_))))
            {
                iface.members.extend(extra_members);
            }
        }
    }

    Ok(extracted.into_iter().next().flatten())
}

fn get_type_members_from_namespace(ns_members: &[DocEntry]) -> Vec<MemberEntry> {
    ns_members
        .iter()
        .filter_map(|entry| match entry {
            DocEntry::Interface(iface) => Some(MemberEntry::Interface(InterfaceMemberEntry {
                name: iface.name.clone(),
                entry_type: EntryType::Interface,
                members: iface.members.clone(),
                generics: iface.generics.clone(),
                extends: iface.extends.clone(),
                implements: iface.implements.clone(),
                description: iface.description.clone(),
                raw_comment: iface.raw_comment.clone(),
                jsdoc_tags: iface.jsdoc_tags.clone(),
                member_tags: Vec::new(),
            })),
            DocEntry::TypeAlias(ta) => Some(MemberEntry::TypeAlias(TypeAliasMemberEntry {
                name: ta.name.clone(),
                entry_type: EntryType::TypeAlias,
                r#type: ta.r#type.clone(),
                generics: ta.generics.clone(),
                members: ta.members.clone(),
                description: ta.description.clone(),
                raw_comment: ta.raw_comment.clone(),
                jsdoc_tags: ta.jsdoc_tags.clone(),
                member_tags: Vec::new(),
            })),
            _ => None,
        })
        .collect()
}

fn extract_single_declaration(
    node: P<Node>,
    class_meta_map: &mut FxHashMap<NodeId, ResolvedAngularClassMeta>,
    checker: &mut tsrs_checker::Checker,
) -> Result<Option<DocEntry>, DocsError> {
    if is_named_class_declaration(node) {
        let id = get_node_id(node);
        let meta = class_meta_map
            .remove(&id)
            .unwrap_or(ResolvedAngularClassMeta::Undecorated);
        return Ok(Some(extract_class_with_resolved_meta(node, meta, checker)));
    }

    if is_initializer_api_function(node, checker) {
        return Ok(Some(DocEntry::InitializerApiFunction(
            extract_initializer_api_function(node, checker)?,
        )));
    }

    if is_interface_declaration(node) && !is_ignored_interface(node) {
        return Ok(Some(DocEntry::Interface(extract_interface(node, checker))));
    }

    if is_function_declaration(node) {
        if let Some(name) = declaration_name_text(node) {
            return Ok(Some(DocEntry::Function(
                FunctionExtractor::new(name, node, checker).extract(),
            )));
        }
        return Ok(None);
    }

    if is_variable_declaration(node) && !is_synthetic_angular_constant(node) {
        if is_decorator_declaration(node) {
            return Ok(Some(DocEntry::Decorator(extract_decorator(node, checker)?)));
        }
        return Ok(Some(extract_constant(node, checker)?));
    }

    if is_type_alias_declaration(node) {
        return Ok(Some(DocEntry::TypeAlias(extract_type_alias(node))));
    }

    if is_enum_declaration(node) {
        return Ok(Some(DocEntry::Enum(extract_enum(node, checker))));
    }

    if is_module_declaration(node) {
        return Ok(Some(DocEntry::Namespace(extract_namespace(node, checker)?)));
    }

    Ok(None)
}

fn is_ignored_interface(node: P<Node>) -> bool {
    let name = declaration_name_text(node).unwrap_or_default();
    name.ends_with("Decorator") || is_decorator_options_interface(node)
}

fn is_ignored_doc_entry(entry: &DocEntry) -> Result<bool, DocsError> {
    if let Some(tag) = entry.jsdoc_tags().iter().find(|e| e.name == "docsPrivate") {
        if tag.comment.trim().is_empty() {
            return Err(DocsError::MissingDocsPrivateReason {
                name: entry.name().to_owned(),
            });
        }
        return Ok(true);
    }
    Ok(false)
}

fn get_relative_file_path(source_file: P<SourceFile>, root_dir: &str) -> String {
    let full_path = source_file.file_name();
    if root_dir.is_empty() {
        full_path.to_owned()
    } else {
        full_path.replacen(root_dir, "", 1)
    }
}

fn find_source_file_in_program(program: &'static Program, file_name: &str) -> Option<P<SourceFile>> {
    if let Some(sf) = program.get_source_file(file_name) {
        return Some(sf);
    }
    let normalized = if file_name.starts_with('/') {
        file_name.to_owned()
    } else {
        format!("/{file_name}")
    };
    program
        .get_source_file(&normalized)
        .or_else(|| {
            program
                .get_source_files()
                .iter()
                .copied()
                .find(|sf| sf.file_name().ends_with(file_name))
        })
}

#[derive(Default)]
struct PrecollectedMetadataReader {
    entries: FxHashMap<NodeId, CompiledClassMetadata>,
}

impl PrecollectedMetadataReader {
    fn insert(&mut self, id: NodeId, meta: CompiledClassMetadata) {
        self.entries.insert(id, meta);
    }
}

impl MetadataReader for PrecollectedMetadataReader {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        match self.entries.get(&node.node.id) {
            Some(CompiledClassMetadata::Directive(d)) => Some((**d).clone()),
            _ => None,
        }
    }

    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        match self.entries.get(&node.node.id) {
            Some(CompiledClassMetadata::NgModule(m)) => Some(m.clone()),
            _ => None,
        }
    }

    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        match self.entries.get(&node.node.id) {
            Some(CompiledClassMetadata::Pipe(p)) => Some(p.clone()),
            _ => None,
        }
    }
}
