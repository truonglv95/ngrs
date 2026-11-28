//! Template and host-binding source registration and `AbsoluteSourceSpan` -> `ParseSourceSpan`
//! resolution (`TemplateSourceManager` / `DirectiveSourceManager`).
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/typecheck/src/source.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/diagnostics/src/id.ts`

use std::rc::Rc;
use std::sync::{Arc, OnceLock, RwLock};

use indexmap::IndexMap;
use ngrs_compiler::expression_parser::ast::AbsoluteSourceSpan;
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};
use rustc_hash::FxHashMap;
use tsrs_ast::{NodeId, get_node_id, get_source_file_of_node};

use crate::reflection::{ClassDeclaration, DeclarationNode};

use super::api::{TemplateId, TemplateSourceMapping};
use super::line_mappings::{compute_line_starts_map, get_line_and_character_from_position};

/// Adapter trait allowing template type-checking diagnostics and symbol builders to resolve
/// [`TemplateId`]s and map [`AbsoluteSourceSpan`]s back to [`ParseSourceSpan`]s.
///
/// Mirrors `TypeCheckSourceResolver` in `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_util.ts`.
pub trait TypeCheckSourceResolver {
    fn get_type_check_id(&self, node: &ClassDeclaration) -> TemplateId;

    fn get_template_source_mapping(&self, id: &str) -> Option<TemplateSourceMapping>;

    fn get_template_source_file(&self, id: &str) -> Option<Arc<ParseSourceFile>>;

    fn to_template_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan>;

    fn get_host_bindings_mapping(&self, id: &str) -> Option<TemplateSourceMapping>;

    fn to_host_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan>;

    fn has_template_or_host_id(&self, id: &str) -> bool {
        self.get_template_source_mapping(id).is_some()
            || self.get_host_bindings_mapping(id).is_some()
    }
}

impl<T: TypeCheckSourceResolver + ?Sized> TypeCheckSourceResolver for &T {
    fn get_type_check_id(&self, node: &ClassDeclaration) -> TemplateId {
        (**self).get_type_check_id(node)
    }
    fn get_template_source_mapping(&self, id: &str) -> Option<TemplateSourceMapping> {
        (**self).get_template_source_mapping(id)
    }
    fn get_template_source_file(&self, id: &str) -> Option<Arc<ParseSourceFile>> {
        (**self).get_template_source_file(id)
    }
    fn to_template_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan> {
        (**self).to_template_parse_source_span(id, span)
    }
    fn get_host_bindings_mapping(&self, id: &str) -> Option<TemplateSourceMapping> {
        (**self).get_host_bindings_mapping(id)
    }
    fn to_host_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan> {
        (**self).to_host_parse_source_span(id, span)
    }
}

impl<T: TypeCheckSourceResolver + ?Sized> TypeCheckSourceResolver for Arc<T> {
    fn get_type_check_id(&self, node: &ClassDeclaration) -> TemplateId {
        (**self).get_type_check_id(node)
    }
    fn get_template_source_mapping(&self, id: &str) -> Option<TemplateSourceMapping> {
        (**self).get_template_source_mapping(id)
    }
    fn get_template_source_file(&self, id: &str) -> Option<Arc<ParseSourceFile>> {
        (**self).get_template_source_file(id)
    }
    fn to_template_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan> {
        (**self).to_template_parse_source_span(id, span)
    }
    fn get_host_bindings_mapping(&self, id: &str) -> Option<TemplateSourceMapping> {
        (**self).get_host_bindings_mapping(id)
    }
    fn to_host_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan> {
        (**self).to_host_parse_source_span(id, span)
    }
}

impl<T: TypeCheckSourceResolver + ?Sized> TypeCheckSourceResolver for Rc<T> {
    fn get_type_check_id(&self, node: &ClassDeclaration) -> TemplateId {
        (**self).get_type_check_id(node)
    }
    fn get_template_source_mapping(&self, id: &str) -> Option<TemplateSourceMapping> {
        (**self).get_template_source_mapping(id)
    }
    fn get_template_source_file(&self, id: &str) -> Option<Arc<ParseSourceFile>> {
        (**self).get_template_source_file(id)
    }
    fn to_template_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan> {
        (**self).to_template_parse_source_span(id, span)
    }
    fn get_host_bindings_mapping(&self, id: &str) -> Option<TemplateSourceMapping> {
        (**self).get_host_bindings_mapping(id)
    }
    fn to_host_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan> {
        (**self).to_host_parse_source_span(id, span)
    }
}

#[derive(Debug, Clone)]
struct SourceEntry {
    mapping: TemplateSourceMapping,
    file: Arc<ParseSourceFile>,
    line_starts: OnceLock<Vec<usize>>,
}

impl SourceEntry {
    fn new(mapping: TemplateSourceMapping, file: Arc<ParseSourceFile>) -> Self {
        Self {
            mapping,
            file,
            line_starts: OnceLock::new(),
        }
    }

    fn to_parse_source_span(&self, start: usize, end: usize) -> ParseSourceSpan {
        let start_loc = self.to_parse_location(start);
        let end_loc = self.to_parse_location(end);
        ParseSourceSpan::new(start_loc, end_loc)
    }

    fn to_parse_location(&self, position: usize) -> ParseLocation {
        let clamped = position.min(self.file.content.len());
        let line_starts = self
            .line_starts
            .get_or_init(|| compute_line_starts_map(&self.file.content));
        let lc = get_line_and_character_from_position(line_starts, clamped);
        ParseLocation::new(Arc::clone(&self.file), clamped, lc.line, lc.character)
    }
}

#[derive(Debug, Clone, Default)]
struct SourceManagerInner {
    template_sources: IndexMap<TemplateId, SourceEntry>,
    host_binding_sources: IndexMap<TemplateId, SourceEntry>,
    class_ids_by_file: FxHashMap<NodeId, IndexMap<NodeId, TemplateId>>,
}

/// Registers component templates and host bindings by [`TemplateId`], assigning deterministic
/// `tcb1`, `tcb2`, ... identifiers per `SourceFile` and resolving [`AbsoluteSourceSpan`]s back to
/// exact [`ParseSourceSpan`]s (with file, byte offsets, lines, and columns).
///
/// Mirrors `DirectiveSourceManager` in `@angular/compiler-cli/src/ngtsc/typecheck/src/source.ts`.
#[derive(Debug, Default)]
pub struct TemplateSourceManager {
    inner: RwLock<SourceManagerInner>,
}

impl Clone for TemplateSourceManager {
    fn clone(&self) -> Self {
        let inner = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        Self {
            inner: RwLock::new(inner),
        }
    }
}

/// Alias matching Angular's `DirectiveSourceManager` class name.
pub type DirectiveSourceManager = TemplateSourceManager;

impl TemplateSourceManager {
    /// Creates an empty [`TemplateSourceManager`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Assigns or retrieves a stable `tcb<N>` [`TemplateId`] for `node` within its `SourceFile`.
    pub fn get_or_assign_id(&self, node: DeclarationNode) -> TemplateId {
        let sf_id = get_source_file_of_node(node)
            .map_or_else(Default::default, |sf| get_node_id(sf.as_node()));
        let node_id = get_node_id(node);
        if let Some(existing) = self
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .class_ids_by_file
            .get(&sf_id)
            .and_then(|per_file| per_file.get(&node_id))
        {
            return existing.clone();
        }
        let mut inner = self
            .inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let per_file = inner.class_ids_by_file.entry(sf_id).or_default();
        if let Some(existing) = per_file.get(&node_id) {
            return existing.clone();
        }
        let next_idx = per_file.len() + 1;
        let id = format!("tcb{next_idx}");
        per_file.insert(node_id, id.clone());
        id
    }

    /// Registers a component template (`id` <-> `ParseSourceFile` + [`TemplateSourceMapping`]).
    pub fn capture_template_source(
        &self,
        id: impl Into<TemplateId>,
        mapping: TemplateSourceMapping,
        file: Arc<ParseSourceFile>,
    ) {
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .template_sources
            .insert(id.into(), SourceEntry::new(mapping, file));
    }

    /// Convenience alias for [`Self::capture_template_source`].
    pub fn register_template(
        &self,
        id: impl Into<TemplateId>,
        file: Arc<ParseSourceFile>,
        mapping: TemplateSourceMapping,
    ) {
        self.capture_template_source(id, mapping, file);
    }

    /// Registers a directive or component host-bindings source mapping.
    pub fn capture_host_bindings_mapping(
        &self,
        id: impl Into<TemplateId>,
        mapping: TemplateSourceMapping,
        file: Arc<ParseSourceFile>,
    ) {
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .host_binding_sources
            .insert(id.into(), SourceEntry::new(mapping, file));
    }
}

impl TypeCheckSourceResolver for TemplateSourceManager {
    fn get_type_check_id(&self, node: &ClassDeclaration) -> TemplateId {
        self.get_or_assign_id(node.node)
    }

    fn get_template_source_mapping(&self, id: &str) -> Option<TemplateSourceMapping> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .template_sources
            .get(id)
            .map(|s| s.mapping.clone())
    }

    fn get_template_source_file(&self, id: &str) -> Option<Arc<ParseSourceFile>> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .template_sources
            .get(id)
            .map(|s| Arc::clone(&s.file))
    }

    fn to_template_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .template_sources
            .get(id)
            .map(|s| s.to_parse_source_span(span.start, span.end))
    }

    fn get_host_bindings_mapping(&self, id: &str) -> Option<TemplateSourceMapping> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .host_binding_sources
            .get(id)
            .map(|s| s.mapping.clone())
    }

    fn to_host_parse_source_span(
        &self,
        id: &str,
        span: AbsoluteSourceSpan,
    ) -> Option<ParseSourceSpan> {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .host_binding_sources
            .get(id)
            .map(|s| s.to_parse_source_span(span.start, span.end))
    }
}
