//! `NgCompiler` — Top-level Angular Ivy (`ngtsc`) compiler orchestrator!
//!
//! Constructs and wires together `tsrs_compiler::Program`, `TypeScriptReflectionHost`,
//! `PartialEvaluator`, `LocalMetadataRegistry` + `DtsMetadataReader` (`CompoundMetadataReader`),
//! `LocalModuleScopeRegistry` + `MetadataDtsModuleScopeResolver` +
//! `StandaloneComponentScopeReader` (`CompoundComponentScopeReader`), `ResourceRegistry`,
//! `InjectableClassRegistry`, `ReferenceEmitter`, `ImportGraph` & `CycleAnalyzer`,
//! `TraitCompiler` (with `ComponentDecoratorHandler`, `DirectiveDecoratorHandler`,
//! `PipeDecoratorHandler`, `InjectableDecoratorHandler`, `NgModuleDecoratorHandler`, and
//! `InjectableServiceHandler`), `SourceFileValidator`, and `IncrementalCompilation`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use indexmap::{IndexMap, IndexSet};
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    ExternalModuleIndicatorOptions, SourceFile, SourceFileParseOptions, get_source_file_of_node,
};
use tsrs_compiler::{Context, EmitOnly, EmitOptions, Program, WriteFileData};
use tsrs_core::{
    CompilerOptions, P, ScriptKind, Tristate,
    tspath,
};
use tsrs_parser::parse_source_file;
use tsrs_tsoptions::outputpaths::{self, ForceEmitPaths};

use crate::annotations::{
    ComponentDecoratorHandler, ComponentHandlerOptions, ComponentSymbol,
    DirectiveDecoratorHandler, DirectiveHandlerOptions, InjectableClassRegistry,
    InjectableDecoratorHandler, InjectableHandlerOptions, InjectableServiceHandler,
    InjectableServiceHandlerOptions, JitDeclarationRegistry, NgModuleDecoratorHandler,
    NgModuleHandlerOptions, NoopReferencesRegistry, PipeDecoratorHandler, PipeHandlerOptions,
    ReferencesRegistry,
};
use crate::cycles::{CycleAnalyzer, CycleHandlingStrategy, ImportGraph};
use crate::diagnostics::{
    NgDiagnostic, NgDiagnosticMessageText, add_diagnostic_details,
    error_code_with_guide_from_diagnostic_code,
};
use crate::docs::{DocEntry, DocsExtractor};
use crate::entry_point::{PrivateExportChecker, ReferenceGraph};
use crate::file_system::testing::MockFileSystemPosix;
use crate::file_system::{
    AbsoluteFsPath, CanonicalFileNameProvider, FileSystem, LogicalFileSystem, set_file_system,
};
use crate::imports::{
    AbsoluteModuleStrategy, AliasingHost, DefaultImportTracker, DeferredSymbolTracker,
    FnUnifiedModulesHost, ImportFlags, ImportedSymbolsTracker,
    LocalCompilationExtraImportsTracker, LocalIdentifierStrategy, LogicalProjectStrategy,
    ModuleResolver, PrivateExportAliasingHost, Reference, ReferenceEmitResult,
    ReferenceEmitStrategy, ReferenceEmitter, RelativePathStrategy, UnifiedModulesStrategy,
};
use crate::incremental::semantic_graph::SemanticDepGraphUpdater;
use crate::incremental::{
    IncrementalBuild, IncrementalCompilation, IncrementalState, path_str_to_abs_path,
    source_file_to_abs_path,
};
use crate::indexer::{IndexedComponent, NgtscIndexingContext};
use crate::metadata::{
    CompoundMetadataReader, CompoundMetadataRegistry, DirectiveMeta, DirectiveResources,
    DtsMetadataReader, ExportedProviderStatusResolver, LocalMetadataRegistry, MetadataReader,
    NgModuleIndexImpl, NgModuleMeta, PipeMeta, ResourceRegistry,
};
use crate::partial_evaluator::{DependencyTracker as EvaluatorDepTracker, PartialEvaluator};
use crate::perf::{NOOP_PERF_RECORDER, PerfPhase, PerfRecorder, noop_perf_recorder};
use crate::program_driver::TsCreateProgramDriver;
use crate::reflection::{ClassDeclaration, DeclarationNode, ReflectionHost, TypeScriptReflectionHost};
use crate::scope::{
    CompoundComponentScopeReader, LocalModuleScopeRegistry, MetadataDtsModuleScopeResolver,
    StandaloneComponentScopeReader, TypeCheckScopeRegistry,
};
use crate::transform::{
    ClassRecord, CompilationMode, DtsTransformRegistry, IvyTransformOptions,
    SourceFileTypeIdentifier, TraitCompiler, TraitCompilerOptions, alias_transform,
    angular_jit_application_transform, emit_ivy_js, ivy_source_file_transformer,
    transform_dts_source_file,
};
use crate::translator::{default_translator_emit_context, print_node, print_source_file};
use crate::typecheck::api::{
    ErasedTypeCheckContext, OptimizeFor, ProgramTypeCheckAdapter, TemplateTypeChecker,
    TypeCheckContext,
};
use crate::typecheck::extended::{ErasedExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use crate::typecheck::{FileTypeCheckingData, TemplateTypeCheckerImpl};
use crate::util::typescript::{get_source_file, is_dts_path};
use crate::validation::{SimpleTemplateUsageTracker, SourceFileValidator};

use super::adapter::NgCompilerAdapter;
use super::host::NgCompilerHost;
use super::options::NgCompilerOptions;

/// Minimal built-in `@angular/core` declaration stub automatically provided by
/// [`NgCompiler::from_files_in_memory`] when the caller does not supply
/// `/node_modules/@angular/core/index.d.ts`.
pub const DEFAULT_ANGULAR_CORE_DTS: &str = r"
declare global {
    interface Object {}
    interface Function {}
    interface CallableFunction extends Function {}
    interface NewableFunction extends Function {}
    interface IArguments {}
    interface Number {}
    interface Boolean {}
    interface Symbol {}
    interface SymbolConstructor {
        readonly iterator: unique symbol;
    }
    var Symbol: SymbolConstructor;
    interface IteratorYieldResult<TYield> {
        done?: false;
        value: TYield;
    }
    interface IteratorReturnResult<TReturn> {
        done: true;
        value: TReturn;
    }
    type IteratorResult<T, TReturn = any> = IteratorYieldResult<T> | IteratorReturnResult<TReturn>;
    interface Iterator<T, TReturn = any, TNext = undefined> {
        next(...args: [] | [TNext]): IteratorResult<T, TReturn>;
    }
    interface Iterable<T> {
        [Symbol.iterator](): Iterator<T>;
    }
    interface IterableIterator<T> extends Iterator<T> {
        [Symbol.iterator](): IterableIterator<T>;
    }
    interface String {
        readonly length: number;
        toUpperCase(): string;
        toLowerCase(): string;
        trim(): string;
    }
    interface Array<T> {
        readonly length: number;
        [n: number]: T;
        [Symbol.iterator](): IterableIterator<T>;
        push(...items: T[]): number;
        map<U>(callbackfn: (value: T, index: number, array: T[]) => U): U[];
    }
    interface ReadonlyArray<T> {
        readonly length: number;
        readonly [n: number]: T;
        [Symbol.iterator](): IterableIterator<T>;
    }
    interface RegExp {}
    type Pick<T, K extends keyof T> = { [P in K]: T[P]; };
    interface Event {
        target: any;
    }
    interface HTMLElement {
        addEventListener(name: string, cb: (e: Event) => any): any;
    }
    interface HTMLInputElement extends HTMLElement {
        value: string;
        checked: boolean;
    }
    interface HTMLButtonElement extends HTMLElement {
        disabled: boolean;
    }
    interface HTMLDivElement extends HTMLElement {}
    interface HTMLSpanElement extends HTMLElement {}
    interface HTMLElementTagNameMap {
        div: HTMLDivElement;
        span: HTMLSpanElement;
        input: HTMLInputElement;
        button: HTMLButtonElement;
    }
    var document: {
        createElement<K extends keyof HTMLElementTagNameMap>(tag: K): HTMLElementTagNameMap[K];
        createElement(tag: string): HTMLElement;
    };
    type ClassDecorator = <TFunction extends Function>(target: TFunction) => TFunction | void;
    type PropertyDecorator = (target: Object, propertyKey: string | symbol) => void;
    type MethodDecorator = <T>(target: Object, propertyKey: string | symbol, descriptor: any) => any;
    type ParameterDecorator = (target: Object, propertyKey: string | symbol | undefined, parameterIndex: number) => void;
}
export declare function Component(meta: any): ClassDecorator;
export declare function Directive(meta?: any): ClassDecorator;
export declare function Pipe(meta: any): ClassDecorator;
export declare function Injectable(meta?: any): ClassDecorator;
export declare function NgModule(meta?: any): ClassDecorator;
export declare function Service(meta?: any): ClassDecorator;
export declare function Input(aliasOrOptions?: any): PropertyDecorator;
export declare function Output(alias?: string): PropertyDecorator;
export declare function HostBinding(hostPropertyName?: string): PropertyDecorator;
export declare function HostListener(eventName: string, args?: string[]): MethodDecorator;
export declare function ViewChild(selector: any, opts?: any): PropertyDecorator;
export declare function ViewChildren(selector: any, opts?: any): PropertyDecorator;
export declare function ContentChild(selector: any, opts?: any): PropertyDecorator;
export declare function ContentChildren(selector: any, opts?: any): PropertyDecorator;
export declare function Inject(token: any): ParameterDecorator;
export declare const Optional: ParameterDecorator;
export declare const Self: ParameterDecorator;
export declare const SkipSelf: ParameterDecorator;
export declare const Host: ParameterDecorator;
export declare function Attribute(attributeName: string): ParameterDecorator;
export declare function forwardRef(forwardRefFn: () => any): any;
export declare const CUSTOM_ELEMENTS_SCHEMA: any;
export declare const NO_ERRORS_SCHEMA: any;
export declare enum ChangeDetectionStrategy { OnPush = 0, Default = 1 }
export declare enum ViewEncapsulation { Emulated = 0, None = 2, ShadowDom = 3, ExperimentalIsolatedShadowDom = 4 }
export declare class EventEmitter<T = any> {
    emit(value?: T): void;
    subscribe(next?: (value: T) => any): any;
}
export declare class InjectionToken<T = any> { constructor(desc: string, options?: any); }
export interface PipeTransform { transform(value: any, ...args: any[]): any; }
export interface ModuleWithProviders<T> { ngModule: any; providers?: any[]; }
export declare const ɵINPUT_SIGNAL_BRAND_WRITE_TYPE: unique symbol;
export interface Signal<T> {
    (): T;
}
export interface WritableSignal<T> extends Signal<T> {
    set(value: T): void;
    update(updateFn: (value: T) => T): void;
    asReadonly(): Signal<T>;
}
export interface InputSignalWithTransform<T, TransformT> extends Signal<T> {
    [ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]: TransformT;
}
export type InputSignal<T> = InputSignalWithTransform<T, T>;
export interface ModelSignal<T> extends WritableSignal<T> {
    [ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]: T;
}
export interface OutputEmitterRef<T> {
    subscribe(callback: (value: T) => void): { unsubscribe(): void };
    emit(value: T): void;
}
export type ɵUnwrapDirectiveSignalInputs<Dir, Fields extends keyof Dir> = {
    [P in Fields]: Dir[P] extends InputSignalWithTransform<any, infer WriteT> ? WriteT : Dir[P];
};
export type ɵUnwrapWritableSignal<T> = T extends WritableSignal<infer U> ? U : T;
export declare function signal<T>(initialValue: T, options?: any): WritableSignal<T>;
export declare function computed<T>(computation: () => T, options?: any): Signal<T>;
export declare const input: {
    <T>(): InputSignal<T | undefined>;
    <T>(initialValue: T, opts?: any): InputSignal<T>;
    required<T>(opts?: any): InputSignal<T>;
};
export declare const model: {
    <T>(): ModelSignal<T | undefined>;
    <T>(initialValue: T, opts?: any): ModelSignal<T>;
    required<T>(opts?: any): ModelSignal<T>;
};
export declare function output<T = void>(opts?: any): OutputEmitterRef<T>;
export declare const viewChild: {
    <T>(locator: any, opts?: any): Signal<T | undefined>;
    required<T>(locator: any, opts?: any): Signal<T>;
};
export declare function viewChildren<T>(locator: any, opts?: any): Signal<readonly T[]>;
export declare const contentChild: {
    <T>(locator: any, opts?: any): Signal<T | undefined>;
    required<T>(locator: any, opts?: any): Signal<T>;
};
export declare function contentChildren<T>(locator: any, opts?: any): Signal<readonly T[]>;
export type ɵɵFactoryDeclaration<T, CtorDependencies> = any;
export type ɵɵComponentDeclaration<T, Selector, ExportAs, Inputs, Outputs, Queries, NgContentSelectors, IsStandalone, HostDirectives, Signal = false> = any;
export type ɵɵDirectiveDeclaration<T, Selector, ExportAs, Inputs, Outputs, Queries, IsStandalone, HostDirectives, Signal = false> = any;
export type ɵɵPipeDeclaration<T, Name, IsStandalone> = any;
export type ɵɵInjectorDeclaration<T> = any;
export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = any;
export type ɵɵInjectableDeclaration<T> = any;
";

/// Summary of files emitted and diagnostics produced by [`NgCompiler::emit`].
#[derive(Debug, Clone, Default)]
pub struct NgEmitResult {
    /// Ordered map from emitted output file path (`.js` and `.d.ts`) to emitted file text.
    pub emitted_files: IndexMap<String, String>,
    /// Any diagnostics encountered during emit (e.g., declaration emit errors or compile errors).
    pub diagnostics: Vec<NgDiagnostic>,
    /// Whether emission was skipped.
    pub emit_skipped: bool,
}

impl NgEmitResult {
    /// Looks up emitted file contents by exact path.
    pub fn get(&self, path: &str) -> Option<&str> {
        self.emitted_files.get(path).map(String::as_str)
    }

    /// Iterates over all emitted `.js` / `.mjs` / `.cjs` files.
    pub fn js_files(&self) -> impl Iterator<Item = (&str, &str)> {
        self.emitted_files.iter().filter_map(|(k, v)| {
            std::path::Path::new(k)
                .extension()
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("js")
                        || ext.eq_ignore_ascii_case("mjs")
                        || ext.eq_ignore_ascii_case("cjs")
                })
                .then_some((k.as_str(), v.as_str()))
        })
    }

    /// Iterates over all emitted `.d.ts` / `.d.mts` / `.d.cts` declaration files.
    pub fn dts_files(&self) -> impl Iterator<Item = (&str, &str)> {
        self.emitted_files
            .iter()
            .filter_map(|(k, v)| is_dts_path(k).then_some((k.as_str(), v.as_str())))
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.emitted_files.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.emitted_files.is_empty()
    }
}

/// Union of registered metadata for a class returned by [`NgCompiler::get_meta`].
#[derive(Debug, Clone)]
pub enum CompiledClassMetadata {
    Directive(Box<DirectiveMeta>),
    Pipe(PipeMeta),
    NgModule(NgModuleMeta),
}

/// Incremental state type alias used by [`NgCompiler`].
pub type NgIncrementalState = IncrementalState<ClassRecord, FileTypeCheckingData>;

/// Ticket describing how a new [`NgCompiler`] instance should be initialized (fresh compilation,
/// incremental TypeScript compilation, or resource-only rebuild).
///
/// Mirrors `CompilationTicket` in `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
pub enum CompilationTicket {
    Fresh {
        program: &'static Program,
        adapter: Box<dyn NgCompilerAdapter>,
        versions: Option<IndexMap<AbsoluteFsPath, String>>,
    },
    IncrementalTypeScript {
        new_program: &'static Program,
        old_program: &'static Program,
        old_state: NgIncrementalState,
        adapter: Box<dyn NgCompilerAdapter>,
        versions: Option<IndexMap<AbsoluteFsPath, String>>,
        modified_resource_files: Option<IndexSet<AbsoluteFsPath>>,
    },
    ResourceChange {
        program: &'static Program,
        old_state: NgIncrementalState,
        adapter: Box<dyn NgCompilerAdapter>,
        modified_resource_files: IndexSet<AbsoluteFsPath>,
    },
    IncrementalResource {
        compiler: Box<NgCompiler>,
        modified_resource_files: IndexSet<AbsoluteFsPath>,
    },
}

/// Creates a [`CompilationTicket::IncrementalResource`] ticket that updates `compiler` in-place
/// for resource-only changes, reusing the existing TypeScript `Program` and Angular analysis state.
///
/// Mirrors `resourceChangeTicket` in `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
pub fn resource_change_ticket(
    compiler: NgCompiler,
    modified_resource_files: IndexSet<AbsoluteFsPath>,
) -> CompilationTicket {
    CompilationTicket::IncrementalResource {
        compiler: Box::new(compiler),
        modified_resource_files,
    }
}

/// Creates a [`CompilationTicket::Fresh`] ticket.
pub fn fresh_compilation_ticket(
    program: &'static Program,
    adapter: Box<dyn NgCompilerAdapter>,
    versions: Option<IndexMap<AbsoluteFsPath, String>>,
) -> CompilationTicket {
    CompilationTicket::Fresh {
        program,
        adapter,
        versions,
    }
}

/// Creates an incremental [`CompilationTicket::IncrementalTypeScript`] ticket from a prior
/// [`NgCompiler`].
pub fn incremental_from_compiler_ticket(
    old_compiler: &NgCompiler,
    new_program: &'static Program,
    adapter: Box<dyn NgCompilerAdapter>,
    versions: Option<IndexMap<AbsoluteFsPath, String>>,
    modified_resource_files: Option<IndexSet<AbsoluteFsPath>>,
) -> CompilationTicket {
    CompilationTicket::IncrementalTypeScript {
        new_program,
        old_program: old_compiler.program(),
        old_state: old_compiler.incremental_state(),
        adapter,
        versions,
        modified_resource_files,
    }
}

/// Creates an incremental [`CompilationTicket::IncrementalTypeScript`] ticket from a persisted
/// [`NgIncrementalState`].
pub fn incremental_from_state_ticket(
    old_program: &'static Program,
    old_state: NgIncrementalState,
    new_program: &'static Program,
    adapter: Box<dyn NgCompilerAdapter>,
    versions: Option<IndexMap<AbsoluteFsPath, String>>,
    modified_resource_files: Option<IndexSet<AbsoluteFsPath>>,
) -> CompilationTicket {
    CompilationTicket::IncrementalTypeScript {
        new_program,
        old_program,
        old_state,
        adapter,
        versions,
        modified_resource_files,
    }
}

// ============================================================================
// Internal Bridges (ReferencesRegistry & SafeLogicalProjectStrategy)
// ============================================================================

/// [`ReferencesRegistry`] recording discovered declaration references into a [`ReferenceGraph`]
/// for [`PrivateExportChecker`].
struct PrivateExportReferencesRegistry {
    graph: Rc<RefCell<ReferenceGraph<DeclarationNode>>>,
}

impl ReferencesRegistry for PrivateExportReferencesRegistry {
    fn add(&self, source: DeclarationNode, references: &[Reference<DeclarationNode>]) {
        let mut graph = self.graph.borrow_mut();
        for ref_ in references {
            if ref_.is_ambient {
                continue;
            }
            graph.add(source, ref_.node);
        }
    }
}

#[derive(Clone)]
struct SimpleCanonicalProvider {
    case_sensitive: bool,
}

impl CanonicalFileNameProvider for SimpleCanonicalProvider {
    fn get_canonical_file_name(&self, file_name: &str) -> String {
        if self.case_sensitive {
            file_name.to_owned()
        } else {
            file_name.to_lowercase()
        }
    }
}

struct AdapterSfTypeId<'a>(&'a dyn NgCompilerAdapter);

impl SourceFileTypeIdentifier for AdapterSfTypeId<'_> {
    fn is_shim(&self, sf: P<SourceFile>) -> bool {
        self.0.is_shim(sf)
    }

    fn is_resource(&self, sf: P<SourceFile>) -> bool {
        self.0.is_resource(sf)
    }
}

/// [`ReferenceEmitStrategy`] wrapping [`LogicalProjectStrategy`] that safely falls through (`None`)
/// when either `context` or the target file lies outside `rootDirs`, allowing [`RelativePathStrategy`]
/// to handle out-of-root paths without panicking.
struct SafeLogicalProjectStrategy<'a> {
    logical_fs: Rc<LogicalFileSystem>,
    inner: LogicalProjectStrategy<&'a dyn ReflectionHost, Rc<LogicalFileSystem>>,
}

impl<'a> SafeLogicalProjectStrategy<'a> {
    fn new(reflector: &'a dyn ReflectionHost, logical_fs: LogicalFileSystem) -> Self {
        let rc_fs = Rc::new(logical_fs);
        let inner = LogicalProjectStrategy::new(reflector, Rc::clone(&rc_fs));
        Self {
            logical_fs: rc_fs,
            inner,
        }
    }
}

impl ReferenceEmitStrategy for SafeLogicalProjectStrategy<'_> {
    fn emit(
        &self,
        ref_: &Reference,
        context: P<SourceFile>,
        import_flags: ImportFlags,
    ) -> Option<ReferenceEmitResult> {
        self.logical_fs.logical_path_of_sf(&context)?;
        let dest_sf = get_source_file(ref_.node)?;
        if self.logical_fs.logical_path_of_sf(&dest_sf).is_none() && !dest_sf.is_declaration_file()
        {
            return None;
        }
        self.inner.emit(ref_, context, import_flags)
    }
}

// ============================================================================
// Layered Self-Contained Compilation State (strict topological Drop order)
// ============================================================================

struct Layer1 {
    reflector: TypeScriptReflectionHost<'static>,
    local_meta_registry: Rc<LocalMetadataRegistry>,
    dts_meta_reader: Rc<DtsMetadataReader<TypeScriptReflectionHost<'static>>>,
    meta_reader: Rc<dyn MetadataReader>,
    resource_registry: ResourceRegistry,
    jit_declaration_registry: JitDeclarationRegistry,
    dts_transforms: DtsTransformRegistry,
    import_tracker: ImportedSymbolsTracker,
    deferred_symbol_tracker: RefCell<DeferredSymbolTracker<'static>>,
    local_extra_imports_tracker: Option<RefCell<LocalCompilationExtraImportsTracker<'static>>>,
    semantic_dep_graph_updater: RefCell<SemanticDepGraphUpdater>,
    reference_graph: Option<Rc<RefCell<ReferenceGraph<DeclarationNode>>>>,
    references_registry: Box<dyn ReferencesRegistry>,
    cycle_analyzer: CycleAnalyzer<'static>,
    module_resolver: ModuleResolver,
    adapter_sf_type_id: AdapterSfTypeId<'static>,
}

struct Layer2<'a> {
    evaluator: PartialEvaluator<'a, dyn ReflectionHost>,
    injectable_registry: InjectableClassRegistry<'a, dyn ReflectionHost>,
    ref_emitter: ReferenceEmitter<'a>,
    alias_exports_in_dts: bool,
    exported_provider_resolver: ExportedProviderStatusResolver<&'a dyn MetadataReader>,
    usage_tracker: Rc<SimpleTemplateUsageTracker<&'a dyn MetadataReader>>,
}

struct Layer3a<'a> {
    scope_registry: Rc<LocalModuleScopeRegistry<'a>>,
    meta_registry: CompoundMetadataRegistry<'a>,
}

struct Layer3b<'a> {
    scope_reader: Rc<CompoundComponentScopeReader<'a>>,
    type_check_scope_registry: TypeCheckScopeRegistry<
        Rc<CompoundComponentScopeReader<'a>>,
        &'a dyn MetadataReader,
        &'a dyn MetadataReader,
    >,
    incremental_adapter: TtcIncrementalAdapter<'a>,
}

struct TtcIncrementalAdapter<'a>(&'a IncrementalCompilation<ClassRecord, FileTypeCheckingData>);

impl IncrementalBuild<ClassRecord, ()> for TtcIncrementalAdapter<'_> {
    fn prior_analysis_for(&self, sf: P<SourceFile>) -> Option<Vec<ClassRecord>> {
        self.0.prior_analysis_for(sf)
    }

    fn prior_type_checking_results_for(&self, _sf: P<SourceFile>) -> Option<()> {
        None
    }

    fn record_successful_type_check(&self, _results: IndexMap<AbsoluteFsPath, ()>) {}
}

impl IncrementalBuild<(), FileTypeCheckingData> for TtcIncrementalAdapter<'_> {
    fn prior_analysis_for(&self, _sf: P<SourceFile>) -> Option<Vec<()>> {
        None
    }

    fn prior_type_checking_results_for(&self, sf: P<SourceFile>) -> Option<FileTypeCheckingData> {
        self.0.prior_type_checking_results_for(sf)
    }

    fn record_successful_type_check(&self, results: IndexMap<AbsoluteFsPath, FileTypeCheckingData>) {
        self.0.record_successful_type_check(results);
    }
}

struct TraitCompilerTypeCheckAdapter<'a>(&'a TraitCompiler<'a>);

impl ProgramTypeCheckAdapter for TraitCompilerTypeCheckAdapter<'_> {
    fn type_check(&self, sf: P<SourceFile>, ctx: &mut dyn TypeCheckContext) {
        ErasedTypeCheckContext::with(ctx, |erased| {
            self.0.type_check(sf, erased);
        });
    }
}

struct Layer4<'a> {
    trait_compiler: TraitCompiler<'a>,
    source_file_validator: SourceFileValidator<'a>,
}

struct Layer5 {
    template_type_checker: Box<dyn TemplateTypeChecker + 'static>,
}

struct CompilationPipeline {
    layer5: ManuallyDrop<Box<Layer5>>,
    layer4: *mut Layer4<'static>,
    layer3b: *mut Layer3b<'static>,
    layer3a: *mut Layer3a<'static>,
    layer2: *mut Layer2<'static>,
    layer1: *mut Layer1,
    analyzed: bool,
    private_export_diagnostics: Vec<NgDiagnostic>,
}

impl Drop for CompilationPipeline {
    fn drop(&mut self) {
        // Drop strictly from top-most dependent layer (Layer5) down to base layer (Layer1).
        // SAFETY: Each pointer was created via `Box::into_raw` during `CompilationPipeline::build`
        // and no references in lower layers point into higher layers.
        unsafe {
            ManuallyDrop::drop(&mut self.layer5);
            drop(Box::from_raw(self.layer4));
            drop(Box::from_raw(self.layer3b));
            drop(Box::from_raw(self.layer3a));
            drop(Box::from_raw(self.layer2));
            drop(Box::from_raw(self.layer1));
        }
    }
}

impl CompilationPipeline {
    fn build(
        program: &'static Program,
        adapter: *const dyn NgCompilerAdapter,
        options: &NgCompilerOptions,
        incremental: *const IncrementalCompilation<ClassRecord, FileTypeCheckingData>,
        is_core: bool,
        perf: &'static dyn PerfRecorder,
    ) -> Self {
        // SAFETY: `adapter` and `incremental` live inside `NgCompiler` and outlive
        // `CompilationPipeline` (which is explicitly dropped before both in `NgCompiler::drop`).
        let adapter_ref: &'static dyn NgCompilerAdapter = unsafe { &*adapter };
        let incremental_ref: &'static IncrementalCompilation<ClassRecord, FileTypeCheckingData> =
            unsafe { &*incremental };

        let reflector = if options.compilation_mode == CompilationMode::Local {
            TypeScriptReflectionHost::from_program_with_options(program, true, false)
        } else {
            TypeScriptReflectionHost::from_program(program)
        };
        let dts_reflector = TypeScriptReflectionHost::from_program(program);
        let local_meta_registry = Rc::new(LocalMetadataRegistry::new());
        let dts_meta_reader = Rc::new(DtsMetadataReader::new(dts_reflector));
        let compound_reader = CompoundMetadataReader::new(vec![
            Box::new(Rc::clone(&local_meta_registry)),
            Box::new(Rc::clone(&dts_meta_reader)),
        ]);
        let meta_reader: Rc<dyn MetadataReader> = Rc::new(compound_reader);

        let resource_registry = ResourceRegistry::new();
        let jit_declaration_registry = JitDeclarationRegistry::new();
        let dts_transforms = DtsTransformRegistry::default();
        let import_tracker = ImportedSymbolsTracker::new();
        let only_explicit_defer = options.compilation_mode == CompilationMode::Local;
        let deferred_symbol_tracker =
            RefCell::new(DeferredSymbolTracker::from_program(program, only_explicit_defer));
        let local_extra_imports_tracker = (options.compilation_mode == CompilationMode::Local
            && options.generate_extra_imports_in_local_mode)
            .then(|| RefCell::new(LocalCompilationExtraImportsTracker::from_program(program)));

        let prior_sem_graph = match incremental_ref.state() {
            IncrementalState::Analyzed(state) => Some(state.semantic_dep_graph.clone()),
            IncrementalState::Delta(delta) => {
                Some(delta.last_analyzed_state.semantic_dep_graph.clone())
            }
            IncrementalState::Fresh => None,
        };
        let semantic_dep_graph_updater = RefCell::new(SemanticDepGraphUpdater::new(prior_sem_graph));

        let (reference_graph, references_registry): (
            Option<Rc<RefCell<ReferenceGraph<DeclarationNode>>>>,
            Box<dyn ReferencesRegistry>,
        ) = if adapter_ref.entry_point().is_some() {
            let g = Rc::new(RefCell::new(ReferenceGraph::new()));
            (
                Some(Rc::clone(&g)),
                Box::new(PrivateExportReferencesRegistry { graph: g }),
            )
        } else {
            (None, Box::new(NoopReferencesRegistry))
        };

        let cycle_analyzer =
            CycleAnalyzer::new(ImportGraph::from_program(program, noop_perf_recorder()));
        let module_resolver = ModuleResolver::from_program(program);
        let adapter_sf_type_id = AdapterSfTypeId(adapter_ref);

        let layer1_ptr = Box::into_raw(Box::new(Layer1 {
            reflector,
            local_meta_registry,
            dts_meta_reader,
            meta_reader,
            resource_registry,
            jit_declaration_registry,
            dts_transforms,
            import_tracker,
            deferred_symbol_tracker,
            local_extra_imports_tracker,
            semantic_dep_graph_updater,
            reference_graph,
            references_registry,
            cycle_analyzer,
            module_resolver,
            adapter_sf_type_id,
        }));
        let l1: &'static Layer1 = unsafe { &*layer1_ptr };
        let reflector_dyn: &'static dyn ReflectionHost = &l1.reflector;
        let meta_reader_dyn: &'static dyn MetadataReader = l1.meta_reader.as_ref();
        let eval_dep_tracker: &'static dyn EvaluatorDepTracker = &incremental_ref.dep_graph;

        let evaluator = PartialEvaluator::new(reflector_dyn, Some(eval_dep_tracker));
        let injectable_registry = InjectableClassRegistry::new(reflector_dyn, is_core);

        // ReferenceEmitter strategies
        let mut strategies: Vec<Box<dyn ReferenceEmitStrategy + 'static>> =
            vec![Box::new(LocalIdentifierStrategy)];

        if options.compilation_mode != CompilationMode::Local {
            strategies.push(Box::new(AbsoluteModuleStrategy::new(
                program,
                ModuleResolver::from_program(program),
                reflector_dyn,
            )));

            if adapter_ref.entry_point().is_some()
                && let Some(flat_mod_id) = options.flat_module_id.clone()
            {
                strategies.push(Box::new(UnifiedModulesStrategy::new(
                    reflector_dyn,
                    FnUnifiedModulesHost(move |_imported: &str, _importing: &str| {
                        flat_mod_id.clone()
                    }),
                )));
            }

            if !adapter_ref.root_dirs().is_empty() {
                let logical_fs = LogicalFileSystem::new(
                    adapter_ref.root_dirs().to_vec(),
                    &SimpleCanonicalProvider {
                        case_sensitive: adapter_ref.use_case_sensitive_file_names(),
                    },
                );
                strategies.push(Box::new(SafeLogicalProjectStrategy::new(
                    reflector_dyn,
                    logical_fs,
                )));
            }
        }
        strategies.push(Box::new(RelativePathStrategy::new(reflector_dyn)));
        let ref_emitter = ReferenceEmitter::new(strategies);

        let use_private_export_aliasing =
            adapter_ref.entry_point().is_some() && options.flat_module_out_file.is_none();
        let alias_exports_in_dts = use_private_export_aliasing
            && PrivateExportAliasingHost::new(reflector_dyn).alias_exports_in_dts();

        let exported_provider_resolver = ExportedProviderStatusResolver::new(meta_reader_dyn);
        let usage_tracker = Rc::new(SimpleTemplateUsageTracker::new(meta_reader_dyn));

        let layer2_ptr = Box::into_raw(Box::new(Layer2 {
            evaluator,
            injectable_registry,
            ref_emitter,
            alias_exports_in_dts,
            exported_provider_resolver,
            usage_tracker,
        }));
        let l2: &'static Layer2<'static> = unsafe { &*layer2_ptr };

        let dts_aliasing_host: Option<Box<dyn AliasingHost + 'static>> = use_private_export_aliasing
            .then(|| Box::new(PrivateExportAliasingHost::new(reflector_dyn)) as Box<dyn AliasingHost>);
        let standalone_dts_aliasing_host: Option<Box<dyn AliasingHost + 'static>> =
            use_private_export_aliasing.then(|| {
                Box::new(PrivateExportAliasingHost::new(reflector_dyn)) as Box<dyn AliasingHost>
            });
        let local_aliasing_host: Option<Box<dyn AliasingHost + 'static>> =
            use_private_export_aliasing.then(|| {
                Box::new(PrivateExportAliasingHost::new(reflector_dyn)) as Box<dyn AliasingHost>
            });

        let dts_scope_resolver =
            MetadataDtsModuleScopeResolver::new(l1.dts_meta_reader.as_ref(), dts_aliasing_host);
        let standalone_dts_scope_resolver = MetadataDtsModuleScopeResolver::new(
            l1.dts_meta_reader.as_ref(),
            standalone_dts_aliasing_host,
        );
        let scope_registry = Rc::new(LocalModuleScopeRegistry::new(
            l1.local_meta_registry.as_ref(),
            meta_reader_dyn,
            Box::new(dts_scope_resolver),
            &l2.ref_emitter,
            local_aliasing_host,
        ));
        let meta_registry = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&l1.local_meta_registry)),
            Box::new(Rc::clone(&scope_registry)),
        ]);

        let layer3a_ptr = Box::into_raw(Box::new(Layer3a {
            scope_registry,
            meta_registry,
        }));
        let l3a: &'static Layer3a<'static> = unsafe { &*layer3a_ptr };
        let scope_reg_ref: &'static LocalModuleScopeRegistry<'static> =
            l3a.scope_registry.as_ref();

        let standalone_scope_reader = StandaloneComponentScopeReader::new(
            meta_reader_dyn,
            scope_reg_ref,
            standalone_dts_scope_resolver,
        );
        let scope_reader = Rc::new(CompoundComponentScopeReader::new(vec![
            Box::new(standalone_scope_reader),
            Box::new(Rc::clone(&l3a.scope_registry)),
        ]));
        let type_check_scope_registry =
            TypeCheckScopeRegistry::from_readers(Rc::clone(&scope_reader), meta_reader_dyn);

        let layer3b_ptr = Box::into_raw(Box::new(Layer3b {
            scope_reader,
            type_check_scope_registry,
            incremental_adapter: TtcIncrementalAdapter(incremental_ref),
        }));
        let l3b: &'static Layer3b<'static> = unsafe { &*layer3b_ptr };

        // Instantiate all 6 Angular DecoratorHandlers!
        let emit_declaration_only = options.ts_options.emit_declaration_only.is_true();
        let implicit_standalone = options.implicit_standalone_value.unwrap_or(true);
        let include_class_metadata = options.support_test_bed;
        let cycle_strategy = options.cycle_handling_strategy.unwrap_or({
            if options.flat_module_out_file.is_some()
                || options.compilation_mode == CompilationMode::Partial
            {
                CycleHandlingStrategy::Error
            } else {
                CycleHandlingStrategy::UseRemoteScoping
            }
        });
        let root_dir_strings: Vec<String> = adapter_ref
            .root_dirs()
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect();

        let component_handler = ComponentDecoratorHandler::new(
            reflector_dyn,
            &l2.evaluator,
            &l3a.meta_registry,
            meta_reader_dyn,
            l3b.scope_reader.as_ref(),
            scope_reg_ref,
            &l1.resource_registry,
            adapter_ref.resource_loader(),
            &l1.module_resolver,
            &l1.cycle_analyzer,
            &l2.ref_emitter,
            l1.references_registry.as_ref(),
            Some(eval_dep_tracker),
            &l2.injectable_registry,
            Some(&l1.semantic_dep_graph_updater),
            Some(perf),
            &l1.import_tracker,
            Some(&l1.deferred_symbol_tracker),
            l1.local_extra_imports_tracker.as_ref(),
            &l1.jit_declaration_registry,
            ComponentHandlerOptions {
                is_core,
                strict_ctor_deps: options.strict_injection_parameters,
                root_dirs: if root_dir_strings.is_empty() {
                    vec!["/".to_owned()]
                } else {
                    root_dir_strings
                },
                use_case_sensitive_file_names: adapter_ref.use_case_sensitive_file_names(),
                default_preserve_whitespaces: options.preserve_whitespaces,
                i18n_use_external_ids: options.i18n_use_external_ids,
                enable_i18n_legacy_message_id_format: options.enable_i18n_legacy_message_id_format,
                use_poisoned_data: options.use_poisoned_data,
                i18n_normalize_line_endings_in_icus: options.i18n_normalize_line_endings_in_icus,
                cycle_handling_strategy: cycle_strategy,
                annotate_for_closure_compiler: options.annotate_for_closure_compiler,
                include_class_metadata,
                compilation_mode: options.compilation_mode,
                forbid_orphan_rendering: options.forbid_orphan_rendering,
                enable_block_syntax: options.enable_block_syntax,
                enable_let_syntax: options.enable_let_syntax,
                external_runtime_styles: options.external_runtime_styles,
                i18n_preserve_significant_whitespace: options.i18n_preserve_significant_whitespace,
                strict_standalone: options.strict_standalone,
                enable_hmr: options.enable_hmr,
                implicit_standalone_value: implicit_standalone,
                type_check_host_bindings: options
                    .type_check_host_bindings
                    .unwrap_or(options.strict_templates),
                emit_declaration_only,
                legacy_optional_chaining: options.legacy_optional_chaining,
                enable_template_source_locations: options.enable_template_source_locations,
            },
        )
        .with_type_check_scope_registry(&l3b.type_check_scope_registry);

        let directive_handler = DirectiveDecoratorHandler::new(
            reflector_dyn,
            &l2.evaluator,
            &l3a.meta_registry,
            meta_reader_dyn,
            &l2.injectable_registry,
            &l2.ref_emitter,
            l1.references_registry.as_ref(),
            &l1.import_tracker,
            &l1.jit_declaration_registry,
            &l1.resource_registry,
            perf,
            Some(&l1.semantic_dep_graph_updater),
            DirectiveHandlerOptions {
                is_core,
                strict_ctor_deps: options.strict_injection_parameters,
                annotate_for_closure_compiler: options.annotate_for_closure_compiler,
                include_class_metadata,
                compilation_mode: options.compilation_mode,
                strict_standalone: options.strict_standalone,
                implicit_standalone_value: implicit_standalone,
                use_poisoned_data: options.use_poisoned_data,
                type_check_host_bindings: options
                    .type_check_host_bindings
                    .unwrap_or(options.strict_templates),
                emit_declaration_only,
                legacy_optional_chaining: options.legacy_optional_chaining,
            },
        )
        .with_scope_registry(scope_reg_ref)
        .with_type_check_scope_registry(&l3b.type_check_scope_registry);

        let pipe_handler = PipeDecoratorHandler::new(
            reflector_dyn,
            &l2.evaluator,
            &l3a.meta_registry,
            &l2.injectable_registry,
            perf,
            PipeHandlerOptions {
                is_core,
                include_class_metadata,
                compilation_mode: options.compilation_mode,
                generate_extra_imports_in_local_mode: options.generate_extra_imports_in_local_mode,
                strict_standalone: options.strict_standalone,
                implicit_standalone_value: implicit_standalone,
            },
        )
        .with_scope_registry(scope_reg_ref);

        let injectable_handler = InjectableDecoratorHandler::new(
            reflector_dyn,
            &l2.injectable_registry,
            perf,
            InjectableHandlerOptions {
                is_core,
                strict_ctor_deps: options.strict_injection_parameters,
                include_class_metadata,
                compilation_mode: options.compilation_mode,
                error_on_duplicate_prov: true,
            },
        );

        let ng_module_handler = NgModuleDecoratorHandler::new(
            reflector_dyn,
            &l2.evaluator,
            meta_reader_dyn,
            &l3a.meta_registry,
            scope_reg_ref,
            l1.references_registry.as_ref(),
            &l2.exported_provider_resolver,
            Some(&l1.semantic_dep_graph_updater),
            &l2.ref_emitter,
            &l2.injectable_registry,
            Some(perf),
            l1.local_extra_imports_tracker.as_ref(),
            &l1.jit_declaration_registry,
            NgModuleHandlerOptions {
                is_core,
                annotate_for_closure_compiler: options.annotate_for_closure_compiler,
                only_publish_public_typings: options.only_publish_public_typings_for_ng_modules,
                include_class_metadata,
                include_selector_scope: options.compilation_mode != CompilationMode::Partial,
                compilation_mode: options.compilation_mode,
                emit_declaration_only,
            },
        );

        let service_handler = InjectableServiceHandler::new(
            reflector_dyn,
            perf,
            InjectableServiceHandlerOptions {
                is_core,
                include_class_metadata,
                compilation_mode: options.compilation_mode,
            },
        );

        let tc_options = TraitCompilerOptions::new(&l1.dts_transforms)
            .with_perf(perf)
            .with_incremental_build(&l3b.incremental_adapter)
            .with_compile_non_exported_classes(options.compile_non_exported_classes)
            .with_compilation_mode(options.compilation_mode)
            .with_source_file_type_identifier(&l1.adapter_sf_type_id)
            .with_emit_declaration_only(emit_declaration_only);

        let trait_compiler = TraitCompiler::new(
            vec![
                Box::new(component_handler),
                Box::new(directive_handler),
                Box::new(pipe_handler),
                Box::new(injectable_handler),
                Box::new(ng_module_handler),
                Box::new(service_handler),
            ],
            reflector_dyn,
            tc_options,
        );

        let tc_config = options.to_type_checking_config();
        let source_file_validator = SourceFileValidator::new(
            reflector_dyn,
            &l1.import_tracker,
            Rc::clone(&l2.usage_tracker),
            tc_config.clone(),
        );

        let layer4_ptr = Box::into_raw(Box::new(Layer4 {
            trait_compiler,
            source_file_validator,
        }));
        let l4: &'static Layer4<'static> = unsafe { &*layer4_ptr };

        let program_driver =
            TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);
        let ng_module_index =
            NgModuleIndexImpl::new(Rc::clone(&l1.meta_reader), Rc::clone(&l1.local_meta_registry));
        let template_type_checker: Box<dyn TemplateTypeChecker + 'static> =
            Box::new(TemplateTypeCheckerImpl::new(
                program,
                program_driver,
                TraitCompilerTypeCheckAdapter(&l4.trait_compiler),
                tc_config,
                &l2.ref_emitter,
                reflector_dyn,
                adapter_ref.use_case_sensitive_file_names(),
                &l3b.incremental_adapter,
                Rc::clone(&l1.meta_reader),
                Rc::clone(&l1.local_meta_registry),
                ng_module_index,
                Rc::clone(&l3b.scope_reader),
                &l3b.type_check_scope_registry,
                perf,
            ));

        let layer5 = ManuallyDrop::new(Box::new(Layer5 {
            template_type_checker,
        }));

        Self {
            layer5,
            layer4: layer4_ptr,
            layer3b: layer3b_ptr,
            layer3a: layer3a_ptr,
            layer2: layer2_ptr,
            layer1: layer1_ptr,
            analyzed: false,
            private_export_diagnostics: Vec::new(),
        }
    }

    #[inline]
    fn l1(&self) -> &Layer1 {
        unsafe { &*self.layer1 }
    }

    #[inline]
    fn l2(&self) -> &Layer2<'static> {
        unsafe { &*self.layer2 }
    }

    #[inline]
    fn l4(&self) -> &Layer4<'static> {
        unsafe { &*self.layer4 }
    }

    #[inline]
    fn l4_mut(&mut self) -> &mut Layer4<'static> {
        unsafe { &mut *self.layer4 }
    }
}

// ============================================================================
// NgCompiler Orchestrator
// ============================================================================

/// Main Angular Ivy (`ngtsc`) compiler orchestrator!
///
/// Mirrors `NgCompiler` in `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
pub struct NgCompiler {
    program: &'static Program,
    options: NgCompilerOptions,
    is_core: bool,
    pipeline: Option<CompilationPipeline>,
    incremental: Box<IncrementalCompilation<ClassRecord, FileTypeCheckingData>>,
    adapter: Box<dyn NgCompilerAdapter>,
    ts_diagnostics_cache: FxHashMap<String, Vec<NgDiagnostic>>,
    global_ts_diagnostics_cached: Option<Vec<NgDiagnostic>>,
}

impl Drop for NgCompiler {
    fn drop(&mut self) {
        // Ensure `pipeline` drops BEFORE `incremental` and `adapter`!
        let _ = self.pipeline.take();
    }
}

impl NgCompiler {
    /// Constructs a fresh [`NgCompiler`] for `program`, `adapter`, and `options`.
    pub fn new(
        program: &'static Program,
        adapter: Box<dyn NgCompilerAdapter>,
        options: NgCompilerOptions,
    ) -> Self {
        Self::from_ticket(fresh_compilation_ticket(program, adapter, None), options)
    }

    /// Constructs an [`NgCompiler`] from a [`CompilationTicket`] and `options`.
    pub fn from_ticket(ticket: CompilationTicket, options: NgCompilerOptions) -> Self {
        let (program, adapter, incremental) = match ticket {
            CompilationTicket::Fresh {
                program,
                adapter,
                versions,
            } => (
                program,
                adapter,
                Box::new(IncrementalCompilation::fresh(versions)),
            ),
            CompilationTicket::IncrementalTypeScript {
                new_program,
                old_program,
                old_state,
                adapter,
                versions,
                modified_resource_files,
            } => {
                let inc = IncrementalCompilation::incremental(
                    new_program,
                    versions,
                    old_program,
                    &old_state,
                    modified_resource_files.as_ref(),
                    &NOOP_PERF_RECORDER,
                );
                (new_program, adapter, Box::new(inc))
            }
            CompilationTicket::ResourceChange {
                program,
                old_state,
                adapter,
                modified_resource_files,
            } => {
                let inc = IncrementalCompilation::incremental(
                    program,
                    None,
                    program,
                    &old_state,
                    Some(&modified_resource_files),
                    &NOOP_PERF_RECORDER,
                );
                (program, adapter, Box::new(inc))
            }
            CompilationTicket::IncrementalResource {
                mut compiler,
                modified_resource_files,
            } => {
                compiler.update_with_changed_resources(&modified_resource_files);
                return *compiler;
            }
        };

        let is_core = options
            .is_core
            .unwrap_or_else(|| detect_is_angular_core_package(program));

        Self {
            program,
            options,
            is_core,
            pipeline: None,
            incremental,
            adapter,
            ts_diagnostics_cache: FxHashMap::default(),
            global_ts_diagnostics_cached: None,
        }
    }

    /// Constructs an [`NgCompiler`] directly from an [`NgCompilerHost`] and `options`.
    pub fn from_host(host: &NgCompilerHost, options: NgCompilerOptions) -> Self {
        let program = if options.ts_options.single_threaded.is_true() {
            host.create_single_threaded_program(options.ts_options)
        } else {
            host.create_program(options.ts_options)
        };
        let adapter = host.create_adapter(program, &options);
        Self::new(program, Box::new(adapter), options)
    }

    /// Convenience constructor building an in-memory [`MockFileSystemPosix`], seeding `files` (and
    /// [`DEFAULT_ANGULAR_CORE_DTS`] if `/node_modules/@angular/core/index.d.ts` is not provided),
    /// enforcing `no_lib: Tristate::True` and `single_threaded: Tristate::True` on both
    /// `CompilerOptions` and `ProgramOptions`, and returning `(Self, Arc<dyn FileSystem>)`.
    pub fn from_files_in_memory(
        files: &[(&str, &str)],
        mut options: NgCompilerOptions,
    ) -> (Self, Arc<dyn FileSystem>) {
        // MANDATORY TSRS SAFETY RULE #1: Always set `no_lib: Tristate::True, single_threaded: Tristate::True`!
        let mut ts_opts = (*options.ts_options).clone();
        ts_opts.no_lib = Tristate::True;
        ts_opts.single_threaded = Tristate::True;
        if ts_opts.experimental_decorators.is_unknown() {
            ts_opts.experimental_decorators = Tristate::True;
        }
        options.ts_options = P::new(ts_opts);

        let mock_fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
        set_file_system(Arc::clone(&mock_fs));

        let has_core = files
            .iter()
            .any(|(path, _)| path.contains("@angular/core/"));
        if !has_core {
            let core_dir = mock_fs.resolve(&["/node_modules/@angular/core"]);
            let _ = mock_fs.ensure_dir(&core_dir);
            let core_dts = mock_fs.resolve(&["/node_modules/@angular/core/index.d.ts"]);
            let _ = mock_fs.write_file(&core_dts, DEFAULT_ANGULAR_CORE_DTS.as_bytes(), false);
        }

        let mut root_files = Vec::new();
        for &(path, contents) in files {
            let abs = mock_fs.resolve(&[path]);
            let parent = AbsoluteFsPath::new_unchecked(mock_fs.dirname_str(abs.as_str()));
            let _ = mock_fs.ensure_dir(&parent);
            let _ = mock_fs.write_file(&abs, contents.as_bytes(), false);

            let is_external = path.contains("/node_modules/");
            let is_ts_source = std::path::Path::new(path).extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("ts") || ext.eq_ignore_ascii_case("tsx")
            });
            if !is_external && is_ts_source {
                root_files.push(abs.into_string());
            }
        }

        let host = NgCompilerHost::wrap(Arc::clone(&mock_fs), root_files, &options);
        let program = host.create_single_threaded_program(options.ts_options);
        let adapter = host.create_adapter(program, &options);
        (Self::new(program, Box::new(adapter), options), mock_fs)
    }

    /// Underlying `tsrs_compiler::Program`.
    #[inline]
    pub fn program(&self) -> &'static Program {
        self.program
    }

    /// Active [`NgCompilerOptions`].
    #[inline]
    pub fn options(&self) -> &NgCompilerOptions {
        &self.options
    }

    /// Underlying [`NgCompilerAdapter`].
    #[inline]
    pub fn adapter(&self) -> &dyn NgCompilerAdapter {
        &*self.adapter
    }

    /// Snapshot of the current [`NgIncrementalState`].
    pub fn incremental_state(&self) -> NgIncrementalState {
        self.incremental.state()
    }

    /// Returns an opaque identity pointer for the lazily initialized internal compilation pipeline
    /// (`None` before analysis), enabling tests to verify in-place compilation-state reuse across
    /// [`resource_change_ticket`].
    pub fn compilation_state_id(&self) -> Option<usize> {
        self.pipeline.as_ref().map(|p| p.layer4 as usize)
    }

    /// Updates affected component templates/stylesheets in-place for resource-only file changes,
    /// invalidating the adapter resource cache and template type-checker state without rebuilding
    /// the TypeScript program or full Angular compilation state.
    ///
    /// Mirrors `NgCompiler.updateWithChangedResources` in
    /// `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
    pub fn update_with_changed_resources(&mut self, changed_resources: &IndexSet<AbsoluteFsPath>) {
        if self.pipeline.is_none() {
            return;
        }
        self.adapter.resource_loader().invalidate();

        let mut classes_to_update = IndexSet::new();
        for resource_file in changed_resources {
            for tpl_cls in self.get_components_with_template_file(resource_file.as_str()) {
                classes_to_update.insert(tpl_cls);
            }
            for style_cls in self.get_components_with_style_file(resource_file.as_str()) {
                classes_to_update.insert(style_cls);
            }
        }

        if let Some(pipeline) = &mut self.pipeline {
            for clazz in classes_to_update {
                pipeline.l4_mut().trait_compiler.update_resources(clazz);
                if let Some(cls_decl) = ClassDeclaration::try_from_node(clazz) {
                    pipeline
                        .layer5
                        .template_type_checker
                        .invalidate_class(&cls_decl);
                }
            }
        }
    }

    fn ensure_pipeline(&mut self) -> &mut CompilationPipeline {
        if self.pipeline.is_none() {
            let adapter_ptr: *const dyn NgCompilerAdapter = &raw const *self.adapter;
            let inc_ptr: *const IncrementalCompilation<ClassRecord, FileTypeCheckingData> =
                &raw const *self.incremental;
            let built = CompilationPipeline::build(
                self.program,
                adapter_ptr,
                &self.options,
                inc_ptr,
                self.is_core,
                &NOOP_PERF_RECORDER,
            );
            self.pipeline = Some(built);
        }
        self.pipeline.as_mut().unwrap()
    }

    /// Synchronously executes the Angular compilation pipeline (`detect` -> `analyze` -> `symbol`
    /// -> `register` -> `resolve` -> template usage recording -> `PrivateExportChecker` ->
    /// `IncrementalCompilation::record_successful_analysis`) if not already analyzed.
    pub fn analyze_sync(&mut self) {
        self.ensure_analyzed();
    }

    /// Ensures that analysis and resolution have completed.
    pub fn ensure_analyzed(&mut self) {
        if self.pipeline.as_ref().is_some_and(|p| p.analyzed) {
            return;
        }

        let project_files = self.analyzable_source_files();
        let entry_point_sf = self
            .adapter
            .entry_point()
            .and_then(|ep| self.program.get_source_file(ep.as_str()));
        let check_private_exports =
            entry_point_sf.is_some() && self.options.flat_module_out_file.is_some();

        let program = self.program;
        let incremental_ptr: *const IncrementalCompilation<ClassRecord, FileTypeCheckingData> =
            &raw const *self.incremental;

        let pipeline = self.ensure_pipeline();
        if pipeline.analyzed {
            return;
        }

        let _ = NOOP_PERF_RECORDER.phase(PerfPhase::Analysis);

        // 1. Analyze all non-.d.ts project files (`detect` -> `analyze` -> `symbol` -> `register`)
        for &sf in &project_files {
            pipeline.l4_mut().trait_compiler.analyze_sync(sf);
        }

        // 2. Whole-program resolution (`resolve` on all analyzed records)
        pipeline.l4_mut().trait_compiler.resolve();

        // 3. Populate `SimpleTemplateUsageTracker` from resolved `ComponentSymbol`s so
        //    `SourceFileValidator` (`UnusedStandaloneImportsRule`) knows every directive and pipe
        //    matched in each component's template!
        {
            let l1 = unsafe { &*pipeline.layer1 };
            let l2 = unsafe { &*pipeline.layer2 };
            let meta_reader = l1.meta_reader.as_ref();
            let analyzed_map = pipeline.l4().trait_compiler.get_analyzed_records();
            for class_records in analyzed_map.values() {
                for class_rec in class_records {
                    for trait_rec in &class_rec.traits {
                        let Some(sym_ref) = &trait_rec.symbol else {
                            continue;
                        };
                        let Some(cmp_sym) = sym_ref.downcast_ref::<ComponentSymbol>() else {
                            continue;
                        };
                        let mut used_dirs = Vec::new();
                        for sem_dir in cmp_sym.used_directives() {
                            let ref_ = Reference::new(sem_dir.symbol.decl().clone());
                            if let Some(dir_meta) = meta_reader.get_directive_metadata(&ref_) {
                                used_dirs.push(dir_meta);
                            }
                        }
                        let mut used_pipe_names = Vec::new();
                        for sem_pipe in cmp_sym.used_pipes() {
                            let ref_ = Reference::new(sem_pipe.symbol.decl().clone());
                            if let Some(pipe_meta) = meta_reader.get_pipe_metadata(&ref_)
                                && let Some(name) = pipe_meta.name
                            {
                                used_pipe_names.push(name);
                            }
                        }
                        l2.usage_tracker.record_component_usage(
                            class_rec.node.clone(),
                            used_dirs,
                            used_pipe_names,
                        );
                    }
                }
            }
        }

        // 4. Private export checking (`NG3001`) when a flat-module entry point is configured
        if check_private_exports
            && let Some(ep_sf) = entry_point_sf
            && let Some(ref_graph_rc) = unsafe { (*pipeline.layer1).reference_graph.as_ref() }
        {
            let graph_ref = ref_graph_rc.borrow();
            let checker = PrivateExportChecker::new(&graph_ref);
            pipeline.private_export_diagnostics = checker.check(ep_sf, program);
        }

        // 5. Finalize `IncrementalCompilation` semantic dependency graph & analyzed records!
        unsafe {
            let l1 = &*pipeline.layer1;
            let inc = &*incremental_ptr;
            let swapped_updater =
                l1.semantic_dep_graph_updater
                    .replace(SemanticDepGraphUpdater::new(None));
            inc.with_semantic_dep_graph_updater(|target| {
                *target = swapped_updater;
            });
            inc.record_successful_analysis(&pipeline.l4().trait_compiler);
        }

        pipeline.analyzed = true;
    }

    /// Returns all diagnostics across the program:
    /// 1. Host / option construction diagnostics,
    /// 2. TypeScript syntactic, bind, program, global, and semantic diagnostics,
    /// 3. Angular decorator analysis, template, scope, cycle, provider, and `hostDirectives` diagnostics,
    /// 4. Private export diagnostics (`NG3001`),
    /// 5. Source-file validation diagnostics (`InitializerApiUsageRule`, `UnusedStandaloneImportsRule`,
    ///    `ForbiddenRequiredInitializerInvocationRule`),
    /// 6. Template type-checking (`TemplateTypeChecker`) and extended template diagnostics
    ///    (`ExtendedTemplateChecker`).
    pub fn get_diagnostics(&mut self) -> Vec<NgDiagnostic> {
        self.ensure_analyzed();

        let mut all = Vec::new();
        all.extend_from_slice(self.adapter.construction_diagnostics());

        // Global / program / config TypeScript diagnostics (in non-Local mode)
        if self.options.compilation_mode != CompilationMode::Local {
            all.extend(self.collect_global_ts_diagnostics());
        }

        // Per-file TypeScript diagnostics
        let checked_files = self.diagnostic_source_files();
        for sf in &checked_files {
            all.extend(self.collect_ts_diagnostics_for_file(*sf));
        }

        let run_extended =
            self.options.strict_templates || self.options.extended_diagnostics.is_some();
        let options_snapshot = self.options.clone();

        // Angular TraitCompiler + PrivateExport + SourceFileValidator + TemplateTypeChecker + ExtendedTemplateChecker diagnostics
        if let Some(pipeline) = &mut self.pipeline {
            for mut diag in pipeline.l4().trait_compiler.diagnostics() {
                enrich_diagnostic_guide(&mut diag);
                all.push(diag);
            }
            for mut diag in pipeline.private_export_diagnostics.clone() {
                enrich_diagnostic_guide(&mut diag);
                all.push(diag);
            }
            if options_snapshot.compilation_mode != CompilationMode::Local {
                for sf in &checked_files {
                    if let Some(val_diags) = pipeline
                        .l4()
                        .source_file_validator
                        .get_diagnostics_for_file(*sf)
                    {
                        for mut diag in val_diags {
                            enrich_diagnostic_guide(&mut diag);
                            all.push(diag);
                        }
                    }

                    let ttc = &mut *pipeline.layer5.template_type_checker;
                    for tpl_diag in ttc.get_diagnostics_for_file(*sf, OptimizeFor::WholeProgram) {
                        let mut diag = tpl_diag.into_ng_diagnostic();
                        enrich_diagnostic_guide(&mut diag);
                        all.push(diag);
                    }

                    if run_extended {
                        let trait_compiler = unsafe { &(*pipeline.layer4).trait_compiler };
                        let mut ext_checker =
                            ExtendedTemplateCheckerImpl::new(ttc, &options_snapshot);
                        let ext_diags = ErasedExtendedTemplateChecker::with(
                            &mut ext_checker,
                            |erased_ext| {
                                trait_compiler.run_additional_checks(*sf, |clazz, handler| {
                                    Some(handler.extended_template_check_erased(clazz, erased_ext))
                                })
                            },
                        );
                        for mut diag in ext_diags {
                            enrich_diagnostic_guide(&mut diag);
                            all.push(diag);
                        }
                    }
                }
            }
        }

        deduplicate_diagnostics(all)
    }

    /// Returns all TypeScript + Angular + template + extended template diagnostics originating in
    /// `file_name` (optimizing template type-checking for a single file).
    pub fn get_diagnostics_for_file(&mut self, file_name: &str) -> Vec<NgDiagnostic> {
        self.get_diagnostics_for_file_with_mode(file_name, OptimizeFor::SingleFile)
    }

    /// Returns all TypeScript + Angular + template + extended template diagnostics related to
    /// `file_name` using `optimize_for` (`OptimizeFor::SingleFile` vs `OptimizeFor::WholeProgram`).
    ///
    /// Mirrors `NgCompiler.getDiagnosticsForFile(file, optimizeFor)` in
    /// `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
    pub fn get_diagnostics_for_file_with_mode(
        &mut self,
        file_name: &str,
        optimize_for: OptimizeFor,
    ) -> Vec<NgDiagnostic> {
        self.ensure_analyzed();

        let resolved_sf = self.find_source_file(file_name);
        let Some(sf) = resolved_sf else {
            return Vec::new();
        };
        let target_name = sf.file_name();

        let mut file_diags = self.collect_ts_diagnostics_for_file(sf);
        let run_extended =
            self.options.strict_templates || self.options.extended_diagnostics.is_some();
        let options_snapshot = self.options.clone();

        if let Some(pipeline) = &mut self.pipeline {
            for mut diag in pipeline.l4().trait_compiler.diagnostics() {
                if diag.file.as_ref().is_some_and(|f| f.file_name() == target_name) {
                    enrich_diagnostic_guide(&mut diag);
                    file_diags.push(diag);
                }
            }
            for mut diag in pipeline.private_export_diagnostics.clone() {
                if diag.file.as_ref().is_some_and(|f| f.file_name() == target_name) {
                    enrich_diagnostic_guide(&mut diag);
                    file_diags.push(diag);
                }
            }
            if options_snapshot.compilation_mode != CompilationMode::Local {
                if let Some(val_diags) = pipeline
                    .l4()
                    .source_file_validator
                    .get_diagnostics_for_file(sf)
                {
                    for mut diag in val_diags {
                        enrich_diagnostic_guide(&mut diag);
                        file_diags.push(diag);
                    }
                }

                let ttc = &mut *pipeline.layer5.template_type_checker;
                for tpl_diag in ttc.get_diagnostics_for_file(sf, optimize_for) {
                    let mut diag = tpl_diag.into_ng_diagnostic();
                    enrich_diagnostic_guide(&mut diag);
                    file_diags.push(diag);
                }

                if run_extended {
                    let trait_compiler = unsafe { &(*pipeline.layer4).trait_compiler };
                    let mut ext_checker =
                        ExtendedTemplateCheckerImpl::new(ttc, &options_snapshot);
                    let ext_diags = ErasedExtendedTemplateChecker::with(
                        &mut ext_checker,
                        |erased_ext| {
                            trait_compiler.run_additional_checks(sf, |clazz, handler| {
                                Some(handler.extended_template_check_erased(clazz, erased_ext))
                            })
                        },
                    );
                    for mut diag in ext_diags {
                        enrich_diagnostic_guide(&mut diag);
                        file_diags.push(diag);
                    }
                }
            }
        }

        deduplicate_diagnostics(file_diags)
    }

    /// Returns configuration / option diagnostics only.
    pub fn get_option_diagnostics(&self) -> Vec<NgDiagnostic> {
        self.adapter.construction_diagnostics().to_vec()
    }

    /// Transforms every non-`.d.ts` project `SourceFile` with compiled Ivy definitions (`ɵfac`,
    /// `ɵcmp`, `ɵdir`, `ɵpipe`, `ɵmod`, `ɵinj`, `ɵprov`, `ɵsetClassMetadata`, `ConstantPool`,
    /// Angular decorator stripping, `import * as i0 from '@angular/core'`, and ES2022 JS type
    /// erasure), emits `.d.ts` declarations with `static ɵcmp: i0.ɵɵComponentDeclaration<...>`
    /// when `declaration: true`, writes all emitted files to the host [`FileSystem`], and returns
    /// an [`NgEmitResult`] containing the emitted file map!
    pub fn emit(&mut self) -> NgEmitResult {
        let emit_js = !self.options.ts_options.emit_declaration_only.is_true();
        let emit_dts = self.options.ts_options.get_emit_declarations();
        self.emit_with_options(false, emit_js, emit_dts)
    }

    /// Extended variant of [`Self::emit`] allowing explicit control over `force_emit`, JS emission,
    /// and `.d.ts` declaration emission (used by `perform_compilation` to honor `EmitFlags` and
    /// `forceEmit`).
    pub fn emit_with_options(
        &mut self,
        force_emit: bool,
        emit_js: bool,
        emit_dts: bool,
    ) -> NgEmitResult {
        self.ensure_analyzed();

        if !emit_js && !emit_dts {
            return NgEmitResult {
                emitted_files: IndexMap::new(),
                diagnostics: Vec::new(),
                emit_skipped: true,
            };
        }

        let emittable_files = self.emittable_source_files();
        let mut emitted_files: IndexMap<String, String> = IndexMap::new();
        let mut emit_diagnostics: Vec<NgDiagnostic> = Vec::new();

        let ts_options = self.options.ts_options;
        let emit_declaration_only = !emit_js || ts_options.emit_declaration_only.is_true();
        let is_core = self.is_core;
        let is_closure = self.options.annotate_for_closure_compiler;
        let support_jit = self.options.support_jit_mode;
        let target = ts_options.target;
        let cwd = self.adapter.get_current_directory();
        let case_sensitive = self.adapter.use_case_sensitive_file_names();

        // Step 1: Run `ivy_source_file_transformer` on every emittable project `.ts` file!
        for &sf in &emittable_files {
            if !force_emit && !emit_dts && self.incremental.safe_to_skip_emit(sf) {
                continue;
            }

            let emit_ctx = default_translator_emit_context();
            let mut default_import_tracker = DefaultImportTracker::new();

            let transformed_sf = {
                let pipeline = self.pipeline.as_mut().expect("pipeline initialized");
                let l1 = unsafe { &*pipeline.layer1 };
                let l2 = unsafe { &*pipeline.layer2 };
                let extra_imports_borrow = l1
                    .local_extra_imports_tracker
                    .as_ref()
                    .map(|rc| rc.borrow());

                let mut transformed = ivy_source_file_transformer(
                    sf,
                    &mut pipeline.l4_mut().trait_compiler,
                    &l1.reflector,
                    IvyTransformOptions {
                        import_rewriter: None,
                        default_import_tracker: Some(&mut default_import_tracker),
                        local_compilation_extra_imports_tracker: extra_imports_borrow.as_deref(),
                        perf: &NOOP_PERF_RECORDER,
                        is_core,
                        is_closure_compiler_enabled: is_closure,
                        emit_declaration_only,
                        ref_emitter: Some(&l2.ref_emitter),
                        enable_type_reification: false,
                        target,
                        emit_context: Some(emit_ctx),
                    },
                );

                if !emit_declaration_only {
                    transformed = alias_transform(
                        transformed,
                        pipeline.l4().trait_compiler.export_statements(),
                        Some(emit_ctx),
                    );

                    if support_jit && !l1.jit_declaration_registry.is_empty() {
                        let jit_reg = &l1.jit_declaration_registry;
                        let mut filter = |node: P<tsrs_ast::Node>| -> bool {
                            ClassDeclaration::try_from_node(node)
                                .is_some_and(|cls| jit_reg.is_jit_declaration(&cls))
                        };
                        transformed = angular_jit_application_transform(
                            transformed,
                            &l1.reflector,
                            is_core,
                            Some(&mut filter),
                            &mut emit_diagnostics,
                            Some(emit_ctx),
                        );
                    }
                    transformed = default_import_tracker
                        .preserve_used_imports_in_source_file(transformed, emit_ctx);
                }

                transformed
            };

            if !emit_declaration_only {
                let js_text = emit_ivy_js(transformed_sf, Some(ts_options), Some(emit_ctx));
                let js_out_path = compute_js_output_path(sf, &ts_options, self.program);
                let _ = self.adapter.write_file(&js_out_path, &js_text);
                emitted_files.insert(js_out_path, js_text);
                self.incremental.record_successful_emit(sf);
            }
        }

        // Collect any compilation-time diagnostics added by handlers during `compile_full`/`compile_partial`/`compile_local`
        if let Some(pipeline) = &self.pipeline {
            for mut diag in pipeline.l4().trait_compiler.diagnostics() {
                enrich_diagnostic_guide(&mut diag);
                emit_diagnostics.push(diag);
            }
        }

        // Step 2: Emit `.d.ts` files with Angular `static ɵcmp` / `static ɵdir` / `static ɵpipe` /
        // `static ɵmod` / `static ɵinj` / `static ɵprov` / `static ɵfac` declarations when
        // `declaration: true`!
        if emit_dts && !emittable_files.is_empty() {
            let captured_dts: Mutex<Vec<(String, String, Option<P<SourceFile>>)>> =
                Mutex::new(Vec::new());
            let capture_fn = |file_name: &str, text: &str, data: &mut WriteFileData| -> Result<(), String> {
                if is_dts_path(file_name) {
                    captured_dts.lock().unwrap().push((
                        file_name.to_owned(),
                        text.to_owned(),
                        data.source_file,
                    ));
                }
                Ok(())
            };

            let ts_emit_res = self.program.emit(
                &Context::default(),
                &EmitOptions {
                    target_source_files: Some(emittable_files.clone()),
                    emit_only: EmitOnly::EmitOnlyDts,
                    force_emit: true,
                    write_file: Some(&capture_fn),
                },
            );

            for &ts_diag in &ts_emit_res.diagnostics {
                emit_diagnostics.push(NgDiagnostic::from_ts_diagnostic(ts_diag));
            }

            let dts_entries = captured_dts.into_inner().unwrap();
            if let Some(pipeline) = &self.pipeline {
                let l1 = pipeline.l1();
                let l2 = pipeline.l2();

                for (dts_path, raw_dts_text, orig_sf_opt) in dts_entries {
                    let emit_ctx = default_translator_emit_context();
                    let parse_opts = SourceFileParseOptions {
                        file_name: dts_path.clone(),
                        path: tspath::to_path(&dts_path, &cwd, case_sensitive),
                        external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
                    };
                    let dts_sf = parse_source_file(parse_opts, &raw_dts_text, ScriptKind::TS);
                    dts_sf.is_declaration_file.set(true);

                    if let Some(orig_sf) = orig_sf_opt {
                        emit_ctx.set_original_ex(dts_sf.as_node(), orig_sf.as_node(), true);
                    }

                    let mut transformed_dts = transform_dts_source_file(
                        dts_sf,
                        &l1.dts_transforms,
                        &l1.reflector,
                        &l2.ref_emitter,
                        None,
                        Some(emit_ctx),
                    );

                    if l2.alias_exports_in_dts {
                        transformed_dts = alias_transform(
                            transformed_dts,
                            pipeline.l4().trait_compiler.export_statements(),
                            Some(emit_ctx),
                        );
                    }

                    let final_dts_text = print_source_file(transformed_dts, Some(emit_ctx));
                    let _ = self.adapter.write_file(&dts_path, &final_dts_text);
                    emitted_files.insert(dts_path, final_dts_text);
                }
            }
        }

        NgEmitResult {
            emitted_files,
            diagnostics: deduplicate_diagnostics(emit_diagnostics),
            emit_skipped: false,
        }
    }

    // ========================================================================
    // Resource, Metadata & HMR Inspection Methods
    // ========================================================================

    /// Returns all resource file paths (external templates and stylesheets) depended upon by
    /// `file_name`.
    pub fn get_resource_dependencies(&mut self, file_name: &str) -> Vec<String> {
        self.ensure_analyzed();
        let Some(sf) = self.find_source_file(file_name) else {
            return Vec::new();
        };
        let mut deps: Vec<String> = self
            .incremental
            .dep_graph
            .get_resource_dependencies(&sf)
            .into_iter()
            .map(AbsoluteFsPath::into_string)
            .collect();

        if let Some(pipeline) = &self.pipeline {
            let l1 = pipeline.l1();
            for &stmt in sf.statements().nodes() {
                if let Some(cls) = ClassDeclaration::try_from_node(stmt) {
                    if let Some(tpl) = l1.resource_registry.get_template(&cls)
                        && let Some(p) = &tpl.path
                    {
                        let s = p.as_str().to_owned();
                        if !deps.contains(&s) {
                            deps.push(s);
                        }
                    }
                    for style in l1.resource_registry.get_styles(&cls) {
                        if let Some(p) = &style.path {
                            let s = p.as_str().to_owned();
                            if !deps.contains(&s) {
                                deps.push(s);
                            }
                        }
                    }
                }
            }
        }

        deps
    }

    /// Returns all component declarations referencing `template_file_path`.
    pub fn get_components_with_template_file(
        &mut self,
        template_file_path: &str,
    ) -> IndexSet<DeclarationNode> {
        self.ensure_analyzed();
        let abs = path_str_to_abs_path(template_file_path);
        let Some(pipeline) = &self.pipeline else {
            return IndexSet::new();
        };
        pipeline
            .l1()
            .resource_registry
            .get_components_with_template(&abs)
            .into_iter()
            .map(|c| c.node)
            .collect()
    }

    /// Returns all component declarations referencing `style_file_path`.
    pub fn get_components_with_style_file(
        &mut self,
        style_file_path: &str,
    ) -> IndexSet<DeclarationNode> {
        self.ensure_analyzed();
        let abs = path_str_to_abs_path(style_file_path);
        let Some(pipeline) = &self.pipeline else {
            return IndexSet::new();
        };
        pipeline
            .l1()
            .resource_registry
            .get_components_with_style(&abs)
            .into_iter()
            .map(|c| c.node)
            .collect()
    }

    /// Returns registered [`DirectiveResources`] (template + styles + host bindings) for `class_decl`.
    pub fn get_directive_resources(
        &mut self,
        class_decl: &ClassDeclaration,
    ) -> Option<DirectiveResources> {
        self.ensure_analyzed();
        let pipeline = self.pipeline.as_ref()?;
        let l1 = pipeline.l1();
        let template = l1.resource_registry.get_template(class_decl);
        let styles = l1.resource_registry.get_styles(class_decl);
        let host_bindings = l1.resource_registry.get_host_bindings(class_decl);
        let is_registered_dir = l1
            .meta_reader
            .get_directive_metadata(&Reference::new(class_decl.clone()))
            .is_some();
        if !is_registered_dir && template.is_none() && styles.is_empty() && host_bindings.is_none()
        {
            return None;
        }
        Some(DirectiveResources {
            template,
            styles: Some(styles),
            host_bindings,
        })
    }

    /// Looks up registered Angular metadata (`DirectiveMeta`, `PipeMeta`, or `NgModuleMeta`) for
    /// `class_decl`.
    pub fn get_meta(&mut self, class_decl: &ClassDeclaration) -> Option<CompiledClassMetadata> {
        self.ensure_analyzed();
        let pipeline = self.pipeline.as_ref()?;
        let meta_reader = pipeline.l1().meta_reader.as_ref();
        let ref_ = Reference::new(class_decl.clone());
        if let Some(dir) = meta_reader.get_directive_metadata(&ref_) {
            return Some(CompiledClassMetadata::Directive(Box::new(dir)));
        }
        if let Some(pipe) = meta_reader.get_pipe_metadata(&ref_) {
            return Some(CompiledClassMetadata::Pipe(pipe));
        }
        if let Some(ng_mod) = meta_reader.get_ng_module_metadata(&ref_) {
            return Some(CompiledClassMetadata::NgModule(ng_mod));
        }
        None
    }

    /// Emits an ESM Hot Module Replacement (HMR) update module (`export default function ...`) for
    /// `class_decl` when `enable_hmr` is enabled on [`NgCompilerOptions`].
    pub fn emit_hmr_update_module(&mut self, class_decl: &ClassDeclaration) -> Option<String> {
        if !self.options.enable_hmr {
            return None;
        }
        self.ensure_analyzed();
        let pipeline = self.pipeline.as_ref()?;
        let update_decl_node = pipeline
            .l4()
            .trait_compiler
            .compile_hmr_update_callback(class_decl.node, None)?;
        if let Some(hmr_sf) = get_source_file_of_node(update_decl_node) {
            Some(emit_ivy_js(hmr_sf, Some(self.options.ts_options), None))
        } else {
            Some(print_node(update_decl_node))
        }
    }

    // ========================================================================
    // Template Type Checker, Indexer & API Docs Convenience Methods
    // ========================================================================

    /// Ensures the compilation pipeline is analyzed and returns a mutable reference to the
    /// [`TemplateTypeChecker`] for querying template diagnostics, symbols, types, and completions.
    ///
    /// Mirrors `NgCompiler.getTemplateTypeChecker()` in
    /// `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
    pub fn get_template_type_checker(&mut self) -> &mut dyn TemplateTypeChecker {
        self.ensure_analyzed();
        let pipeline = self.pipeline.as_mut().expect("pipeline initialized");
        &mut *pipeline.layer5.template_type_checker
    }

    /// Indexes all resolved components in the program and returns a map from component
    /// [`DeclarationNode`] to [`IndexedComponent`].
    ///
    /// Mirrors `NgCompiler.getIndexedComponents()` in
    /// `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
    pub fn get_indexed_components(
        &mut self,
    ) -> FxHashMap<DeclarationNode, IndexedComponent<DeclarationNode>> {
        self.ensure_analyzed();
        let Some(pipeline) = &self.pipeline else {
            return FxHashMap::default();
        };
        let mut ctx = NgtscIndexingContext::new();
        pipeline.l4().trait_compiler.index(&mut ctx);
        ctx.generate_analysis().into_iter().collect()
    }

    /// Extracts public API documentation entries (`Vec<DocEntry>`) exported from `file_name`.
    ///
    /// Mirrors `NgCompiler.getApiDocumentation(...)` in
    /// `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
    pub fn extract_api_docs(&mut self, file_name: &str) -> Vec<DocEntry> {
        let root_dir = self
            .adapter
            .root_dirs()
            .first()
            .map_or_else(|| self.adapter.get_current_directory(), |p| p.as_str().to_owned());
        DocsExtractor::extract_from_compiler(
            self,
            file_name,
            &root_dir,
            &std::collections::HashSet::new(),
        )
        .map_or_else(|_| Vec::new(), |res| res.entries)
    }

    /// Extracts translatable i18n messages from all analyzed component templates into `bundle`.
    ///
    /// Mirrors `NgCompiler.xi18n(ctx)` in
    /// `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
    pub fn xi18n(&mut self, bundle: &mut ngrs_compiler::i18n::MessageBundle) {
        self.ensure_analyzed();
        if let Some(pipeline) = &self.pipeline {
            pipeline.l4().trait_compiler.xi18n(bundle);
        }
    }

    // ========================================================================
    // Internal SourceFile Filtering & TS Diagnostics Helpers
    // ========================================================================

    fn analyzable_source_files(&self) -> Vec<P<SourceFile>> {
        self.program
            .get_source_files()
            .iter()
            .copied()
            .filter(|&sf| {
                !sf.is_declaration_file()
                    && !is_dts_path(sf.file_name())
                    && !self.program.is_source_file_from_external_library(sf)
                    && !self.program.is_source_file_default_library(sf.path())
                    && !sf.file_name().ends_with(".ngtypecheck.ts")
                    && !self.adapter.is_resource(sf)
            })
            .collect()
    }

    fn diagnostic_source_files(&self) -> Vec<P<SourceFile>> {
        self.analyzable_source_files()
            .into_iter()
            .filter(|&sf| !self.adapter.is_shim(sf))
            .collect()
    }

    fn emittable_source_files(&self) -> Vec<P<SourceFile>> {
        let ignore = self.adapter.ignore_for_emit();
        self.analyzable_source_files()
            .into_iter()
            .filter(|&sf| !ignore.contains(&sf) && !self.adapter.is_shim(sf))
            .collect()
    }

    fn find_source_file(&self, file_name: &str) -> Option<P<SourceFile>> {
        if let Some(sf) = self.program.get_source_file(file_name) {
            return Some(sf);
        }
        let target_abs = path_str_to_abs_path(file_name);
        self.program
            .get_source_files()
            .iter()
            .copied()
            .find(|&sf| source_file_to_abs_path(&sf) == target_abs)
    }

    fn collect_global_ts_diagnostics(&mut self) -> Vec<NgDiagnostic> {
        if let Some(cached) = &self.global_ts_diagnostics_cached {
            return cached.clone();
        }
        let ctx = Context::default();
        let mut out = Vec::new();
        for d in self.program.get_config_file_parsing_diagnostics() {
            out.push(NgDiagnostic::from_ts_diagnostic(d));
        }
        for d in self.program.get_program_diagnostics() {
            out.push(NgDiagnostic::from_ts_diagnostic(d));
        }
        if !self.options.ts_options.no_lib.is_true() {
            for d in self.program.get_global_diagnostics(&ctx) {
                out.push(NgDiagnostic::from_ts_diagnostic(d));
            }
        }
        self.global_ts_diagnostics_cached = Some(out.clone());
        out
    }

    fn collect_ts_diagnostics_for_file(&mut self, sf: P<SourceFile>) -> Vec<NgDiagnostic> {
        let key = sf.file_name().to_owned();
        if let Some(cached) = self.ts_diagnostics_cache.get(&key) {
            return cached.clone();
        }

        let ctx = Context::default();
        let mut diags = Vec::new();

        for d in self.program.get_syntactic_diagnostics(&ctx, Some(sf)) {
            diags.push(NgDiagnostic::from_ts_diagnostic(d));
        }

        if self.options.compilation_mode != CompilationMode::Local {
            for d in self.program.get_bind_diagnostics(&ctx, Some(sf)) {
                diags.push(NgDiagnostic::from_ts_diagnostic(d));
            }
            for d in self.program.get_semantic_diagnostics(&ctx, Some(sf)) {
                if self.options.ts_options.no_lib.is_true() && d.code() == 2318 {
                    continue;
                }
                diags.push(NgDiagnostic::from_ts_diagnostic(d));
            }
        }

        self.ts_diagnostics_cache.insert(key, diags.clone());
        diags
    }
}

// ============================================================================
// Free Helpers
// ============================================================================

fn detect_is_angular_core_package(program: &Program) -> bool {
    let Some(r3_sf) = program
        .get_source_files()
        .iter()
        .copied()
        .find(|sf| sf.file_name().ends_with("r3_symbols.ts"))
    else {
        return false;
    };
    !r3_sf.is_declaration_file() && !program.is_source_file_from_external_library(r3_sf)
}

fn enrich_diagnostic_guide(diag: &mut NgDiagnostic) {
    if let Some(code) = error_code_with_guide_from_diagnostic_code(diag.code) {
        let flat = diag.flatten_message();
        if !flat.contains("https://angular.dev/errors/") {
            match &mut diag.message_text {
                NgDiagnosticMessageText::Flat(text) => {
                    *text = add_diagnostic_details(code, text);
                }
                NgDiagnosticMessageText::Chain(chain) => {
                    chain.message_text = add_diagnostic_details(code, &chain.message_text);
                }
            }
        }
    }
}

fn deduplicate_diagnostics(diags: Vec<NgDiagnostic>) -> Vec<NgDiagnostic> {
    let mut seen: FxHashSet<(i32, Option<String>, Option<u32>, Option<u32>, String)> =
        FxHashSet::default();
    let mut out = Vec::with_capacity(diags.len());
    for d in diags {
        let key = (
            d.code,
            d.file.map(|f| f.file_name().to_owned()),
            d.start,
            d.length,
            d.flatten_message(),
        );
        if seen.insert(key) {
            out.push(d);
        }
    }
    out
}

fn compute_js_output_path(
    sf: P<SourceFile>,
    ts_options: &CompilerOptions,
    program: &Program,
) -> String {
    let out_paths = outputpaths::get_output_paths_for(
        sf,
        ts_options,
        program,
        ForceEmitPaths::default(),
    );
    let js_path = out_paths.js_file_path();
    if !js_path.is_empty() {
        return js_path.to_owned();
    }
    let file_name = sf.file_name();
    if let Some(stem) = file_name.strip_suffix(".tsx") {
        format!("{stem}.js")
    } else if let Some(stem) = file_name.strip_suffix(".mts") {
        format!("{stem}.mjs")
    } else if let Some(stem) = file_name.strip_suffix(".cts") {
        format!("{stem}.cjs")
    } else if let Some(stem) = file_name.strip_suffix(".ts") {
        format!("{stem}.js")
    } else {
        format!("{file_name}.js")
    }
}
