//! Template type-checking scope resolution (`TypeCheckScope` and `TypeCheckScopeRegistry`).
//!
//! Builds flattened [`DirectiveMeta`] selector matchers, host directive lists, and pipe maps ready
//! for `R3TargetBinder` and `ngrs_compiler::typecheck`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/scope/src/typecheck.ts`.

use std::sync::{Arc, RwLock};

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher, SelectorlessMatcher};
use ngrs_compiler::render3::view::t2_api::ForeignComponentMeta as T2ForeignComponentMeta;
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
use ngrs_compiler::typecheck::api::{TcbDirectiveMetadata, TcbPipeMetadata};
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::Node;
use tsrs_core::P;

use crate::imports::Reference;
use crate::metadata::{
    DirectiveMeta, ForeignComponentMeta, HostDirectivesResolver, MetadataReader, PipeMeta,
    create_foreign_component_matcher, create_t2_foreign_component_matcher,
    flatten_inherited_directive_metadata,
};
use crate::reflection::ClassDeclaration;

use super::api::{ComponentScope, ComponentScopeReader, StandaloneScopeDependency};

/// Scope consumed by template binding and TCB code generation for a component template.
///
/// Mirrors `TypeCheckScope` in `@angular/compiler-cli/src/ngtsc/scope/src/typecheck.ts`.
#[derive(Debug, Clone)]
pub struct TypeCheckScope {
    /// [`SelectorMatcher`] populated with flattened directive metadata (and transitive host
    /// directives) for all directives in scope.
    pub matcher: Option<Arc<SelectorMatcher<Vec<DirectiveMeta>>>>,
    /// [`SelectorlessMatcher`] populated with resolved foreign component metadata, if any.
    pub foreign_matcher: Option<SelectorlessMatcher<ForeignComponentMeta>>,
    /// [`SelectorlessMatcher`] projected to `ngrs_compiler`'s [`T2ForeignComponentMeta`] for direct
    /// use with [`R3TargetBinder`].
    pub t2_foreign_matcher: Option<SelectorlessMatcher<T2ForeignComponentMeta>>,
    /// All directives available in the component's compilation scope.
    pub directives: Arc<Vec<DirectiveMeta>>,
    /// Available pipes keyed by pipe template name (`@Pipe({ name })`).
    pub pipes: Arc<IndexMap<String, PipeMeta>>,
    /// Active schemas (`CUSTOM_ELEMENTS_SCHEMA`, `NO_ERRORS_SCHEMA`, etc.).
    pub schemas: Vec<SchemaMetadata>,
    /// Whether the underlying compilation or export scope contained semantic errors.
    pub is_poisoned: bool,
    /// Flattened host directives + host metadata for the component itself, if available.
    pub directives_on_host: Option<Vec<DirectiveMeta>>,
}

impl TypeCheckScope {
    /// Constructs an [`R3TargetBinder`] directly over this [`TypeCheckScope`].
    pub fn create_target_binder(&self) -> R3TargetBinder<'_, DirectiveMeta> {
        R3TargetBinder::new(self.matcher.as_deref(), self.t2_foreign_matcher.as_ref())
    }

    /// Converts all directives in `self.matcher` into a [`SelectorMatcher<Vec<TcbDirectiveMetadata>>`]
    /// ready for `ngrs_compiler::typecheck::generate_type_check_block`.
    pub fn to_tcb_selector_matcher(&self) -> Option<SelectorMatcher<Vec<TcbDirectiveMetadata>>> {
        self.matcher.as_ref()?;
        let mut tcb_matcher = SelectorMatcher::new();
        for dir in self.directives.iter() {
            let Some(selector) = dir.selector.as_deref() else {
                continue;
            };
            if let Ok(parsed) = CssSelector::parse(selector) {
                tcb_matcher.add_selectables(
                    &parsed,
                    vec![dir.to_default_tcb_directive_metadata()],
                );
            }
        }
        Some(tcb_matcher)
    }

    /// Converts `self.pipes` into an [`IndexMap<String, TcbPipeMetadata>`] ready for
    /// `ngrs_compiler::typecheck::TcbTypeCheckBlockMetadata`.
    pub fn to_tcb_pipes(&self) -> IndexMap<String, TcbPipeMetadata> {
        let mut out = IndexMap::with_capacity(self.pipes.len());
        for (name, pipe_meta) in self.pipes.iter() {
            if let Some(tcb_pipe) = pipe_meta.to_default_tcb_pipe_metadata() {
                out.insert(name.clone(), tcb_pipe);
            }
        }
        out
    }
}

#[derive(Clone)]
struct CachedScopeCore {
    matcher: Arc<SelectorMatcher<Vec<DirectiveMeta>>>,
    directives: Arc<Vec<DirectiveMeta>>,
    pipes: Arc<IndexMap<String, PipeMeta>>,
    schemas: Vec<SchemaMetadata>,
    is_poisoned: bool,
}

/// Computes and caches [`TypeCheckScope`]s and flattened [`DirectiveMeta`] for template type
/// checking.
///
/// Mirrors `TypeCheckScopeRegistry` in `@angular/compiler-cli/src/ngtsc/scope/src/typecheck.ts`.
type CachedMatcherEntry = Option<(Arc<Vec<CssSelector>>, Vec<DirectiveMeta>)>;

pub struct TypeCheckScopeRegistry<S, M, H> {
    scope_reader: S,
    meta_reader: M,
    host_directives_resolver: H,
    flattened_directive_meta_cache: Arc<RwLock<FxHashMap<P<Node>, Arc<DirectiveMeta>>>>,
    directive_matcher_entry_cache: Arc<RwLock<FxHashMap<P<Node>, CachedMatcherEntry>>>,
    scope_cache: Arc<RwLock<FxHashMap<P<Node>, CachedScopeCore>>>,
}

impl<S, M, H> TypeCheckScopeRegistry<S, M, H> {
    /// Clears all cached flattened directive metadata, selector matcher entries, and module scopes.
    pub fn clear_caches(&self) {
        *self.flattened_directive_meta_cache.write().unwrap() = FxHashMap::default();
        *self.directive_matcher_entry_cache.write().unwrap() = FxHashMap::default();
        *self.scope_cache.write().unwrap() = FxHashMap::default();
    }

    /// Creates a sibling [`TypeCheckScopeRegistry`] sharing `self`'s thread-safe caches
    /// (`Arc<RwLock<...>>`) with parallel reader backends.
    pub fn with_shared_cache<S2, Reader2>(
        &self,
        scope_reader: S2,
        meta_reader: Reader2,
    ) -> TypeCheckScopeRegistry<S2, Reader2, Reader2>
    where
        S2: ComponentScopeReader,
        Reader2: MetadataReader + Clone,
    {
        TypeCheckScopeRegistry {
            scope_reader,
            host_directives_resolver: meta_reader.clone(),
            meta_reader,
            flattened_directive_meta_cache: Arc::clone(&self.flattened_directive_meta_cache),
            directive_matcher_entry_cache: Arc::clone(&self.directive_matcher_entry_cache),
            scope_cache: Arc::clone(&self.scope_cache),
        }
    }
}

impl<S, Reader> TypeCheckScopeRegistry<S, Reader, Reader>
where
    S: ComponentScopeReader,
    Reader: MetadataReader + Clone,
{
    /// Convenience constructor creating an internal [`HostDirectivesResolver`] from `meta_reader.clone()`.
    pub fn from_readers(
        scope_reader: S,
        meta_reader: Reader,
    ) -> TypeCheckScopeRegistry<S, Reader, Reader> {
        Self {
            scope_reader,
            host_directives_resolver: meta_reader.clone(),
            meta_reader,
            flattened_directive_meta_cache: Arc::new(RwLock::new(FxHashMap::default())),
            directive_matcher_entry_cache: Arc::new(RwLock::new(FxHashMap::default())),
            scope_cache: Arc::new(RwLock::new(FxHashMap::default())),
        }
    }
}

/// Trait abstracting [`HostDirectivesResolver`] so callers can pass either a borrowed or owned
/// resolver (or any [`MetadataReader`]).
pub trait HostDirectivesLookup {
    fn resolve_host_directives(&self, meta: &DirectiveMeta) -> Vec<DirectiveMeta>;
}

impl<R: MetadataReader> HostDirectivesLookup for HostDirectivesResolver<R> {
    fn resolve_host_directives(&self, meta: &DirectiveMeta) -> Vec<DirectiveMeta> {
        self.resolve(meta)
    }
}

impl<R: MetadataReader> HostDirectivesLookup for &HostDirectivesResolver<R> {
    fn resolve_host_directives(&self, meta: &DirectiveMeta) -> Vec<DirectiveMeta> {
        (*self).resolve(meta)
    }
}

impl<R: MetadataReader> HostDirectivesLookup for R {
    fn resolve_host_directives(&self, meta: &DirectiveMeta) -> Vec<DirectiveMeta> {
        HostDirectivesResolver::new(self).resolve(meta)
    }
}

impl<S, M, H> TypeCheckScopeRegistry<S, M, H>
where
    S: ComponentScopeReader,
    M: MetadataReader,
    H: HostDirectivesLookup,
{
    /// Creates a new [`TypeCheckScopeRegistry`].
    pub fn new(scope_reader: S, meta_reader: M, host_directives_resolver: H) -> Self {
        Self {
            scope_reader,
            meta_reader,
            host_directives_resolver,
            flattened_directive_meta_cache: Arc::new(RwLock::new(FxHashMap::default())),
            directive_matcher_entry_cache: Arc::new(RwLock::new(FxHashMap::default())),
            scope_cache: Arc::new(RwLock::new(FxHashMap::default())),
        }
    }

    /// Computes the [`TypeCheckScope`] for component `ref_`.
    pub fn get_type_check_scope(&self, ref_: &Reference<ClassDeclaration>) -> TypeCheckScope {
        let scope = self.scope_reader.get_scope_for_component(&ref_.node);
        let host_meta = self.get_type_check_directive_metadata(ref_);
        let directives_on_host = host_meta
            .as_ref()
            .map(|meta| self.combine_with_host_directives(meta));
        let foreign_matcher = host_meta
            .as_ref()
            .and_then(|m| create_foreign_component_matcher(m.foreign_imports.as_deref()));
        let t2_foreign_matcher = host_meta
            .as_ref()
            .and_then(|m| create_t2_foreign_component_matcher(m.foreign_imports.as_deref()));

        let Some(scope) = scope else {
            return TypeCheckScope {
                matcher: None,
                foreign_matcher,
                t2_foreign_matcher,
                directives: Arc::new(Vec::new()),
                pipes: Arc::new(IndexMap::new()),
                schemas: Vec::new(),
                is_poisoned: false,
                directives_on_host,
            };
        };

        let cache_key = match &scope {
            ComponentScope::NgModule(s) => s.ng_module.node,
            ComponentScope::Standalone(s) => s.component.node,
        };

        if let Some(cached) = self.scope_cache.read().unwrap().get(&cache_key).cloned() {
            return TypeCheckScope {
                matcher: Some(cached.matcher),
                foreign_matcher,
                t2_foreign_matcher,
                directives: cached.directives,
                pipes: cached.pipes,
                schemas: cached.schemas,
                is_poisoned: cached.is_poisoned,
                directives_on_host,
            };
        }

        let mut all_dependencies: Vec<StandaloneScopeDependency> = match &scope {
            ComponentScope::NgModule(ng_scope) => ng_scope
                .compilation
                .dependencies
                .iter()
                .cloned()
                .map(StandaloneScopeDependency::from)
                .collect(),
            ComponentScope::Standalone(st_scope) => {
                let mut deps = st_scope.dependencies.clone();
                if !st_scope.deferred_dependencies.is_empty() {
                    let mut seen: FxHashSet<P<Node>> =
                        deps.iter().map(|d| d.ref_().node.node).collect();
                    for def_dep in &st_scope.deferred_dependencies {
                        if seen.insert(def_dep.ref_().node.node) {
                            deps.push(StandaloneScopeDependency::from(def_dep.clone()));
                        }
                    }
                }
                deps
            }
        };

        let matcher = Arc::new(self.get_selector_matcher(&all_dependencies));
        let mut directives = Vec::with_capacity(all_dependencies.len());
        let mut pipes = IndexMap::new();

        for dep in all_dependencies.drain(..) {
            match dep {
                StandaloneScopeDependency::Directive(dir) => {
                    let resolved = self
                        .get_type_check_directive_metadata(&dir.r#ref)
                        .map(|ext| {
                            apply_explicitly_deferred_directive(
                                ext,
                                dir.r#ref.clone(),
                                dir.is_explicitly_deferred,
                                dir.deferred_blocks.clone(),
                            )
                        })
                        .unwrap_or_else(|| Arc::unwrap_or_clone(dir));
                    directives.push(resolved);
                }
                StandaloneScopeDependency::Pipe(pipe) => {
                    if let Some(name) = &pipe.name {
                        pipes.insert(name.clone(), Arc::unwrap_or_clone(pipe));
                    }
                }
                StandaloneScopeDependency::NgModule(_) => {}
            }
        }

        let directives = Arc::new(directives);
        let pipes = Arc::new(pipes);
        let schemas = scope.schemas().to_vec();
        let is_poisoned = scope.is_poisoned();

        // Only cache `NgModule` scopes (shared across many components). Each standalone component
        // is its own unique key and is queried once during TCB generation, so skipping `scope_cache`
        // for standalone components saves ~70–85 MiB of retained `DirectiveMeta` + `SelectorMatcher`
        // clones on 500-component applications while `flattened_directive_meta_cache` stays warm!
        if matches!(scope, ComponentScope::NgModule(_)) {
            let core = CachedScopeCore {
                matcher: Arc::clone(&matcher),
                directives: Arc::clone(&directives),
                pipes: Arc::clone(&pipes),
                schemas: schemas.clone(),
                is_poisoned,
            };
            self.scope_cache.write().unwrap().insert(cache_key, core);
        }

        TypeCheckScope {
            matcher: Some(matcher),
            foreign_matcher,
            t2_foreign_matcher,
            directives,
            pipes,
            schemas,
            is_poisoned,
            directives_on_host,
        }
    }

    /// Returns flattened [`DirectiveMeta`] (merging base-class inputs/outputs/queries) for `ref_`.
    pub fn get_type_check_directive_metadata(
        &self,
        ref_: &Reference<ClassDeclaration>,
    ) -> Option<DirectiveMeta> {
        self.get_type_check_directive_metadata_arc(ref_)
            .map(|arc| (*arc).clone())
    }

    fn get_type_check_directive_metadata_arc(
        &self,
        ref_: &Reference<ClassDeclaration>,
    ) -> Option<Arc<DirectiveMeta>> {
        if let Some(cached) = self
            .flattened_directive_meta_cache
            .read()
            .unwrap()
            .get(&ref_.node.node)
        {
            return Some(Arc::clone(cached));
        }

        let meta = Arc::new(flatten_inherited_directive_metadata(&self.meta_reader, ref_)?);
        self.flattened_directive_meta_cache
            .write()
            .unwrap()
            .insert(ref_.node.node, Arc::clone(&meta));
        Some(meta)
    }

    fn get_cached_matcher_entry(&self, meta: &DirectiveMeta) -> CachedMatcherEntry {
        if !meta.is_explicitly_deferred {
            if let Some(cached) = self
                .directive_matcher_entry_cache
                .read()
                .unwrap()
                .get(&meta.r#ref.node.node)
            {
                let mut entry = cached.clone();
                if let Some((_, selectables)) = &mut entry
                    && let Some(self_dir) = selectables.last_mut()
                {
                    self_dir.r#ref = meta.r#ref.clone();
                }
                return entry;
            }
            let computed = (|| {
                let selector = meta.selector.as_deref()?;
                let ext_meta = self.get_type_check_directive_metadata(&meta.r#ref)?;
                let directive_meta =
                    apply_explicitly_deferred_directive(ext_meta, meta.r#ref.clone(), false, None);
                let parsed = CssSelector::parse(selector).ok()?;
                Some((
                    Arc::new(parsed),
                    self.combine_with_host_directives(&directive_meta),
                ))
            })();
            self.directive_matcher_entry_cache
                .write()
                .unwrap()
                .insert(meta.r#ref.node.node, computed.clone());
            return computed;
        }

        let selector = meta.selector.as_deref()?;
        let ext_meta = self.get_type_check_directive_metadata(&meta.r#ref)?;
        let directive_meta = apply_explicitly_deferred_directive(
            ext_meta,
            meta.r#ref.clone(),
            meta.is_explicitly_deferred,
            meta.deferred_blocks.clone(),
        );
        let parsed = CssSelector::parse(selector).ok()?;
        Some((
            Arc::new(parsed),
            self.combine_with_host_directives(&directive_meta),
        ))
    }

    fn get_selector_matcher(
        &self,
        all_dependencies: &[StandaloneScopeDependency],
    ) -> SelectorMatcher<Vec<DirectiveMeta>> {
        let mut matcher = SelectorMatcher::new();

        for dep in all_dependencies {
            let StandaloneScopeDependency::Directive(meta) = dep else {
                continue;
            };
            if let Some((parsed, selectables)) = self.get_cached_matcher_entry(meta) {
                matcher.add_selectables(&parsed, selectables);
            }
        }

        matcher
    }

    fn combine_with_host_directives(&self, meta: &DirectiveMeta) -> Vec<DirectiveMeta> {
        let mut combined = self.host_directives_resolver.resolve_host_directives(meta);
        combined.push(meta.clone());
        combined
    }
}

/// Thread-safe extracted inputs for building a [`SelectorMatcher`] + [`R3TargetBinder`] on worker
/// threads without touching [`TypeCheckScopeRegistry`]'s `RefCell` caches.
#[derive(Debug, Clone)]
pub struct PreparedTypeCheckScope {
    /// Pre-built shared [`SelectorMatcher`] for `NgModule` scopes (avoids cloning hundreds of
    /// `DirectiveMeta` entries or rebuilding the trie per component).
    pub shared_matcher: Option<Arc<SelectorMatcher<Vec<DirectiveMeta>>>>,
    /// `(parsed_selectors, combined_directives_with_host_directives)` pairs for [`SelectorMatcher`].
    pub matcher_entries: Vec<(Arc<Vec<CssSelector>>, Vec<DirectiveMeta>)>,
    /// [`SelectorlessMatcher`] projected to `ngrs_compiler`'s [`T2ForeignComponentMeta`].
    pub t2_foreign_matcher: Option<SelectorlessMatcher<T2ForeignComponentMeta>>,
    /// Available pipes keyed by pipe template name (`@Pipe({ name })`).
    pub pipes: Arc<IndexMap<String, PipeMeta>>,
    /// Active schemas (`CUSTOM_ELEMENTS_SCHEMA`, `NO_ERRORS_SCHEMA`, etc.).
    pub schemas: Vec<SchemaMetadata>,
    /// Whether the underlying compilation or export scope contained semantic errors.
    pub is_poisoned: bool,
    /// Flattened host directives + host metadata for the component itself, if available.
    pub directives_on_host: Option<Vec<DirectiveMeta>>,
    /// True when the component had a compilation scope (`Some(scope)`).
    pub has_scope: bool,
}

impl PreparedTypeCheckScope {
    /// Returns the shared `NgModule` [`SelectorMatcher`] directly or consumes `matcher_entries` to
    /// build one on the current worker thread without cloning `Vec<DirectiveMeta>` a second time.
    pub fn take_or_share_selector_matcher(
        &mut self,
    ) -> Option<Arc<SelectorMatcher<Vec<DirectiveMeta>>>> {
        if !self.has_scope {
            return None;
        }
        if let Some(shared) = self.shared_matcher.take() {
            return Some(shared);
        }
        let mut matcher = SelectorMatcher::new();
        for (parsed, selectables) in std::mem::take(&mut self.matcher_entries) {
            matcher.add_selectables(&parsed, selectables);
        }
        Some(Arc::new(matcher))
    }

    /// Returns the shared `NgModule` [`SelectorMatcher`] directly or builds a fresh one on the
    /// current (possibly Rayon worker) thread.
    pub fn build_or_share_selector_matcher(
        &self,
    ) -> Option<Arc<SelectorMatcher<Vec<DirectiveMeta>>>> {
        if !self.has_scope {
            return None;
        }
        if let Some(ref shared) = self.shared_matcher {
            return Some(Arc::clone(shared));
        }
        let mut matcher = SelectorMatcher::new();
        for (parsed, selectables) in &self.matcher_entries {
            matcher.add_selectables(parsed, selectables.clone());
        }
        Some(Arc::new(matcher))
    }
}

/// Object-safe trait providing [`TypeCheckScope`] and flattened [`DirectiveMeta`] lookups to
/// [`crate::annotations::ComponentDecoratorHandler`] and
/// [`crate::annotations::DirectiveDecoratorHandler`].
pub trait TypeCheckScopeLookup {
    fn get_type_check_scope(&self, ref_: &Reference<ClassDeclaration>) -> TypeCheckScope;
    fn prepare_type_check_scope(
        &self,
        ref_: &Reference<ClassDeclaration>,
    ) -> PreparedTypeCheckScope;
    fn prepare_type_check_scope_with_resolved_scope(
        &self,
        ref_: &Reference<ClassDeclaration>,
        _scope: Option<ComponentScope>,
    ) -> PreparedTypeCheckScope {
        self.prepare_type_check_scope(ref_)
    }
    fn prepare_type_check_scope_with_options(
        &self,
        ref_: &Reference<ClassDeclaration>,
        scope: Option<ComponentScope>,
        _need_host_directives: bool,
        _has_foreign_imports: bool,
    ) -> PreparedTypeCheckScope {
        self.prepare_type_check_scope_with_resolved_scope(ref_, scope)
    }
    fn get_type_check_directive_metadata(
        &self,
        ref_: &Reference<ClassDeclaration>,
    ) -> Option<DirectiveMeta>;
}

impl<S, M, H> TypeCheckScopeLookup for TypeCheckScopeRegistry<S, M, H>
where
    S: ComponentScopeReader,
    M: MetadataReader,
    H: HostDirectivesLookup,
{
    fn get_type_check_scope(&self, ref_: &Reference<ClassDeclaration>) -> TypeCheckScope {
        Self::get_type_check_scope(self, ref_)
    }

    fn prepare_type_check_scope(
        &self,
        ref_: &Reference<ClassDeclaration>,
    ) -> PreparedTypeCheckScope {
        let scope = self.scope_reader.get_scope_for_component(&ref_.node);
        self.prepare_type_check_scope_with_resolved_scope(ref_, scope)
    }

    fn prepare_type_check_scope_with_resolved_scope(
        &self,
        ref_: &Reference<ClassDeclaration>,
        scope: Option<ComponentScope>,
    ) -> PreparedTypeCheckScope {
        self.prepare_type_check_scope_with_options(ref_, scope, true, true)
    }

    fn prepare_type_check_scope_with_options(
        &self,
        ref_: &Reference<ClassDeclaration>,
        scope: Option<ComponentScope>,
        need_host_directives: bool,
        has_foreign_imports: bool,
    ) -> PreparedTypeCheckScope {
        let host_meta = (need_host_directives || has_foreign_imports)
            .then(|| self.get_type_check_directive_metadata(ref_))
            .flatten();
        let directives_on_host = if need_host_directives {
            host_meta
                .as_ref()
                .map(|meta| self.combine_with_host_directives(meta))
        } else {
            None
        };
        let t2_foreign_matcher = if has_foreign_imports {
            host_meta
                .as_ref()
                .and_then(|m| create_t2_foreign_component_matcher(m.foreign_imports.as_deref()))
        } else {
            None
        };

        let Some(scope) = scope else {
            return PreparedTypeCheckScope {
                shared_matcher: None,
                matcher_entries: Vec::new(),
                t2_foreign_matcher,
                pipes: Arc::new(IndexMap::new()),
                schemas: Vec::new(),
                is_poisoned: false,
                directives_on_host,
                has_scope: false,
            };
        };

        if let ComponentScope::NgModule(ng_scope) = &scope {
            let cache_key = ng_scope.ng_module.node;
            if let Some(cached) = self.scope_cache.read().unwrap().get(&cache_key).cloned() {
                return PreparedTypeCheckScope {
                    shared_matcher: Some(cached.matcher),
                    matcher_entries: Vec::new(),
                    t2_foreign_matcher,
                    pipes: cached.pipes,
                    schemas: cached.schemas,
                    is_poisoned: cached.is_poisoned,
                    directives_on_host,
                    has_scope: true,
                };
            }

            let mut matcher = SelectorMatcher::new();
            let mut directives = Vec::with_capacity(ng_scope.compilation.dependencies.len());
            let mut pipes = IndexMap::new();
            for dep in &ng_scope.compilation.dependencies {
                match dep {
                    super::api::ScopeDependency::Directive(meta) => {
                        if let Some((parsed, selectables)) = self.get_cached_matcher_entry(meta) {
                            matcher.add_selectables(&parsed, selectables);
                        }
                        let resolved = self
                            .get_type_check_directive_metadata(&meta.r#ref)
                            .map(|ext| {
                                apply_explicitly_deferred_directive(
                                    ext,
                                    meta.r#ref.clone(),
                                    meta.is_explicitly_deferred,
                                    meta.deferred_blocks.clone(),
                                )
                            })
                            .unwrap_or_else(|| (**meta).clone());
                        directives.push(resolved);
                    }
                    super::api::ScopeDependency::Pipe(pipe) => {
                        if let Some(name) = &pipe.name {
                            pipes.insert(name.clone(), (**pipe).clone());
                        }
                    }
                }
            }

            let matcher = Arc::new(matcher);
            let directives = Arc::new(directives);
            let pipes = Arc::new(pipes);
            let schemas = scope.schemas().to_vec();
            let is_poisoned = scope.is_poisoned();
            self.scope_cache.write().unwrap().insert(
                cache_key,
                CachedScopeCore {
                    matcher: Arc::clone(&matcher),
                    directives,
                    pipes: Arc::clone(&pipes),
                    schemas: schemas.clone(),
                    is_poisoned,
                },
            );

            return PreparedTypeCheckScope {
                shared_matcher: Some(matcher),
                matcher_entries: Vec::new(),
                t2_foreign_matcher,
                pipes,
                schemas,
                is_poisoned,
                directives_on_host,
                has_scope: true,
            };
        }

        let mut matcher_entries = Vec::new();
        let mut pipes = IndexMap::new();

        if let ComponentScope::Standalone(st_scope) = &scope {
            matcher_entries.reserve(
                st_scope.dependencies.len() + st_scope.deferred_dependencies.len(),
            );
            for dep in &st_scope.dependencies {
                match dep {
                    StandaloneScopeDependency::Directive(meta) => {
                        if let Some(entry) = self.get_cached_matcher_entry(meta) {
                            matcher_entries.push(entry);
                        }
                    }
                    StandaloneScopeDependency::Pipe(pipe) => {
                        if let Some(name) = &pipe.name {
                            pipes.insert(name.clone(), (**pipe).clone());
                        }
                    }
                    StandaloneScopeDependency::NgModule(_) => {}
                }
            }
            if !st_scope.deferred_dependencies.is_empty() {
                let mut seen: FxHashSet<P<Node>> =
                    st_scope.dependencies.iter().map(|d| d.ref_().node.node).collect();
                for def_dep in &st_scope.deferred_dependencies {
                    if !seen.insert(def_dep.ref_().node.node) {
                        continue;
                    }
                    match def_dep {
                        super::api::ScopeDependency::Directive(meta) => {
                            if let Some(entry) = self.get_cached_matcher_entry(meta) {
                                matcher_entries.push(entry);
                            }
                        }
                        super::api::ScopeDependency::Pipe(pipe) => {
                            if let Some(name) = &pipe.name {
                                pipes.insert(name.clone(), (**pipe).clone());
                            }
                        }
                    }
                }
            }
        }

        PreparedTypeCheckScope {
            shared_matcher: None,
            matcher_entries,
            t2_foreign_matcher,
            pipes: Arc::new(pipes),
            schemas: scope.schemas().to_vec(),
            is_poisoned: scope.is_poisoned(),
            directives_on_host,
            has_scope: true,
        }
    }

    fn get_type_check_directive_metadata(
        &self,
        ref_: &Reference<ClassDeclaration>,
    ) -> Option<DirectiveMeta> {
        Self::get_type_check_directive_metadata(self, ref_)
    }
}

fn apply_explicitly_deferred_directive(
    mut meta: DirectiveMeta,
    ref_: Reference<ClassDeclaration>,
    is_explicitly_deferred: bool,
    deferred_blocks: Option<IndexSet<String>>,
) -> DirectiveMeta {
    meta.r#ref = ref_;
    if is_explicitly_deferred {
        meta.is_explicitly_deferred = true;
        meta.deferred_blocks = deferred_blocks;
    }
    meta
}
