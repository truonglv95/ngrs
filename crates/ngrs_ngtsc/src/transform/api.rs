//! Core traits and data structures for Angular Ivy AST transformation and `TraitCompiler`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.

use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TRAIT_THREAD_TOKEN: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static THIS_TRAIT_THREAD_TOKEN: u64 =
        NEXT_TRAIT_THREAD_TOKEN.fetch_add(1, Ordering::Relaxed);
    static ACTIVE_TRAIT_OWNER_TOKEN: RefCell<Option<Arc<AtomicU64>>> =
        const { RefCell::new(None) };
}

/// Returns a unique monotonic token identifying the current OS thread.
#[inline]
pub fn current_trait_thread_token() -> u64 {
    THIS_TRAIT_THREAD_TOKEN.with(|&id| id)
}

/// RAII guard binding newly constructed [`TraitData`] values on the current thread to a shared
/// owner token (`Arc<AtomicU64>`) so exclusive ownership of an `NgCompiler` can be transferred
/// cleanly onto a background type-checking OS thread.
pub struct TraitOwnerScopeGuard {
    prev: Option<Arc<AtomicU64>>,
}

impl TraitOwnerScopeGuard {
    /// Enters a [`TraitOwnerScopeGuard`] setting `token` as the active [`TraitData`] owner.
    pub fn enter(token: Arc<AtomicU64>) -> Self {
        let prev = ACTIVE_TRAIT_OWNER_TOKEN.with(|cell| cell.borrow_mut().replace(token));
        Self { prev }
    }
}

impl Drop for TraitOwnerScopeGuard {
    fn drop(&mut self) {
        let prev = self.prev.take();
        ACTIVE_TRAIT_OWNER_TOKEN.with(|cell| {
            *cell.borrow_mut() = prev;
        });
    }
}

use ngrs_compiler::ConstantPool;
use ngrs_compiler::output::output_ast::{Expression, Statement, Type};
use ngrs_compiler::render3::util::R3CompiledExpression;
use ngrs_compiler::render3::view::api::{
    R3ComponentDeferMetadata, R3ComponentMetadata, R3DeferPerComponentDependency,
};
use rustc_hash::FxHashSet;
use tsrs_ast::{Node, SourceFile};
use tsrs_core::P;
use tsrs_printer::EmitContext;

use crate::diagnostics::{FatalDiagnosticError, NgDiagnostic};
use crate::imports::{Reexport, ReferenceEmitter};
use crate::incremental::semantic_graph::SemanticSymbolRef;
use crate::reflection::{ClassDeclaration, Decorator, ReflectionHost};
use crate::translator::ImportManager;

/// Specifies the compilation mode used for Angular Ivy compilation.
///
/// Mirrors `CompilationMode` in `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CompilationMode {
    /// Generates fully AOT compiled code using Ivy instructions (`ɵɵdefine*`).
    #[default]
    Full,
    /// Generates code using a stable intermediate format suitable for NPM (`ɵɵngDeclare*`).
    Partial,
    /// Generates code per individual source file without cross-file dependencies (dev workflow).
    Local,
}

/// Precedence controlling how a [`DecoratorHandler`] interacts with other handlers matching the
/// same class.
///
/// Mirrors `HandlerPrecedence` in `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandlerPrecedence {
    /// Cannot overlap: at most one `Primary` handler can match a given class. If more than one
    /// `Primary` handler matches a class, an `ErrorCode::DecoratorCollision` diagnostic is emitted.
    Primary,
    /// Can match any class, possibly alongside a single `Primary` handler and any number of other
    /// `Shared` handlers.
    Shared,
    /// Ignored if any `Primary` or `Shared` handler matches the class.
    Weak,
}

/// Type-erased, reference-counted payload stored in [`super::trait_::TraitRecord`] so
/// [`super::compilation::TraitCompiler`] can hold heterogeneous [`DecoratorHandler`]s while
/// keeping `ClassRecord` `Clone + Debug + Send + Sync` for incremental builds.
#[derive(Clone)]
pub struct TraitData {
    inner: Arc<dyn Any>,
    type_name: &'static str,
    owner_token: Arc<AtomicU64>,
}

// SAFETY: `downcast_ref` and `Drop` verify `current_trait_thread_token() == self.owner_token.load(...)`
// before accessing `self.inner`, preventing cross-thread dereference or drop of non-`Send`/`Sync`
// values unless exclusive compiler ownership was explicitly transferred via `adopt_current_thread`.
unsafe impl Send for TraitData {}
unsafe impl Sync for TraitData {}

impl TraitData {
    /// Wraps an arbitrary `'static` payload in a [`TraitData`].
    pub fn new<T: 'static>(value: T) -> Self {
        let cur_tok = current_trait_thread_token();
        let owner_token = ACTIVE_TRAIT_OWNER_TOKEN.with(|cell| {
            cell.borrow()
                .as_ref()
                .cloned()
                .unwrap_or_else(|| Arc::new(AtomicU64::new(cur_tok)))
        });
        Self {
            inner: Arc::new(value),
            type_name: std::any::type_name::<T>(),
            owner_token,
        }
    }

    /// Downcasts the stored payload back to `&T` on the owning thread.
    #[inline]
    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        assert_eq!(
            current_trait_thread_token(),
            self.owner_token.load(Ordering::Acquire),
            "TraitData<{}> accessed from a thread other than its owner",
            self.type_name
        );
        self.inner.downcast_ref::<T>()
    }

    /// Mutably downcasts the stored payload when uniquely owned (`Arc::strong_count == 1`).
    #[inline]
    pub fn downcast_mut<T: 'static>(&mut self) -> Option<&mut T> {
        assert_eq!(
            current_trait_thread_token(),
            self.owner_token.load(Ordering::Acquire),
            "TraitData<{}> accessed from a thread other than its owner",
            self.type_name
        );
        Arc::get_mut(&mut self.inner)?.downcast_mut::<T>()
    }

    /// Returns the Rust type name of the wrapped value for diagnostics and debug formatting.
    #[inline]
    pub const fn type_name(&self) -> &'static str {
        self.type_name
    }

    /// Updates the owning thread token for this [`TraitData`] to the current OS thread.
    ///
    /// # Safety
    /// Caller must hold exclusive access to all live [`TraitData`] clones sharing `self.owner_token`.
    #[inline]
    pub(crate) unsafe fn adopt_current_thread(&self) {
        self.owner_token
            .store(current_trait_thread_token(), Ordering::Release);
    }
}

impl Drop for TraitData {
    fn drop(&mut self) {
        if Arc::strong_count(&self.inner) == 1 {
            assert_eq!(
                current_trait_thread_token(),
                self.owner_token.load(Ordering::Acquire),
                "TraitData<{}> dropped on a thread other than its owner",
                self.type_name
            );
        }
    }
}

impl fmt::Debug for TraitData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TraitData").field(&self.type_name).finish()
    }
}

/// Output of detecting a trait on a class declaration during the first phase of compilation.
///
/// Mirrors `DetectResult<M>` in `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.
#[derive(Debug, Clone)]
pub struct DetectResult<M = TraitData> {
    /// AST node that triggered the match (typically a `Kind::Decorator` node), if any.
    pub trigger: Option<P<Node>>,
    /// Reflected [`Decorator`] recognized for this detection, if any.
    pub decorator: Option<Decorator>,
    /// Handler-specific metadata carried from `detect` into `preanalyze` and `analyze`.
    pub metadata: M,
}

impl<M> DetectResult<M> {
    /// Creates a new [`DetectResult`].
    pub fn new(trigger: Option<P<Node>>, decorator: Option<Decorator>, metadata: M) -> Self {
        Self {
            trigger,
            decorator,
            metadata,
        }
    }

    /// Transforms the inner `metadata` payload.
    pub fn map_metadata<N>(self, f: impl FnOnce(M) -> N) -> DetectResult<N> {
        DetectResult {
            trigger: self.trigger,
            decorator: self.decorator,
            metadata: f(self.metadata),
        }
    }
}

impl<M: 'static> DetectResult<M> {
    /// Type-erases `metadata` into [`TraitData`].
    pub fn into_erased(self) -> DetectResult<TraitData> {
        self.map_metadata(TraitData::new)
    }
}

/// Output of analyzing a class/decorator combination (`DecoratorHandler::analyze`).
///
/// Mirrors `AnalysisOutput<A>` in `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.
#[derive(Debug, Clone)]
pub struct AnalysisOutput<A> {
    /// Produced analysis payload (used as input to `register`, `resolve`, and `compile`), if any.
    pub analysis: Option<A>,
    /// Diagnostics uncovered during analysis, if any.
    pub diagnostics: Option<Vec<NgDiagnostic>>,
    /// Whether the analyzed declaration is standalone (`analysis.meta.isStandalone` in Angular).
    /// Standalone declarations are still resolved/compiled even when non-exported and
    /// `compile_non_exported_classes` is `false`.
    pub is_standalone: bool,
}

impl<A> Default for AnalysisOutput<A> {
    fn default() -> Self {
        Self {
            analysis: None,
            diagnostics: None,
            is_standalone: false,
        }
    }
}

impl<A> AnalysisOutput<A> {
    /// Creates an [`AnalysisOutput`] containing `analysis` and no diagnostics.
    pub fn of(analysis: A) -> Self {
        Self {
            analysis: Some(analysis),
            diagnostics: None,
            is_standalone: false,
        }
    }

    /// Creates an [`AnalysisOutput`] containing both `analysis` and `diagnostics`.
    pub fn with_diagnostics(analysis: A, diagnostics: Vec<NgDiagnostic>) -> Self {
        Self {
            analysis: Some(analysis),
            diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
            is_standalone: false,
        }
    }

    /// Creates a failed [`AnalysisOutput`] with `diagnostics` and no analysis payload.
    pub fn errors(diagnostics: Vec<NgDiagnostic>) -> Self {
        Self {
            analysis: None,
            diagnostics: Some(diagnostics),
            is_standalone: false,
        }
    }

    /// Creates an empty [`AnalysisOutput`] with neither analysis nor diagnostics.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Marks whether the analyzed class is standalone.
    #[must_use]
    pub fn with_standalone(mut self, is_standalone: bool) -> Self {
        self.is_standalone = is_standalone;
        self
    }
}

/// Output of resolving a trait across the whole program (`DecoratorHandler::resolve`).
///
/// Mirrors `ResolveResult<R>` in `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.
#[derive(Debug, Clone)]
pub struct ResolveResult<R = ()> {
    /// Alias re-exports to append to the class's containing `SourceFile`, if any.
    pub reexports: Option<Vec<Reexport>>,
    /// Diagnostics produced during resolution, if any.
    pub diagnostics: Option<Vec<NgDiagnostic>>,
    /// Resolution data passed to `type_check` and `compile_*`, if any.
    pub data: Option<R>,
}

impl<R> Default for ResolveResult<R> {
    fn default() -> Self {
        Self {
            reexports: None,
            diagnostics: None,
            data: None,
        }
    }
}

impl<R> ResolveResult<R> {
    /// Creates an empty [`ResolveResult`].
    pub fn empty() -> Self {
        Self::default()
    }

    /// Creates a [`ResolveResult`] carrying `data`.
    pub fn from_data(data: R) -> Self {
        Self {
            reexports: None,
            diagnostics: None,
            data: Some(data),
        }
    }

    /// Creates a [`ResolveResult`] carrying `diagnostics`.
    pub fn from_diagnostics(diagnostics: Vec<NgDiagnostic>) -> Self {
        Self {
            reexports: None,
            diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
            data: None,
        }
    }

    /// Attaches `diagnostics` to this [`ResolveResult`].
    #[must_use]
    pub fn with_diagnostics(mut self, diagnostics: Vec<NgDiagnostic>) -> Self {
        if !diagnostics.is_empty() {
            self.diagnostics
                .get_or_insert_with(Vec::new)
                .extend(diagnostics);
        }
        self
    }

    /// Attaches `reexports` to this [`ResolveResult`].
    #[must_use]
    pub fn with_reexports(mut self, reexports: Vec<Reexport>) -> Self {
        if !reexports.is_empty() {
            self.reexports = Some(reexports);
        }
        self
    }
}

/// Description of a static Ivy field (and optional trailing statements) to add to a class,
/// including its `.d.ts` type annotation.
///
/// Mirrors `CompileResult` in `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.
#[derive(Debug, Clone)]
pub struct CompileResult {
    /// Name of the static class field (e.g. `"ɵfac"`, `"ɵcmp"`, `"ɵdir"`, `"ɵpipe"`, `"ɵprov"`, `"ɵmod"`).
    pub name: String,
    /// Runtime initializer expression (`None` for type-only `.d.ts` fields like `ngAcceptInputType_*`).
    pub initializer: Option<Expression>,
    /// Additional statements emitted immediately after the `ClassDeclaration` (e.g. `ɵsetClassMetadata` IIFE).
    pub statements: Vec<Statement>,
    /// Output AST type of the static field for `.d.ts` declaration emission.
    pub type_: Type,
    /// `ImportDeclaration` AST nodes that can be elided because their symbols are loaded via `@defer` dynamic imports.
    pub deferrable_imports: Option<FxHashSet<P<Node>>>,
    /// Any diagnostics emitted during the `compile` phase.
    pub diagnostics: Vec<NgDiagnostic>,
}

impl CompileResult {
    /// Creates a new [`CompileResult`] with no deferrable imports or diagnostics.
    pub fn new(
        name: impl Into<String>,
        initializer: Option<Expression>,
        statements: Vec<Statement>,
        type_: Type,
    ) -> Self {
        Self {
            name: name.into(),
            initializer,
            statements,
            type_,
            deferrable_imports: None,
            diagnostics: Vec::new(),
        }
    }

    /// Creates a type-only [`CompileResult`] (`initializer: None`, `statements: vec![]`) emitted
    /// only in `.d.ts` declarations (e.g. `static ngAcceptInputType_foo: ...;`).
    pub fn type_only(name: impl Into<String>, type_: Type) -> Self {
        Self::new(name, None, Vec::new(), type_)
    }

    /// Attaches `deferrable_imports` to this [`CompileResult`].
    #[must_use]
    pub fn with_deferrable_imports(
        mut self,
        deferrable_imports: Option<FxHashSet<P<Node>>>,
    ) -> Self {
        self.deferrable_imports = deferrable_imports;
        self
    }

    /// Attaches `diagnostics` to this [`CompileResult`].
    #[must_use]
    pub fn with_diagnostics(mut self, diagnostics: Vec<NgDiagnostic>) -> Self {
        self.diagnostics = diagnostics;
        self
    }
}

/// Interface between an Angular decorator compiler (`@Component`, `@Directive`, `@Pipe`,
/// `@Injectable`, `@NgModule`, etc.) and [`super::compilation::TraitCompiler`].
///
/// Strongly-typed handlers implement this trait directly with associated types `Metadata`,
/// `Analysis`, and `Resolution`; a blanket implementation automatically adapts every
/// `T: DecoratorHandler` to the object-safe [`DynDecoratorHandler`] trait stored by `TraitCompiler`.
///
/// Mirrors `DecoratorHandler<D, A, S, R>` in `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.
pub trait DecoratorHandler {
    /// Decorator metadata produced by [`Self::detect`].
    type Metadata: 'static;
    /// Analysis metadata produced by [`Self::analyze`].
    type Analysis: 'static;
    /// Resolution metadata produced by [`Self::resolve`] (`()` when unused).
    type Resolution: 'static;

    /// Unique name of this handler (e.g. `"ComponentDecoratorHandler"`).
    fn name(&self) -> &str;

    /// Precedence of this handler when multiple handlers match the same class.
    fn precedence(&self) -> HandlerPrecedence;

    /// Scans reflected class `decorators` and determines if this handler applies to `node`.
    fn detect(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<Self::Metadata>>;

    /// Performs optional pre-analysis (e.g. preloading external component resources).
    fn preanalyze(
        &self,
        _node: &ClassDeclaration,
        _metadata: &Self::Metadata,
    ) -> Result<(), FatalDiagnosticError> {
        Ok(())
    }

    /// Performs pure static analysis on the matched class/decorator combination.
    fn analyze(
        &self,
        node: &ClassDeclaration,
        metadata: &Self::Metadata,
    ) -> Result<AnalysisOutput<Self::Analysis>, FatalDiagnosticError>;

    /// Returns whether `analysis` represents a standalone component, directive, or pipe.
    fn is_standalone(&self, _analysis: &Self::Analysis) -> bool {
        false
    }

    /// Produces an optional [`SemanticSymbolRef`] representing `node` in the semantic dependency
    /// graph (only `HandlerPrecedence::Primary` handlers may return `Some`).
    fn symbol(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
    ) -> Option<SemanticSymbolRef> {
        None
    }

    /// Records analyzed metadata in global compilation registries (`MetadataRegistry`,
    /// `LocalModuleScopeRegistry`, `InjectableClassRegistry`, etc.). Runs even when analysis is
    /// reused from a prior incremental build.
    fn register(&self, _node: &ClassDeclaration, _analysis: &Self::Analysis) {}

    /// Performs whole-program resolution after all files have been analyzed and registered.
    fn resolve(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _symbol: Option<&SemanticSymbolRef>,
    ) -> Result<ResolveResult<Self::Resolution>, FatalDiagnosticError> {
        Ok(ResolveResult::default())
    }

    /// Reacts to a modified external resource file without re-running TypeScript analysis.
    fn update_resources(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) {
    }

    /// Variant of [`Self::update_resources`] returning an updated `Self::Analysis` snapshot when
    /// analysis data is replaced in-place (used by `ComponentDecoratorHandler`).
    fn update_resources_with_replacement(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
    ) -> Option<Self::Analysis> {
        self.update_resources(node, analysis, resolution);
        None
    }

    /// Registers indexing information into an `IndexingContext` (type-erased as `&mut dyn Any`).
    fn index(
        &self,
        _context: &mut dyn Any,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) {
    }

    /// Extracts i18n messages into an `Xi18nContext` (type-erased as `&mut dyn Any`).
    fn xi18n(&self, _bundle: &mut dyn Any, _node: &ClassDeclaration, _analysis: &Self::Analysis) {}

    /// Generates template type-checking code into a `TypeCheckContext` (type-erased as `&mut dyn Any`).
    fn type_check(
        &self,
        _ctx: &mut dyn Any,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) {
    }

    /// Runs extended template checks on `component`.
    fn extended_template_check(
        &self,
        _component: &ClassDeclaration,
        _extended_template_checker: &mut dyn Any,
    ) -> Vec<NgDiagnostic> {
        Vec::new()
    }

    /// Runs template semantics checks on `component`.
    fn template_semantics_check(
        &self,
        _component: &ClassDeclaration,
        _template_semantics_checker: &mut dyn Any,
    ) -> Vec<NgDiagnostic> {
        Vec::new()
    }

    /// Generates full AOT Ivy definition fields (`ɵfac`, `ɵcmp`, `ɵdir`, `ɵpipe`, `ɵprov`, `ɵmod`, etc.).
    fn compile_full(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult>;

    /// Generates partial Ivy linker declarations (`ɵɵngDeclare*`), or `None` to fall back to
    /// [`Self::compile_full`].
    fn compile_partial(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) -> Option<Vec<CompileResult>> {
        None
    }

    /// Generates single-file local compilation output, defaulting to [`Self::compile_full`].
    fn compile_local(
        &self,
        node: &ClassDeclaration,
        analysis: &Self::Analysis,
        resolution: Option<&Self::Resolution>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        self.compile_full(node, analysis, resolution, constant_pool)
    }

    /// Generates an HMR update `FunctionDeclaration` AST node, if supported.
    fn compile_hmr_update_declaration(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
    ) -> Option<P<Node>> {
        None
    }

    /// Optional hook extracting thread-safe component inputs for parallel precompilation.
    fn prepare_component_precompile(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _resolution: Option<&Self::Resolution>,
        _mode: CompilationMode,
    ) -> Option<PreparedComponentPrecompile> {
        None
    }

    /// Stores a precompiled component output produced on a worker thread.
    fn store_precompiled_component(&self, _output: PrecompiledComponentOutput) {}

    /// Optional parallel pre-analysis hook preloading external resources and pre-parsing component
    /// templates across worker threads prior to synchronous analysis.
    fn preparse_templates_parallel(
        &self,
        _files: &[P<SourceFile>],
        _preload_resources: &dyn Fn(&[(String, String)]),
    ) {
    }

    /// Optional parallel pre-analysis hook preloading external resources, pre-parsing component
    /// templates, and running full static `@Component` analysis across worker threads.
    fn preanalyze_components_parallel(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
        ctx: Option<&ParallelAnalysisContext<'_>>,
    ) {
        let _ = ctx;
        self.preparse_templates_parallel(files, preload_resources);
    }

    /// Attempts to reuse `prior_resolution` for an adopted trait whose own file and semantic
    /// dependencies had no public API changes, re-linking semantic graph edges in place.
    fn try_reuse_prior_resolution(
        &self,
        _node: &ClassDeclaration,
        _analysis: &Self::Analysis,
        _symbol: Option<&SemanticSymbolRef>,
        _prior_symbol: Option<&SemanticSymbolRef>,
        _prior_resolution: &Self::Resolution,
    ) -> bool {
        false
    }

    /// Optional parallel pre-resolution hook computing pure `SelectorMatcher` + `R3TargetBinder`
    /// template bindings across worker threads when many components require resolution.
    fn preresolve_components_parallel(&self, _items: &[(ClassDeclaration, &Self::Analysis)]) {}

    /// Optional parallel pre-resolution hook computing both component compilation scopes and
    /// `SelectorMatcher` + `R3TargetBinder` bindings (plus optional TCB pre-bindings) across
    /// worker threads.
    fn preresolve_components_parallel_with_scope<'r>(
        &self,
        items: &[(ClassDeclaration, &Self::Analysis)],
        par_scope_reader: Option<&(dyn crate::scope::ComponentScopeReader + Sync)>,
        par_tc_scope_reg: Option<&(dyn crate::scope::TypeCheckScopeLookup + Sync)>,
        make_ref_emitter: Option<&'r (dyn Fn() -> crate::imports::ReferenceEmitter<'r> + Sync)>,
    ) {
        let _ = (par_scope_reader, par_tc_scope_reg, make_ref_emitter);
        self.preresolve_components_parallel(items);
    }

    /// Optional parallel pre-TCB hook building `SelectorMatcher` + `R3TargetBinder::bind` targets
    /// across worker threads before `generate_all_type_check_blocks`.
    fn prebind_typecheck_parallel(&self, _items: &[(ClassDeclaration, &Self::Analysis)]) {}

    /// Optional parallel pre-TCB hook computing both `PreparedTypeCheckScope` / `HostElement` and
    /// `SelectorMatcher` + `R3TargetBinder::bind` targets across worker threads.
    fn prebind_typecheck_parallel_with_scope(
        &self,
        items: &[(ClassDeclaration, &Self::Analysis)],
        par_tc_scope_reg: Option<&(dyn crate::scope::TypeCheckScopeLookup + Sync)>,
    ) {
        let _ = par_tc_scope_reg;
        self.prebind_typecheck_parallel(items);
    }
}

/// Thread-safe reflection, reference-emitter, and dependency-tracking context passed to
/// [`DecoratorHandler::preanalyze_components_parallel`].
pub struct ParallelAnalysisContext<'a> {
    pub reflector: &'a crate::reflection::ParallelProgramReflectionHost,
    pub make_ref_emitter: &'a (dyn Fn() -> crate::imports::ReferenceEmitter<'a> + Sync),
    pub dep_tracker: Option<&'a (dyn crate::partial_evaluator::DependencyTracker + Sync)>,
    pub par_resource_loader:
        Option<&'a (dyn crate::annotations::component::ComponentResourceLoader + Sync)>,
    pub can_full_preanalyze: bool,
}

/// Pre-built or deferred factory, class-metadata, and input-transform fields allowing a worker
/// thread to run `compile_component_from_metadata` and assemble final [`CompileResult`]s on the fly
/// without retaining all `R3CompiledExpression` and `ɵsetClassMetadata` Output ASTs in memory
/// simultaneously.
#[allow(clippy::large_enum_variant)]
pub enum StreamingComponentShell {
    Eager {
        fac: CompileResult,
        class_metadata_stmt: Option<Statement>,
        debug_info_stmt: Option<Statement>,
        input_transform_fields: Vec<CompileResult>,
        deferrable_imports: Option<FxHashSet<P<Node>>>,
    },
    Deferred {
        class_metadata: Option<ngrs_compiler::render3::r3_class_metadata_compiler::R3ClassMetadata>,
        class_debug_info: Option<ngrs_compiler::render3::R3ClassDebugInfo>,
        input_transform_fields: Vec<CompileResult>,
        deferrable_imports: Option<FxHashSet<P<Node>>>,
    },
}

impl StreamingComponentShell {
    #[inline]
    pub fn deferrable_imports(&self) -> Option<&FxHashSet<P<Node>>> {
        match self {
            Self::Eager {
                deferrable_imports, ..
            }
            | Self::Deferred {
                deferrable_imports, ..
            } => deferrable_imports.as_ref(),
        }
    }

    #[inline]
    pub fn input_transform_fields(&self) -> &[CompileResult] {
        match self {
            Self::Eager {
                input_transform_fields,
                ..
            }
            | Self::Deferred {
                input_transform_fields,
                ..
            } => input_transform_fields,
        }
    }
}

/// Thread-safe component compilation inputs extracted on the main thread for parallel 75-phase
/// template IR + `ShadowCss` compilation across worker threads.
pub struct PreparedComponentPrecompile {
    pub class_decl: ClassDeclaration,
    pub meta: R3ComponentMetadata,
    pub per_component_deferred_deps: Option<Vec<R3DeferPerComponentDependency>>,
    pub defer: R3ComponentDeferMetadata,
    pub streaming_shell: Option<StreamingComponentShell>,
}

/// Completed parallel component compilation output ready to be consumed during AST transformation.
pub struct PrecompiledComponentOutput {
    pub class_decl: ClassDeclaration,
    pub def: R3CompiledExpression,
    pub per_component_deferred_deps: Option<Vec<R3DeferPerComponentDependency>>,
    pub defer: R3ComponentDeferMetadata,
}

/// Object-safe erased [`DecoratorHandler`] trait stored by [`super::compilation::TraitCompiler`].
///
/// Automatically implemented for all `H: DecoratorHandler`.
pub trait DynDecoratorHandler {
    fn name(&self) -> &str;
    fn precedence(&self) -> HandlerPrecedence;
    fn detect_erased(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<TraitData>>;
    fn preanalyze_erased(
        &self,
        node: &ClassDeclaration,
        metadata: &TraitData,
    ) -> Result<(), FatalDiagnosticError>;
    fn analyze_erased(
        &self,
        node: &ClassDeclaration,
        metadata: &TraitData,
    ) -> Result<AnalysisOutput<TraitData>, FatalDiagnosticError>;
    fn symbol_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
    ) -> Option<SemanticSymbolRef>;
    fn register_erased(&self, node: &ClassDeclaration, analysis: &TraitData);
    fn resolve_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        symbol: Option<&SemanticSymbolRef>,
    ) -> Result<ResolveResult<TraitData>, FatalDiagnosticError>;
    fn update_resources_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    ) -> Option<TraitData>;
    fn index_erased(
        &self,
        context: &mut dyn Any,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    );
    fn xi18n_erased(&self, bundle: &mut dyn Any, node: &ClassDeclaration, analysis: &TraitData);
    fn type_check_erased(
        &self,
        ctx: &mut dyn Any,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    );
    fn extended_template_check_erased(
        &self,
        component: &ClassDeclaration,
        checker: &mut dyn Any,
    ) -> Vec<NgDiagnostic>;
    fn template_semantics_check_erased(
        &self,
        component: &ClassDeclaration,
        checker: &mut dyn Any,
    ) -> Vec<NgDiagnostic>;
    fn compile_full_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult>;
    fn compile_partial_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    ) -> Option<Vec<CompileResult>>;
    fn compile_local_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult>;
    fn compile_hmr_update_declaration_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    ) -> Option<P<Node>>;
    fn prepare_component_precompile_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
        mode: CompilationMode,
    ) -> Option<PreparedComponentPrecompile>;
    fn store_precompiled_component_erased(&self, output: PrecompiledComponentOutput);
    fn preparse_templates_parallel_erased(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
    );
    fn preanalyze_components_parallel_erased(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
        ctx: Option<&ParallelAnalysisContext<'_>>,
    );
    fn try_reuse_prior_resolution_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        symbol: Option<&SemanticSymbolRef>,
        prior_symbol: Option<&SemanticSymbolRef>,
        prior_resolution: &TraitData,
    ) -> bool;
    fn preresolve_components_parallel_erased(&self, items: &[(ClassDeclaration, TraitData)]);
    fn preresolve_components_parallel_with_scope_erased<'r>(
        &self,
        items: &[(ClassDeclaration, TraitData)],
        par_scope_reader: Option<&(dyn crate::scope::ComponentScopeReader + Sync)>,
        par_tc_scope_reg: Option<&(dyn crate::scope::TypeCheckScopeLookup + Sync)>,
        make_ref_emitter: Option<&'r (dyn Fn() -> crate::imports::ReferenceEmitter<'r> + Sync)>,
    );
    fn prebind_typecheck_parallel_erased(&self, items: &[(ClassDeclaration, TraitData)]);
    fn prebind_typecheck_parallel_with_scope_erased(
        &self,
        items: &[(ClassDeclaration, TraitData)],
        par_tc_scope_reg: Option<&(dyn crate::scope::TypeCheckScopeLookup + Sync)>,
    );
}

impl<H: DecoratorHandler> DynDecoratorHandler for H {
    fn name(&self) -> &str {
        DecoratorHandler::name(self)
    }

    fn precedence(&self) -> HandlerPrecedence {
        DecoratorHandler::precedence(self)
    }

    fn detect_erased(
        &self,
        node: &ClassDeclaration,
        decorators: Option<&[Decorator]>,
    ) -> Option<DetectResult<TraitData>> {
        DecoratorHandler::detect(self, node, decorators).map(DetectResult::into_erased)
    }

    fn preanalyze_erased(
        &self,
        node: &ClassDeclaration,
        metadata: &TraitData,
    ) -> Result<(), FatalDiagnosticError> {
        let meta = metadata
            .downcast_ref::<H::Metadata>()
            .expect("TraitData metadata type mismatch in preanalyze");
        DecoratorHandler::preanalyze(self, node, meta)
    }

    fn analyze_erased(
        &self,
        node: &ClassDeclaration,
        metadata: &TraitData,
    ) -> Result<AnalysisOutput<TraitData>, FatalDiagnosticError> {
        let meta = metadata
            .downcast_ref::<H::Metadata>()
            .expect("TraitData metadata type mismatch in analyze");
        let output = DecoratorHandler::analyze(self, node, meta)?;
        let standalone = output.is_standalone
            || output
                .analysis
                .as_ref()
                .is_some_and(|a| DecoratorHandler::is_standalone(self, a));
        Ok(AnalysisOutput {
            analysis: output.analysis.map(TraitData::new),
            diagnostics: output.diagnostics,
            is_standalone: standalone,
        })
    }

    fn symbol_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
    ) -> Option<SemanticSymbolRef> {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in symbol");
        DecoratorHandler::symbol(self, node, a)
    }

    fn register_erased(&self, node: &ClassDeclaration, analysis: &TraitData) {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in register");
        DecoratorHandler::register(self, node, a);
    }

    fn resolve_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        symbol: Option<&SemanticSymbolRef>,
    ) -> Result<ResolveResult<TraitData>, FatalDiagnosticError> {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in resolve");
        let res = DecoratorHandler::resolve(self, node, a, symbol)?;
        Ok(ResolveResult {
            reexports: res.reexports,
            diagnostics: res.diagnostics,
            data: res.data.map(TraitData::new),
        })
    }

    fn update_resources_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    ) -> Option<TraitData> {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in update_resources");
        let r = resolution.and_then(|d| d.downcast_ref::<H::Resolution>());
        DecoratorHandler::update_resources_with_replacement(self, node, a, r).map(TraitData::new)
    }

    fn index_erased(
        &self,
        context: &mut dyn Any,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    ) {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in index");
        let r = resolution.and_then(|d| d.downcast_ref::<H::Resolution>());
        DecoratorHandler::index(self, context, node, a, r);
    }

    fn xi18n_erased(&self, bundle: &mut dyn Any, node: &ClassDeclaration, analysis: &TraitData) {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in xi18n");
        DecoratorHandler::xi18n(self, bundle, node, a);
    }

    fn type_check_erased(
        &self,
        ctx: &mut dyn Any,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    ) {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in type_check");
        let r = resolution.and_then(|d| d.downcast_ref::<H::Resolution>());
        DecoratorHandler::type_check(self, ctx, node, a, r);
    }

    fn extended_template_check_erased(
        &self,
        component: &ClassDeclaration,
        checker: &mut dyn Any,
    ) -> Vec<NgDiagnostic> {
        DecoratorHandler::extended_template_check(self, component, checker)
    }

    fn template_semantics_check_erased(
        &self,
        component: &ClassDeclaration,
        checker: &mut dyn Any,
    ) -> Vec<NgDiagnostic> {
        DecoratorHandler::template_semantics_check(self, component, checker)
    }

    fn compile_full_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in compile_full");
        let r = resolution.and_then(|d| d.downcast_ref::<H::Resolution>());
        DecoratorHandler::compile_full(self, node, a, r, constant_pool)
    }

    fn compile_partial_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    ) -> Option<Vec<CompileResult>> {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in compile_partial");
        let r = resolution.and_then(|d| d.downcast_ref::<H::Resolution>());
        DecoratorHandler::compile_partial(self, node, a, r)
    }

    fn compile_local_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
        constant_pool: &mut ConstantPool,
    ) -> Vec<CompileResult> {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in compile_local");
        let r = resolution.and_then(|d| d.downcast_ref::<H::Resolution>());
        DecoratorHandler::compile_local(self, node, a, r, constant_pool)
    }

    fn compile_hmr_update_declaration_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
    ) -> Option<P<Node>> {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in compile_hmr_update_declaration");
        let r = resolution.and_then(|d| d.downcast_ref::<H::Resolution>());
        DecoratorHandler::compile_hmr_update_declaration(self, node, a, r)
    }

    fn prepare_component_precompile_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        resolution: Option<&TraitData>,
        mode: CompilationMode,
    ) -> Option<PreparedComponentPrecompile> {
        let a = analysis
            .downcast_ref::<H::Analysis>()
            .expect("TraitData analysis type mismatch in prepare_component_precompile");
        let r = resolution.and_then(|d| d.downcast_ref::<H::Resolution>());
        DecoratorHandler::prepare_component_precompile(self, node, a, r, mode)
    }

    fn store_precompiled_component_erased(&self, output: PrecompiledComponentOutput) {
        DecoratorHandler::store_precompiled_component(self, output);
    }

    fn preparse_templates_parallel_erased(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
    ) {
        DecoratorHandler::preparse_templates_parallel(self, files, preload_resources);
    }

    fn preanalyze_components_parallel_erased(
        &self,
        files: &[P<SourceFile>],
        preload_resources: &dyn Fn(&[(String, String)]),
        ctx: Option<&ParallelAnalysisContext<'_>>,
    ) {
        DecoratorHandler::preanalyze_components_parallel(self, files, preload_resources, ctx);
    }

    fn try_reuse_prior_resolution_erased(
        &self,
        node: &ClassDeclaration,
        analysis: &TraitData,
        symbol: Option<&SemanticSymbolRef>,
        prior_symbol: Option<&SemanticSymbolRef>,
        prior_resolution: &TraitData,
    ) -> bool {
        let Some(a) = analysis.downcast_ref::<H::Analysis>() else {
            return false;
        };
        let Some(pr) = prior_resolution.downcast_ref::<H::Resolution>() else {
            return false;
        };
        DecoratorHandler::try_reuse_prior_resolution(self, node, a, symbol, prior_symbol, pr)
    }

    fn preresolve_components_parallel_erased(&self, items: &[(ClassDeclaration, TraitData)]) {
        self.preresolve_components_parallel_with_scope_erased(items, None, None, None);
    }

    fn preresolve_components_parallel_with_scope_erased<'r>(
        &self,
        items: &[(ClassDeclaration, TraitData)],
        par_scope_reader: Option<&(dyn crate::scope::ComponentScopeReader + Sync)>,
        par_tc_scope_reg: Option<&(dyn crate::scope::TypeCheckScopeLookup + Sync)>,
        make_ref_emitter: Option<&'r (dyn Fn() -> crate::imports::ReferenceEmitter<'r> + Sync)>,
    ) {
        if items.is_empty() {
            return;
        }
        let mut typed_items: Vec<(ClassDeclaration, &H::Analysis)> =
            Vec::with_capacity(items.len());
        for (decl, data) in items {
            if let Some(a) = data.downcast_ref::<H::Analysis>() {
                typed_items.push((decl.clone(), a));
            }
        }
        if !typed_items.is_empty() {
            DecoratorHandler::preresolve_components_parallel_with_scope(
                self,
                &typed_items,
                par_scope_reader,
                par_tc_scope_reg,
                make_ref_emitter,
            );
        }
    }

    fn prebind_typecheck_parallel_erased(&self, items: &[(ClassDeclaration, TraitData)]) {
        self.prebind_typecheck_parallel_with_scope_erased(items, None);
    }

    fn prebind_typecheck_parallel_with_scope_erased(
        &self,
        items: &[(ClassDeclaration, TraitData)],
        par_tc_scope_reg: Option<&(dyn crate::scope::TypeCheckScopeLookup + Sync)>,
    ) {
        if items.is_empty() {
            return;
        }
        let mut typed_items: Vec<(ClassDeclaration, &H::Analysis)> =
            Vec::with_capacity(items.len());
        for (decl, data) in items {
            if let Some(a) = data.downcast_ref::<H::Analysis>() {
                typed_items.push((decl.clone(), a));
            }
        }
        if !typed_items.is_empty() {
            DecoratorHandler::prebind_typecheck_parallel_with_scope(
                self,
                &typed_items,
                par_tc_scope_reg,
            );
        }
    }
}

/// Identifies shim (`ngtypecheck`, `ngfactory`, etc.) and resource `SourceFile`s that
/// [`super::compilation::TraitCompiler`] should skip during analysis.
///
/// Mirrors `SourceFileTypeIdentifier` in `@angular/compiler-cli/src/ngtsc/core/api`.
pub trait SourceFileTypeIdentifier {
    /// Returns `true` if `sf` is a compiler-generated shim file.
    fn is_shim(&self, sf: P<SourceFile>) -> bool;

    /// Returns `true` if `sf` represents an external component resource file.
    fn is_resource(&self, sf: P<SourceFile>) -> bool;
}

/// Default [`SourceFileTypeIdentifier`] treating all non-`.d.ts` files as ordinary source files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoopSourceFileTypeIdentifier;

impl SourceFileTypeIdentifier for NoopSourceFileTypeIdentifier {
    fn is_shim(&self, _sf: P<SourceFile>) -> bool {
        false
    }

    fn is_resource(&self, _sf: P<SourceFile>) -> bool {
        false
    }
}

/// Transformer interface applied to `ClassDeclaration`s in `.d.ts` declaration files.
///
/// Mirrors `DtsTransform` in `@angular/compiler-cli/src/ngtsc/transform/src/api.ts`.
pub trait DtsTransform {
    fn transform_class(
        &self,
        clazz: P<Node>,
        elements: &[P<Node>],
        reflector: &dyn ReflectionHost,
        ref_emitter: &ReferenceEmitter<'_>,
        imports: &mut ImportManager,
        emit_context: Option<P<EmitContext>>,
    ) -> P<Node> {
        let _ = (elements, reflector, ref_emitter, imports, emit_context);
        clazz
    }
}

pub use super::declaration::DtsTransformRegistry;
