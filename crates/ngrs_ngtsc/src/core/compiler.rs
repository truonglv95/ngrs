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
    AbsoluteModuleStrategy, AliasStrategy, AliasingHost, DefaultImportTracker,
    DeferredSymbolTracker, FnUnifiedModulesHost, ImportFlags, ImportedSymbolsTracker,
    LocalCompilationExtraImportsTracker, LocalIdentifierStrategy, LogicalProjectStrategy,
    ModuleResolver, PrivateExportAliasingHost, Reference, ReferenceEmitResult,
    ReferenceEmitStrategy, ReferenceEmitter, RelativePathStrategy, UnifiedModulesAliasingHost,
    UnifiedModulesHost, UnifiedModulesStrategy,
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
    ComponentScopeReader, CompoundComponentScopeReader, LocalModuleScopeRegistry,
    MetadataDtsModuleScopeResolver, StandaloneComponentScopeReader, TypeCheckScopeRegistry,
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
use super::feature_detection::core_version_supports_feature;
use super::host::NgCompilerHost;
use super::options::NgCompilerOptions;

/// Custom TypeScript `SourceFile` AST transformer callback (`(sf, emit_ctx) -> sf`).
pub type CustomTsTransformer =
    Arc<dyn Fn(P<SourceFile>, P<tsrs_printer::EmitContext>) -> P<SourceFile> + Send + Sync>;

/// Custom `beforeTs` and `afterTs` transformers mirroring `api.CustomTransformers`.
#[derive(Clone, Default)]
pub struct NgCustomTransformers {
    pub before_ts: Vec<CustomTsTransformer>,
    pub after_ts: Vec<CustomTsTransformer>,
}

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
export declare class InjectionToken<T> { constructor(_desc?: string, options?: { providedIn?: any; factory: () => T }); }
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
export declare function ɵassertType<T>(value: unknown): asserts value is T;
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
            if let Some(sf) = get_source_file(ref_.node)
                && (sf.is_declaration_file() || is_dts_path(sf.file_name()))
            {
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

#[derive(Clone, Copy)]
struct AdapterUnifiedModulesHost<'a>(&'a dyn NgCompilerAdapter);

impl UnifiedModulesHost for AdapterUnifiedModulesHost<'_> {
    fn file_name_to_module_name(
        &self,
        imported_file_path: &str,
        containing_file_path: &str,
    ) -> String {
        self.0
            .file_name_to_module_name(imported_file_path, containing_file_path)
            .unwrap_or_else(|| imported_file_path.to_owned())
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
        let _dest_sf = get_source_file(ref_.node)?;
        self.inner.emit(ref_, context, import_flags)
    }
}

/// Wraps [`LocalMetadataRegistry`] so a [`Reference<ClassDeclaration>`] retained in a reused
/// incremental `prior_analysis` whose target file was re-parsed in `program` transparently
/// resolves against the updated [`ClassDeclaration`] in `program`.
struct ProgramAwareLocalMetadataReader {
    inner: Rc<LocalMetadataRegistry>,
    program: &'static Program,
}

impl ProgramAwareLocalMetadataReader {
    fn rebind_ref(&self, node: &Reference<ClassDeclaration>) -> Option<Reference<ClassDeclaration>> {
        if node.node.source_file_path.is_empty() || node.node.name.is_empty() {
            return None;
        }
        let sf = self.program.get_source_file(&node.node.source_file_path)?;
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == node.node.name
                && cls != node.node
            {
                return Some(Reference::new(cls));
            }
        }
        None
    }
}

impl MetadataReader for ProgramAwareLocalMetadataReader {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        self.inner.get_directive_metadata(node).or_else(|| {
            let rebound = self.rebind_ref(node)?;
            self.inner.get_directive_metadata(&rebound)
        })
    }

    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        self.inner.get_ng_module_metadata(node).or_else(|| {
            let rebound = self.rebind_ref(node)?;
            self.inner.get_ng_module_metadata(&rebound)
        })
    }

    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        self.inner.get_pipe_metadata(node).or_else(|| {
            let rebound = self.rebind_ref(node)?;
            self.inner.get_pipe_metadata(&rebound)
        })
    }
}

#[derive(Clone, Copy)]
struct ParallelCompoundMetadataReader<'a> {
    local: &'a LocalMetadataRegistry,
    program: &'static Program,
    dts: &'a DtsMetadataReader<crate::reflection::ParallelProgramReflectionHost>,
}

impl ParallelCompoundMetadataReader<'_> {
    fn rebind_ref(&self, node: &Reference<ClassDeclaration>) -> Option<Reference<ClassDeclaration>> {
        if node.node.source_file_path.is_empty() || node.node.name.is_empty() {
            return None;
        }
        let sf = self.program.get_source_file(&node.node.source_file_path)?;
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == node.node.name
                && cls != node.node
            {
                return Some(Reference::new(cls));
            }
        }
        None
    }
}

impl MetadataReader for ParallelCompoundMetadataReader<'_> {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        self.local
            .get_directive_metadata(node)
            .or_else(|| {
                let rebound = self.rebind_ref(node)?;
                self.local.get_directive_metadata(&rebound)
            })
            .or_else(|| self.dts.get_directive_metadata(node))
    }

    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        self.local
            .get_ng_module_metadata(node)
            .or_else(|| {
                let rebound = self.rebind_ref(node)?;
                self.local.get_ng_module_metadata(&rebound)
            })
            .or_else(|| self.dts.get_ng_module_metadata(node))
    }

    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        self.local
            .get_pipe_metadata(node)
            .or_else(|| {
                let rebound = self.rebind_ref(node)?;
                self.local.get_pipe_metadata(&rebound)
            })
            .or_else(|| self.dts.get_pipe_metadata(node))
    }
}

struct ParallelCompoundScopeReader<'a, S> {
    standalone: &'a S,
    local_modules: &'a crate::scope::FrozenLocalModuleScopeSnapshot,
}

impl<S: crate::scope::ComponentScopeReader> crate::scope::ComponentScopeReader
    for ParallelCompoundScopeReader<'_, S>
{
    fn get_scope_for_component(
        &self,
        clazz: &ClassDeclaration,
    ) -> Option<crate::scope::ComponentScope> {
        self.standalone
            .get_scope_for_component(clazz)
            .or_else(|| self.local_modules.get_scope_for_component(clazz))
    }

    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<crate::scope::RemoteScope> {
        self.local_modules.get_remote_scope(clazz)
    }
}

fn build_parallel_ref_emitter<'a>(
    program: &'static Program,
    par_reflector: &'a crate::reflection::ParallelProgramReflectionHost,
    options: &NgCompilerOptions,
    effective_compilation_mode: CompilationMode,
    root_dirs: &[AbsoluteFsPath],
    case_sensitive: bool,
) -> ReferenceEmitter<'a> {
    let reflector_dyn: &'a dyn ReflectionHost = par_reflector;
    let mut strategies: Vec<Box<dyn ReferenceEmitStrategy + 'a>> =
        vec![Box::new(LocalIdentifierStrategy)];

    if options.generate_deep_reexports {
        strategies.push(Box::new(AliasStrategy::new()));
    }
    if effective_compilation_mode != CompilationMode::Local {
        strategies.push(Box::new(AbsoluteModuleStrategy::new(
            program,
            ModuleResolver::from_program(program),
            reflector_dyn,
        )));

        if options
            .ts_options
            .root_dirs
            .as_ref()
            .is_some_and(|r| !r.is_empty())
        {
            let logical_fs = LogicalFileSystem::new(
                root_dirs.to_vec(),
                &SimpleCanonicalProvider { case_sensitive },
            );
            strategies.push(Box::new(SafeLogicalProjectStrategy::new(
                reflector_dyn,
                logical_fs,
            )));
        } else {
            strategies.push(Box::new(RelativePathStrategy::new(reflector_dyn)));
        }
    } else {
        strategies.push(Box::new(RelativePathStrategy::new(reflector_dyn)));
    }

    ReferenceEmitter::new(strategies)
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
    can_build_parallel_ref_emitter: bool,
    exported_provider_resolver: ExportedProviderStatusResolver<&'a dyn MetadataReader>,
    usage_tracker: Rc<SimpleTemplateUsageTracker<&'a dyn MetadataReader>>,
}

struct Layer3a<'a> {
    scope_registry: Rc<LocalModuleScopeRegistry<'a>>,
    meta_registry: CompoundMetadataRegistry<'a>,
}

type StandaloneDtsScopeResolver<'a> =
    MetadataDtsModuleScopeResolver<'a, &'a DtsMetadataReader<TypeScriptReflectionHost<'static>>>;
type StandaloneScopeReaderType<'a> = StandaloneComponentScopeReader<
    &'a dyn MetadataReader,
    &'a LocalModuleScopeRegistry<'a>,
    Rc<StandaloneDtsScopeResolver<'a>>,
>;

struct Layer3b<'a> {
    standalone_dts_scope_resolver: Rc<StandaloneDtsScopeResolver<'a>>,
    standalone_scope_reader: Rc<StandaloneScopeReaderType<'a>>,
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
        one_shot_mode: bool,
        perf: &'static dyn PerfRecorder,
    ) -> Self {
        // SAFETY: `adapter` and `incremental` live inside `NgCompiler` and outlive
        // `CompilationPipeline` (which is explicitly dropped before both in `NgCompiler::drop`).
        let adapter_ref: &'static dyn NgCompilerAdapter = unsafe { &*adapter };
        let incremental_ref: &'static IncrementalCompilation<ClassRecord, FileTypeCheckingData> =
            unsafe { &*incremental };

        let emit_declaration_only = options.ts_options.emit_declaration_only.is_true()
            && options.experimental_allow_emit_declaration_only;
        let effective_compilation_mode = if is_core {
            CompilationMode::Full
        } else if emit_declaration_only {
            CompilationMode::Local
        } else {
            options.compilation_mode
        };

        assert!(
            effective_compilation_mode != CompilationMode::Partial || options.support_test_bed,
            "TestBed support (\"supportTestBed\" option) cannot be disabled in partial compilation mode."
        );
        assert!(
            effective_compilation_mode != CompilationMode::Partial || options.support_jit_mode,
            "JIT mode support (\"supportJitMode\" option) cannot be disabled in partial compilation mode."
        );
        assert!(
            options.support_jit_mode || !options.forbid_orphan_rendering,
            "JIT mode support (\"supportJitMode\" option) cannot be disabled when forbidOrphanComponents is set to true"
        );

        let reflector = if effective_compilation_mode == CompilationMode::Local {
            TypeScriptReflectionHost::from_program_with_options(program, true, false)
        } else {
            TypeScriptReflectionHost::from_program(program)
        };
        let dts_reflector = TypeScriptReflectionHost::from_program(program);
        let local_meta_registry = Rc::new(LocalMetadataRegistry::new());
        let dts_meta_reader = Rc::new(DtsMetadataReader::new(dts_reflector));
        let compound_reader = CompoundMetadataReader::new(vec![
            Box::new(ProgramAwareLocalMetadataReader {
                inner: Rc::clone(&local_meta_registry),
                program,
            }),
            Box::new(Rc::clone(&dts_meta_reader)),
        ]);
        let meta_reader: Rc<dyn MetadataReader> = Rc::new(compound_reader);

        let resource_registry = ResourceRegistry::new();
        let jit_declaration_registry = JitDeclarationRegistry::new();
        let dts_transforms = DtsTransformRegistry::default();
        let import_tracker = ImportedSymbolsTracker::new();
        let only_explicit_defer = effective_compilation_mode == CompilationMode::Local;
        let deferred_symbol_tracker =
            RefCell::new(DeferredSymbolTracker::from_program(program, only_explicit_defer));
        let local_extra_imports_tracker = (effective_compilation_mode == CompilationMode::Local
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
        let eval_dep_tracker_opt: Option<&'static dyn EvaluatorDepTracker> =
            (!one_shot_mode).then_some(&incremental_ref.dep_graph as &'static dyn EvaluatorDepTracker);
        let sem_updater_opt = (!one_shot_mode).then_some(&l1.semantic_dep_graph_updater);

        let evaluator = PartialEvaluator::new(reflector_dyn, eval_dep_tracker_opt);
        let injectable_registry = InjectableClassRegistry::new(reflector_dyn, is_core);

        // ReferenceEmitter & AliasingHost strategies (`compiler.ts:1358-1417`)
        let has_unified_host = (options.use_host_for_import_generation
            || options.use_host_for_import_and_alias_generation)
            && adapter_ref
                .file_name_to_module_name("/__probe__.ts", "/__probe__.ts")
                .is_some();

        let mut strategies: Vec<Box<dyn ReferenceEmitStrategy + 'static>> =
            vec![Box::new(LocalIdentifierStrategy)];

        let (use_private_export_aliasing, use_unified_aliasing) = if has_unified_host {
            if options.use_host_for_import_and_alias_generation {
                strategies.push(Box::new(AliasStrategy::new()));
            }
            strategies.push(Box::new(UnifiedModulesStrategy::new(
                reflector_dyn,
                AdapterUnifiedModulesHost(adapter_ref),
            )));
            (false, options.use_host_for_import_and_alias_generation)
        } else {
            let private_aliasing =
                adapter_ref.entry_point().is_none() && options.generate_deep_reexports;
            if private_aliasing {
                strategies.push(Box::new(AliasStrategy::new()));
            }
            if effective_compilation_mode != CompilationMode::Local {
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

                if options
                    .ts_options
                    .root_dirs
                    .as_ref()
                    .is_some_and(|r| !r.is_empty())
                {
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
                } else {
                    strategies.push(Box::new(RelativePathStrategy::new(reflector_dyn)));
                }
            } else {
                strategies.push(Box::new(RelativePathStrategy::new(reflector_dyn)));
            }
            (private_aliasing, false)
        };

        let ref_emitter = ReferenceEmitter::new(strategies);

        let alias_exports_in_dts = use_private_export_aliasing
            && PrivateExportAliasingHost::new(reflector_dyn).alias_exports_in_dts();

        let exported_provider_resolver = ExportedProviderStatusResolver::new(meta_reader_dyn);
        let usage_tracker = Rc::new(SimpleTemplateUsageTracker::new(meta_reader_dyn));

        let can_build_parallel_ref_emitter =
            !has_unified_host && adapter_ref.entry_point().is_none();

        let layer2_ptr = Box::into_raw(Box::new(Layer2 {
            evaluator,
            injectable_registry,
            ref_emitter,
            alias_exports_in_dts,
            can_build_parallel_ref_emitter,
            exported_provider_resolver,
            usage_tracker,
        }));
        let l2: &'static Layer2<'static> = unsafe { &*layer2_ptr };

        let make_aliasing_host = || -> Option<Box<dyn AliasingHost + 'static>> {
            if use_unified_aliasing {
                Some(Box::new(UnifiedModulesAliasingHost::new(
                    AdapterUnifiedModulesHost(adapter_ref),
                )))
            } else if use_private_export_aliasing {
                Some(Box::new(PrivateExportAliasingHost::new(reflector_dyn)))
            } else {
                None
            }
        };
        let dts_aliasing_host = make_aliasing_host();
        let standalone_dts_aliasing_host = make_aliasing_host();
        let local_aliasing_host = make_aliasing_host();

        let dts_scope_resolver =
            MetadataDtsModuleScopeResolver::new(l1.dts_meta_reader.as_ref(), dts_aliasing_host);
        let standalone_dts_scope_resolver = Rc::new(MetadataDtsModuleScopeResolver::new(
            l1.dts_meta_reader.as_ref(),
            standalone_dts_aliasing_host,
        ));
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

        let standalone_scope_reader = Rc::new(StandaloneComponentScopeReader::new(
            meta_reader_dyn,
            scope_reg_ref,
            Rc::clone(&standalone_dts_scope_resolver),
        ));
        let scope_reader = Rc::new(CompoundComponentScopeReader::new(vec![
            Box::new(Rc::clone(&standalone_scope_reader)),
            Box::new(Rc::clone(&l3a.scope_registry)),
        ]));
        let type_check_scope_registry =
            TypeCheckScopeRegistry::from_readers(Rc::clone(&scope_reader), meta_reader_dyn);

        let layer3b_ptr = Box::into_raw(Box::new(Layer3b {
            standalone_dts_scope_resolver,
            standalone_scope_reader,
            scope_reader,
            type_check_scope_registry,
            incremental_adapter: TtcIncrementalAdapter(incremental_ref),
        }));
        let l3b: &'static Layer3b<'static> = unsafe { &*layer3b_ptr };

        // Instantiate all 6 Angular DecoratorHandlers!
        let core_ver = options.angular_core_version.as_deref();
        let enable_block_syntax = options.enable_block_syntax
            && core_ver.is_none_or(|ver| core_version_supports_feature(ver, ">= 17.0.0"));
        let enable_let_syntax = options.enable_let_syntax
            && core_ver.is_none_or(|ver| core_version_supports_feature(ver, ">= 18.1.0"));
        let implicit_standalone = options.implicit_standalone_value.unwrap_or_else(|| {
            core_ver.is_none_or(|ver| core_version_supports_feature(ver, ">= 19.0.0"))
        });
        let type_check_host_bindings = options.type_check_host_bindings.unwrap_or_else(|| {
            core_ver.is_none_or(|ver| core_version_supports_feature(ver, ">= 20.0.0"))
        });
        let legacy_optional_chaining = options.legacy_optional_chaining
            || core_ver.is_some_and(|ver| !core_version_supports_feature(ver, ">= 22.0.0"));
        let enable_dom_only =
            core_ver.is_none_or(|ver| core_version_supports_feature(ver, ">= 20.1.0-0"));
        let enable_css_var_namespacing = options.enable_css_var_namespacing.unwrap_or_else(|| {
            core_ver.is_some_and(|ver| {
                ver != super::feature_detection::PLACEHOLDER_CORE_VERSION
                    && core_version_supports_feature(ver, ">= 22.4.0-0")
            })
        });
        let include_class_metadata = options.support_test_bed;
        let cycle_strategy = options.cycle_handling_strategy.unwrap_or({
            if options.flat_module_out_file.is_some()
                || effective_compilation_mode == CompilationMode::Partial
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
        let effective_root_dirs = if root_dir_strings.is_empty() {
            vec!["/".to_owned()]
        } else {
            root_dir_strings
        };
        let mut hmr_root_dirs: Vec<String> = Vec::with_capacity(effective_root_dirs.len() + 4);
        let mut push_hmr_root = |candidate: String| {
            if !candidate.is_empty() && !hmr_root_dirs.contains(&candidate) {
                hmr_root_dirs.push(candidate);
            }
        };
        for dir in &effective_root_dirs {
            push_hmr_root(dir.clone());
            if crate::file_system::is_file_system_configured() {
                let fs = crate::file_system::get_file_system();
                if let Ok(real) = fs.realpath(&crate::file_system::AbsoluteFsPath::new_unchecked(
                    dir.clone(),
                )) {
                    push_hmr_root(real.into_string());
                }
            }
        }
        if let Some(ws_root) = options.workspace_root.as_deref().filter(|s| !s.is_empty()) {
            let resolved_ws = if crate::file_system::is_file_system_configured() {
                let fs = crate::file_system::get_file_system();
                let abs = fs.resolve(&[ws_root]);
                let abs_str = abs.as_str().to_owned();
                push_hmr_root(abs_str.clone());
                if let Ok(real) = fs.realpath(&abs) {
                    push_hmr_root(real.into_string());
                }
                abs_str
            } else {
                ws_root.to_owned()
            };
            push_hmr_root(resolved_ws);
        }
        if !options.ts_options.config_file_path.is_empty()
            && crate::file_system::is_file_system_configured()
        {
            let fs = crate::file_system::get_file_system();
            let cfg_dir =
                fs.resolve(&[&fs.dirname_str(options.ts_options.config_file_path.as_str())]);
            push_hmr_root(cfg_dir.as_str().to_owned());
            if let Ok(real) = fs.realpath(&cfg_dir) {
                push_hmr_root(real.into_string());
            }
        }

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
            eval_dep_tracker_opt,
            &l2.injectable_registry,
            sem_updater_opt,
            Some(perf),
            &l1.import_tracker,
            Some(&l1.deferred_symbol_tracker),
            l1.local_extra_imports_tracker.as_ref(),
            &l1.jit_declaration_registry,
            ComponentHandlerOptions {
                is_core,
                strict_ctor_deps: options.strict_injection_parameters,
                root_dirs: effective_root_dirs,
                hmr_root_dirs,
                use_case_sensitive_file_names: adapter_ref.use_case_sensitive_file_names(),
                default_preserve_whitespaces: options.preserve_whitespaces,
                i18n_use_external_ids: options.i18n_use_external_ids,
                enable_i18n_legacy_message_id_format: options.enable_i18n_legacy_message_id_format,
                use_poisoned_data: options.use_poisoned_data,
                i18n_normalize_line_endings_in_icus: options.i18n_normalize_line_endings_in_icus,
                cycle_handling_strategy: cycle_strategy,
                annotate_for_closure_compiler: options.annotate_for_closure_compiler,
                include_class_metadata,
                compilation_mode: effective_compilation_mode,
                forbid_orphan_rendering: options.forbid_orphan_rendering,
                enable_block_syntax,
                enable_let_syntax,
                external_runtime_styles: options.external_runtime_styles,
                i18n_preserve_significant_whitespace: options.i18n_preserve_significant_whitespace,
                strict_standalone: options.strict_standalone,
                enable_hmr: options.enable_hmr,
                implicit_standalone_value: implicit_standalone,
                type_check_host_bindings,
                emit_declaration_only,
                legacy_optional_chaining,
                enable_css_var_namespacing,
                enable_dom_only,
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
            sem_updater_opt,
            DirectiveHandlerOptions {
                is_core,
                strict_ctor_deps: options.strict_injection_parameters,
                annotate_for_closure_compiler: options.annotate_for_closure_compiler,
                include_class_metadata,
                compilation_mode: effective_compilation_mode,
                strict_standalone: options.strict_standalone,
                implicit_standalone_value: implicit_standalone,
                use_poisoned_data: options.use_poisoned_data,
                type_check_host_bindings,
                emit_declaration_only,
                legacy_optional_chaining,
                enable_css_var_namespacing,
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
                compilation_mode: effective_compilation_mode,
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
                compilation_mode: effective_compilation_mode,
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
            sem_updater_opt,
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
                include_selector_scope: options.support_jit_mode
                    && effective_compilation_mode != CompilationMode::Partial,
                compilation_mode: effective_compilation_mode,
                emit_declaration_only,
            },
        )
        .with_cycle_analyzer(&l1.cycle_analyzer);

        let service_handler = InjectableServiceHandler::new(
            reflector_dyn,
            perf,
            InjectableServiceHandlerOptions {
                is_core,
                include_class_metadata,
                compilation_mode: effective_compilation_mode,
            },
        );

        let tc_options = TraitCompilerOptions::new(&l1.dts_transforms)
            .with_perf(perf)
            .with_incremental_build(&l3b.incremental_adapter)
            .with_compile_non_exported_classes(options.compile_non_exported_classes)
            .with_compilation_mode(effective_compilation_mode)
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
            TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()])
                .with_reuse_original_source_files(!program.single_threaded());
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

/// Env-gated phase profiler (`NGRS_PHASE_TIMING=1`) printing wall-clock ms & macOS RSS.
pub(crate) fn phase_timing_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("NGRS_PHASE_TIMING").is_some())
}

#[cfg(target_os = "macos")]
pub(crate) fn current_and_max_rss_mib() -> (f64, f64) {
    #[repr(C)]
    struct MachTaskBasicInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: [u32; 2],
        system_time: [u32; 2],
        policy: i32,
        suspend_count: i32,
    }
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(
            target_task: u32,
            flavor: u32,
            task_info_out: *mut MachTaskBasicInfo,
            task_info_out_cnt: *mut u32,
        ) -> i32;
    }
    const MACH_TASK_BASIC_INFO: u32 = 20;
    let mut info = std::mem::MaybeUninit::<MachTaskBasicInfo>::zeroed();
    let mut count = (std::mem::size_of::<MachTaskBasicInfo>() / std::mem::size_of::<u32>()) as u32;
    let kr = unsafe {
        task_info(
            mach_task_self_,
            MACH_TASK_BASIC_INFO,
            info.as_mut_ptr(),
            &raw mut count,
        )
    };
    if kr == 0 {
        let info = unsafe { info.assume_init() };
        (
            info.resident_size as f64 / (1024.0 * 1024.0),
            info.resident_size_max as f64 / (1024.0 * 1024.0),
        )
    } else {
        (0.0, 0.0)
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn current_and_max_rss_mib() -> (f64, f64) {
    (0.0, 0.0)
}

pub(crate) fn log_phase(label: &str, timer: &mut std::time::Instant) {
    if !phase_timing_enabled() {
        return;
    }
    let ms = timer.elapsed().as_secs_f64() * 1000.0;
    let (cur_mib, max_mib) = current_and_max_rss_mib();
    eprintln!("[NGRS_PHASE] {label:<42} {ms:>8.2} ms | cur_rss={cur_mib:>7.1} MiB | max_rss={max_mib:>7.1} MiB");
    *timer = std::time::Instant::now();
}

// ============================================================================
// NgCompiler Orchestrator
// ============================================================================

/// Main Angular Ivy (`ngtsc`) compiler orchestrator!
///
/// Mirrors `NgCompiler` in `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`.
pub struct NgCompiler {
    program: &'static Program,
    abs_path_to_sf: FxHashMap<AbsoluteFsPath, P<SourceFile>>,
    options: NgCompilerOptions,
    is_core: bool,
    pipeline: Option<CompilationPipeline>,
    incremental: Box<IncrementalCompilation<ClassRecord, FileTypeCheckingData>>,
    adapter: Box<dyn NgCompilerAdapter>,
    ts_diagnostics_cache: FxHashMap<String, Vec<NgDiagnostic>>,
    ng_file_diagnostics_cache: FxHashMap<String, Vec<NgDiagnostic>>,
    global_ts_diagnostics_cached: Option<Vec<NgDiagnostic>>,
    trait_owner_token: Arc<std::sync::atomic::AtomicU64>,
    one_shot_mode: bool,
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

        let mut abs_path_to_sf = FxHashMap::with_capacity_and_hasher(
            program.get_source_files().len(),
            rustc_hash::FxBuildHasher,
        );
        for &sf in program.get_source_files() {
            abs_path_to_sf.insert(source_file_to_abs_path(&sf), sf);
        }

        Self {
            program,
            abs_path_to_sf,
            options,
            is_core,
            pipeline: None,
            incremental,
            adapter,
            ts_diagnostics_cache: FxHashMap::default(),
            ng_file_diagnostics_cache: FxHashMap::default(),
            global_ts_diagnostics_cached: None,
            trait_owner_token: Arc::new(std::sync::atomic::AtomicU64::new(
                crate::transform::api::current_trait_thread_token(),
            )),
            one_shot_mode: false,
        }
    }

    /// Enables fast one-shot CLI compilation mode: skips deep-cloning incremental analysis/TCB/shim
    /// snapshots and skips retaining all emitted `.js`/`.d.ts` strings in memory after disk write.
    pub fn set_one_shot_mode(&mut self, enabled: bool) {
        self.one_shot_mode = enabled;
        if let Some(ref mut pipe) = self.pipeline {
            pipe.layer5
                .template_type_checker
                .set_retain_incremental_state(!enabled);
        }
    }

    /// Transfers exclusive thread ownership of this [`NgCompiler`] (and all [`TraitData`] created
    /// within its compilation scope) to the calling OS thread.
    ///
    /// # Safety
    /// The caller must hold exclusive `&mut self` ownership and ensure no cloned [`IncrementalState`]
    /// from this compiler is concurrently accessed or dropped on another thread while active.
    pub unsafe fn adopt_current_thread(&mut self) {
        self.trait_owner_token.store(
            crate::transform::api::current_trait_thread_token(),
            std::sync::atomic::Ordering::Release,
        );
        if let Some(ref pipe) = self.pipeline {
            unsafe {
                pipe.l4().trait_compiler.adopt_current_thread();
            }
        }
        self.incremental.for_each_analysis_record(|rec| {
            for tr in &rec.traits {
                unsafe {
                    tr.adopt_current_thread();
                }
            }
        });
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

    /// Returns the latest TypeScript `Program` including any template type-checking shims/inlines
    /// (`NgCompiler.getCurrentProgram()` in `@angular/compiler-cli/src/ngtsc/core/src/compiler.ts`).
    #[inline]
    pub fn get_current_program(&self) -> &'static Program {
        self.pipeline
            .as_ref()
            .map_or(self.program, |p| p.layer5.template_type_checker.get_type_check_program())
    }

    /// Frees any derived template type-checking `Program`s (and their `CheckerPool` arena regions)
    /// and clears transient `.d.ts` / `TypeCheckScope` memoization caches once diagnostics and
    /// `.d.ts` emission have completed.
    pub fn release_type_check_program(&mut self, clear_overlays: bool) {
        if let Some(pipeline) = &mut self.pipeline {
            pipeline
                .layer5
                .template_type_checker
                .release_type_check_program(clear_overlays);
            unsafe {
                let l1 = &*pipeline.layer1;
                let l3b = &*pipeline.layer3b;
                l1.dts_meta_reader.clear_cache();
                l3b.standalone_scope_reader.clear_cache();
                l3b.type_check_scope_registry.clear_caches();
            }
        }
        if clear_overlays {
            self.incremental
                .record_type_check_shim_texts(IndexMap::new());
        }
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
        let _owner_guard = crate::transform::api::TraitOwnerScopeGuard::enter(Arc::clone(
            &self.trait_owner_token,
        ));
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

        let mut affected_ts_files = IndexSet::new();
        if let Some(pipeline) = &mut self.pipeline {
            for clazz in classes_to_update {
                if let Some(sf) = get_source_file_of_node(clazz) {
                    self.ng_file_diagnostics_cache.remove(sf.file_name());
                    affected_ts_files.insert(source_file_to_abs_path(&sf));
                }
                pipeline.l4_mut().trait_compiler.update_resources(clazz);
                if let Some(cls_decl) = ClassDeclaration::try_from_node(clazz) {
                    pipeline
                        .layer5
                        .template_type_checker
                        .invalidate_class(&cls_decl);
                }
            }
        }

        if !affected_ts_files.is_empty() {
            self.incremental
                .record_resource_only_invalidation(&affected_ts_files);
        }
    }

    /// Extracts cached per-file TypeScript and Angular template diagnostics so an incremental
    /// successor [`NgCompiler`] can reuse diagnostics for transitively unaffected files.
    pub fn take_diagnostic_caches(
        &mut self,
    ) -> (
        FxHashMap<String, Vec<NgDiagnostic>>,
        FxHashMap<String, Vec<NgDiagnostic>>,
    ) {
        (
            std::mem::take(&mut self.ts_diagnostics_cache),
            std::mem::take(&mut self.ng_file_diagnostics_cache),
        )
    }

    /// Seeds per-file TypeScript and Angular diagnostic caches for files that are neither
    /// physically/logically changed, nor transitively importing any changed/deleted `.ts` file,
    /// nor semantically invalidated for Angular template type-checking.
    pub fn seed_incremental_diagnostic_caches(
        &mut self,
        old_program: &Program,
        mut prev_ts_cache: FxHashMap<String, Vec<NgDiagnostic>>,
        mut prev_ng_cache: FxHashMap<String, Vec<NgDiagnostic>>,
    ) {
        if prev_ts_cache.is_empty() && prev_ng_cache.is_empty() {
            return;
        }
        self.ensure_analyzed();
        if self.incremental.is_fresh() {
            return;
        }

        let (phys_changed, deleted) = self.incremental.physically_changed_and_deleted_ts_files();
        let logically_changed = self.incremental.logically_changed_ts_files();
        let needs_tc = self.incremental.semantic_needs_type_check_emit();
        let needs_emit = self.incremental.semantic_needs_emit();

        // Conservatively bail out if any changed or deleted file contains ambient `declare global`
        // or `declare module` augmentations that could affect non-importing files globally.
        let has_ambient_augmentation = |text: &str| {
            text.contains("declare global") || text.contains("declare module")
        };
        for p in phys_changed.iter().chain(deleted.iter()) {
            if let Some(old_sf) = old_program.get_source_file(p.as_str())
                && has_ambient_augmentation(old_sf.text())
            {
                return;
            }
            if let Some(new_sf) = self.program.get_source_file(p.as_str())
                && has_ambient_augmentation(new_sf.text())
            {
                return;
            }
        }

        // Build reverse module import adjacency (`target_abs -> importers`) across `self.program`
        // plus only the changed/deleted files from `old_program`, using a pre-indexed
        // `file_name -> AbsoluteFsPath` map to avoid thousands of repeated `to_path` allocations.
        let prog_sfs = self.program.get_source_files();
        let mut new_sf_abs_by_name: FxHashMap<&str, AbsoluteFsPath> = FxHashMap::default();
        let mut user_new_sfs: Vec<(P<SourceFile>, AbsoluteFsPath)> = Vec::new();
        for sf in prog_sfs {
            if sf.is_declaration_file()
                || is_dts_path(sf.file_name())
                || self.program.is_source_file_from_external_library(*sf)
                || self.program.is_source_file_default_library(sf.path())
                || sf.file_name().ends_with(".ngtypecheck.ts")
            {
                continue;
            }
            let abs = source_file_to_abs_path(sf);
            new_sf_abs_by_name.insert(sf.file_name(), abs.clone());
            user_new_sfs.push((*sf, abs));
        }

        let mut reverse_imports: FxHashMap<AbsoluteFsPath, Vec<AbsoluteFsPath>> =
            FxHashMap::default();
        for (sf, importer_abs) in &user_new_sfs {
            for &spec in sf.imports() {
                if let Some(resolved) =
                    self.program.get_resolved_module_from_module_specifier(*sf, spec)
                    && resolved.is_resolved()
                    && let Some(target_abs) = new_sf_abs_by_name.get(resolved.resolved_file_name)
                {
                    reverse_imports
                        .entry(target_abs.clone())
                        .or_default()
                        .push(importer_abs.clone());
                }
            }
        }
        for p in phys_changed.iter().chain(deleted.iter()) {
            if let Some(old_sf) = old_program.get_source_file(p.as_str())
                && !old_sf.is_declaration_file()
            {
                let importer_abs = source_file_to_abs_path(&old_sf);
                for &spec in old_sf.imports() {
                    if let Some(resolved) =
                        old_program.get_resolved_module_from_module_specifier(old_sf, spec)
                        && resolved.is_resolved()
                    {
                        let target_abs = new_sf_abs_by_name
                            .get(resolved.resolved_file_name)
                            .cloned()
                            .or_else(|| {
                                old_program
                                    .get_source_file(resolved.resolved_file_name)
                                    .filter(|tsf| !tsf.is_declaration_file())
                                    .map(|tsf| source_file_to_abs_path(&tsf))
                            });
                        if let Some(target_abs) = target_abs {
                            reverse_imports
                                .entry(target_abs)
                                .or_default()
                                .push(importer_abs.clone());
                        }
                    }
                }
            }
        }

        let mut transitively_affected_ts: FxHashSet<AbsoluteFsPath> = FxHashSet::default();
        let mut queue: std::collections::VecDeque<AbsoluteFsPath> =
            std::collections::VecDeque::new();
        for seed in phys_changed
            .into_iter()
            .chain(deleted)
            .chain(logically_changed)
        {
            if transitively_affected_ts.insert(seed.clone()) {
                queue.push_back(seed);
            }
        }
        while let Some(cur) = queue.pop_front() {
            if let Some(importers) = reverse_imports.get(&cur) {
                for imp in importers {
                    if transitively_affected_ts.insert(imp.clone()) {
                        queue.push_back(imp.clone());
                    }
                }
            }
        }

        for sf in self.diagnostic_source_files() {
            let sf_abs = source_file_to_abs_path(&sf);
            if transitively_affected_ts.contains(&sf_abs) {
                continue;
            }
            let key = sf.file_name();
            if let Some(cached_ts) = prev_ts_cache.remove(key) {
                self.ts_diagnostics_cache.insert(key.to_owned(), cached_ts);
            }
            if !needs_tc.contains(&sf_abs)
                && !needs_emit.contains(&sf_abs)
                && IncrementalBuild::<ClassRecord, FileTypeCheckingData>::prior_type_checking_results_for(
                    &*self.incremental,
                    sf,
                )
                .is_some()
                && let Some(cached_ng) = prev_ng_cache.remove(key)
            {
                self.ng_file_diagnostics_cache
                    .insert(key.to_owned(), cached_ng);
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
                self.one_shot_mode,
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
        let _owner_guard = crate::transform::api::TraitOwnerScopeGuard::enter(Arc::clone(
            &self.trait_owner_token,
        ));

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
        let adapter_ptr: *const dyn NgCompilerAdapter = &raw const *self.adapter;
        let can_preprocess_resources = self.adapter.resource_loader().can_preprocess();
        let one_shot_mode = self.one_shot_mode;
        let effective_mode_for_analysis = self.effective_compilation_mode();
        let options_for_analysis = self.options.clone();
        let root_dirs_for_analysis = self.adapter.root_dirs().to_vec();
        let case_sensitive_for_analysis = self.adapter.use_case_sensitive_file_names();

        let pipeline = self.ensure_pipeline();
        if pipeline.analyzed {
            return;
        }

        let _ = NOOP_PERF_RECORDER.phase(PerfPhase::Analysis);

        let is_parallel_analysis = !program.single_threaded() && project_files.len() > 1;
        let mut sub_t = std::time::Instant::now();

        if is_parallel_analysis {
            program.bind_source_files();
            let adapter_ref: &dyn NgCompilerAdapter = unsafe { &*adapter_ptr };
            let l1 = unsafe { &*pipeline.layer1 };
            let l2 = unsafe { &*pipeline.layer2 };
            let incremental_ref = unsafe { &*incremental_ptr };

            if let Some(par_reflector) = l1.reflector.as_parallel_host() {
                let make_ref_emitter = || -> ReferenceEmitter<'_> {
                    build_parallel_ref_emitter(
                        program,
                        &par_reflector,
                        &options_for_analysis,
                        effective_mode_for_analysis,
                        &root_dirs_for_analysis,
                        case_sensitive_for_analysis,
                    )
                };
                let par_ctx = crate::transform::api::ParallelAnalysisContext {
                    reflector: &par_reflector,
                    make_ref_emitter: &make_ref_emitter,
                    dep_tracker: (!one_shot_mode).then_some(&incremental_ref.dep_graph),
                    par_resource_loader: adapter_ref.parallel_resource_loader(),
                    can_full_preanalyze: !can_preprocess_resources
                        && l2.can_build_parallel_ref_emitter
                        && effective_mode_for_analysis != CompilationMode::Local,
                };
                pipeline
                    .l4()
                    .trait_compiler
                    .preanalyze_components_parallel(
                        &project_files,
                        &|reqs| {
                            adapter_ref.preload_resources_parallel(reqs);
                        },
                        Some(&par_ctx),
                    );
            } else {
                pipeline
                    .l4()
                    .trait_compiler
                    .preparse_component_templates_parallel(&project_files, &|reqs| {
                        adapter_ref.preload_resources_parallel(reqs);
                    });
            }
            log_phase("  03a_preparse_and_preload_parallel", &mut sub_t);
        }
        // 1. Analyze all non-.d.ts project files (`detect` -> `analyze` -> `symbol` -> `register`)
        for &sf in &project_files {
            if can_preprocess_resources {
                pipeline.l4_mut().trait_compiler.analyze_async(sf);
            } else {
                pipeline.l4_mut().trait_compiler.analyze_sync(sf);
            }
        }
        log_phase("  03b_analyze_all_files", &mut sub_t);

        // 1b. Register every analyzed primary SemanticSymbol into `SemanticDepGraphUpdater`
        //     BEFORE `resolve()` runs, so `get_semantic_reference` during `resolve()` links to
        //     local `DirectiveSymbol` / `ComponentSymbol` / `PipeSymbol` / `NgModuleSymbol`
        //     instances instead of falling back to `OpaqueSymbol`, and `finalize()` diffs every
        //     symbol against `prior_graph`!
        if !one_shot_mode {
            let l1 = unsafe { &*pipeline.layer1 };
            let mut updater = l1.semantic_dep_graph_updater.borrow_mut();
            for class_rec in pipeline.l4().trait_compiler.class_records().values() {
                for trait_rec in &class_rec.traits {
                    if let Some(ref sym) = trait_rec.symbol {
                        updater.register_symbol(sym.clone());
                    }
                }
            }
        }

        // 2. Whole-program resolution (`resolve` on all analyzed records)
        let mut res_t = std::time::Instant::now();
        if !program.single_threaded() {
            let l1 = unsafe { &*pipeline.layer1 };
            let l2 = unsafe { &*pipeline.layer2 };
            let l3a = unsafe { &*pipeline.layer3a };
            let l3b = unsafe { &*pipeline.layer3b };
            if let (Some(par_reflector), false) = (
                l1.reflector.as_parallel_host(),
                l3b.standalone_dts_scope_resolver.has_aliasing_host(),
            ) {
                let par_ref_for_emit = par_reflector.clone();
                let make_res_ref_emitter = || -> ReferenceEmitter<'_> {
                    build_parallel_ref_emitter(
                        program,
                        &par_ref_for_emit,
                        &options_for_analysis,
                        effective_mode_for_analysis,
                        &root_dirs_for_analysis,
                        case_sensitive_for_analysis,
                    )
                };
                let par_dts_reader = l1.dts_meta_reader.with_shared_cache(par_reflector);
                let par_meta_reader = ParallelCompoundMetadataReader {
                    local: l1.local_meta_registry.as_ref(),
                    program,
                    dts: &par_dts_reader,
                };
                let frozen_local_modules = l3a.scope_registry.snapshot_for_parallel();
                if let Some(par_dts_scope) = l3b
                    .standalone_dts_scope_resolver
                    .with_shared_cache(&par_dts_reader)
                {
                    let par_standalone = l3b.standalone_scope_reader.with_shared_cache(
                        par_meta_reader,
                        &frozen_local_modules,
                        par_dts_scope,
                    );
                    let par_scope_reader = ParallelCompoundScopeReader {
                        standalone: &par_standalone,
                        local_modules: &frozen_local_modules,
                    };
                    let fuse_tc_prebind = effective_mode_for_analysis != CompilationMode::Local
                        && !options_for_analysis.ts_options.no_check.is_true();
                    let par_tc_scope_reg = fuse_tc_prebind.then(|| {
                        let par_meta_for_tc = ParallelCompoundMetadataReader {
                            local: l1.local_meta_registry.as_ref(),
                            program,
                            dts: &par_dts_reader,
                        };
                        l3b.type_check_scope_registry
                            .with_shared_cache(&par_scope_reader, par_meta_for_tc)
                    });
                    pipeline
                        .l4_mut()
                        .trait_compiler
                        .resolve_with_parallel_scope(
                            true,
                            Some(&par_scope_reader),
                            par_tc_scope_reg
                                .as_ref()
                                .map(|r| r as &(dyn crate::scope::TypeCheckScopeLookup + Sync)),
                            if l2.can_build_parallel_ref_emitter {
                                Some(&make_res_ref_emitter)
                            } else {
                                None
                            },
                        );
                } else {
                    pipeline
                        .l4_mut()
                        .trait_compiler
                        .resolve_with_parallelism(true);
                }
            } else {
                pipeline
                    .l4_mut()
                    .trait_compiler
                    .resolve_with_parallelism(true);
            }
        } else {
            pipeline
                .l4_mut()
                .trait_compiler
                .resolve_with_parallelism(false);
        }
        log_phase("  03c_trait_compiler_resolve", &mut res_t);

        // 3. Populate `SimpleTemplateUsageTracker` from resolved `ComponentSymbol`s so
        //    `SourceFileValidator` (`UnusedStandaloneImportsRule`) knows every directive and pipe
        //    matched in each component's template! Skip poisoned components (whose analysis or
        //    resolution reported errors), matching `TemplateTypeCheckerImpl.getUsedDirectives`
        //    returning `null` when a component's scope is poisoned.
        {
            let l1 = unsafe { &*pipeline.layer1 };
            let l2 = unsafe { &*pipeline.layer2 };
            let l3b = unsafe { &*pipeline.layer3b };
            let meta_reader = l1.meta_reader.as_ref();
            for class_rec in pipeline.l4().trait_compiler.class_records().values() {
                let has_class_errors = class_rec.meta_diagnostics.as_ref().is_some_and(|ds| {
                    ds.iter()
                        .any(|d| d.category == crate::diagnostics::NgDiagnosticCategory::Error)
                });
                if has_class_errors {
                    continue;
                }
                let clean_standalone = !class_rec.traits.is_empty()
                    && class_rec.traits.iter().all(|tr| {
                        tr.is_standalone
                            && tr.analysis_diagnostics.is_none()
                            && tr.resolve_diagnostics.is_none()
                            && tr.resolution.is_some()
                    });
                let scope_poisoned = !clean_standalone
                    && l3b
                        .scope_reader
                        .get_scope_for_component(&class_rec.node)
                        .is_some_and(|s| s.is_poisoned());
                if scope_poisoned {
                    continue;
                }
                for trait_rec in &class_rec.traits {
                    let has_trait_errors = trait_rec
                        .analysis_diagnostics
                        .as_ref()
                        .is_some_and(|ds| {
                            ds.iter().any(|d| {
                                d.category == crate::diagnostics::NgDiagnosticCategory::Error
                            })
                        })
                        || trait_rec.resolve_diagnostics.as_ref().is_some_and(|ds| {
                            ds.iter().any(|d| {
                                d.category == crate::diagnostics::NgDiagnosticCategory::Error
                            })
                        });
                    if has_trait_errors {
                        continue;
                    }
                    if let Some(res_data) = trait_rec
                        .resolution
                        .as_ref()
                        .and_then(|r| r.downcast_ref::<crate::annotations::ComponentResolutionData>())
                    {
                        l2.usage_tracker.record_component_usage_decls(
                            class_rec.node.clone(),
                            res_data.used_directive_decls.clone(),
                            res_data.used_pipe_names.clone(),
                        );
                        continue;
                    }
                    let Some(sym_ref) = &trait_rec.symbol else {
                        continue;
                    };
                    let Some(cmp_sym) = sym_ref.downcast_ref::<ComponentSymbol>() else {
                        continue;
                    };
                    let mut used_dir_decls = FxHashSet::default();
                    for sem_dir in cmp_sym.used_directives() {
                        used_dir_decls.insert(sem_dir.symbol.decl().clone());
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
                    l2.usage_tracker.record_component_usage_decls(
                        class_rec.node.clone(),
                        used_dir_decls,
                        used_pipe_names,
                    );
                }
            }
            if one_shot_mode {
                l3b.standalone_scope_reader.clear_cache();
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
        if !one_shot_mode {
            unsafe {
                let l1 = &*pipeline.layer1;
                let inc = &*incremental_ptr;
                let swapped_updater =
                    l1.semantic_dep_graph_updater
                        .replace(SemanticDepGraphUpdater::new(None));
                inc.with_semantic_dep_graph_updater(|target| {
                    *target = swapped_updater;
                });
                let mut reusable_records = pipeline.l4().trait_compiler.get_analyzed_records();
                reusable_records.retain(|_, records| {
                    !records.iter().any(|rec| {
                        rec.meta_diagnostics.as_ref().is_some_and(|ds| {
                            ds.iter().any(|d| {
                                d.category == crate::diagnostics::NgDiagnosticCategory::Error
                            })
                        }) || rec.traits.iter().any(|tr| {
                            tr.analysis_diagnostics.as_ref().is_some_and(|ds| {
                                ds.iter().any(|d| {
                                    d.category == crate::diagnostics::NgDiagnosticCategory::Error
                                })
                            })
                        })
                    })
                });
                inc.record_successful_analysis(&reusable_records);
            }
        } else {
            unsafe {
                let inc = &*incremental_ptr;
                inc.record_successful_analysis(&IndexMap::new());
            }
            pipeline
                .layer5
                .template_type_checker
                .set_retain_incremental_state(false);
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
        let _owner_guard = crate::transform::api::TraitOwnerScopeGuard::enter(Arc::clone(
            &self.trait_owner_token,
        ));
        let mut all = Vec::new();
        all.extend_from_slice(self.adapter.construction_diagnostics());
        if all
            .iter()
            .any(|d| d.category == crate::diagnostics::NgDiagnosticCategory::Error)
        {
            return deduplicate_diagnostics(all);
        }

        self.ensure_analyzed();

        let effective_mode = self.effective_compilation_mode();
        let checked_files = self.diagnostic_source_files();

        let run_extended =
            self.options.strict_templates || self.options.extended_diagnostics.is_some();
        let options_snapshot = self.options.clone();

        let mut precomputed_shim_diags: FxHashMap<
            AbsoluteFsPath,
            Vec<P<tsrs_ast::Diagnostic>>,
        > = FxHashMap::default();
        let mut fused_ng_diags: Option<Vec<(P<SourceFile>, Vec<NgDiagnostic>)>> = None;
        let uncached_ng_count = checked_files
            .iter()
            .filter(|sf| !self.ng_file_diagnostics_cache.contains_key(sf.file_name()))
            .count();
        let use_single_file_incremental =
            !self.ng_file_diagnostics_cache.is_empty() && uncached_ng_count <= 4;

        if effective_mode != CompilationMode::Local && use_single_file_incremental {
            all.extend(self.collect_global_ts_diagnostics());
        } else if effective_mode != CompilationMode::Local {
            let mut diag_t = std::time::Instant::now();
            let program = self.program;
            let options_ref = &self.options;
            let root_dirs = self.adapter.root_dirs().to_vec();
            let case_sensitive = self.adapter.use_case_sensitive_file_names();
            if let Some(pipeline) = &mut self.pipeline {
                let mut prebind_t = std::time::Instant::now();
                let l1 = unsafe { &*pipeline.layer1 };
                let l2 = unsafe { &*pipeline.layer2 };
                let l3a = unsafe { &*pipeline.layer3a };
                let l3b = unsafe { &*pipeline.layer3b };
                let par_reflector_opt = (!program.single_threaded())
                    .then(|| l1.reflector.as_parallel_host())
                    .flatten();

                if let Some(ref par_reflector) = par_reflector_opt {
                    let uncached = pipeline
                        .layer5
                        .template_type_checker
                        .uncached_type_check_files();
                    if uncached.len() > 4 {
                        if !l3b.standalone_dts_scope_resolver.has_aliasing_host() {
                            let par_dts_reader =
                                l1.dts_meta_reader.with_shared_cache(par_reflector.clone());
                            let par_meta_reader = ParallelCompoundMetadataReader {
                                local: l1.local_meta_registry.as_ref(),
                                program,
                                dts: &par_dts_reader,
                            };
                            let frozen_local_modules = l3a.scope_registry.snapshot_for_parallel();
                            if let Some(par_dts_scope) = l3b
                                .standalone_dts_scope_resolver
                                .with_shared_cache(&par_dts_reader)
                            {
                                let par_standalone = l3b.standalone_scope_reader.with_shared_cache(
                                    par_meta_reader,
                                    &frozen_local_modules,
                                    par_dts_scope,
                                );
                                let par_scope_reader = ParallelCompoundScopeReader {
                                    standalone: &par_standalone,
                                    local_modules: &frozen_local_modules,
                                };
                                let par_tc_scope_reg = l3b
                                    .type_check_scope_registry
                                    .with_shared_cache(&par_scope_reader, par_meta_reader);
                                pipeline
                                    .l4()
                                    .trait_compiler
                                    .prebind_typecheck_parallel_with_scope(
                                        &uncached,
                                        Some(&par_tc_scope_reg),
                                    );
                            } else {
                                pipeline
                                    .l4()
                                    .trait_compiler
                                    .prebind_typecheck_parallel(&uncached);
                            }
                        } else {
                            pipeline
                                .l4()
                                .trait_compiler
                                .prebind_typecheck_parallel(&uncached);
                        }
                    }
                }
                log_phase("    03d0_tcb_prebind_parallel", &mut prebind_t);

                if let (Some(par_reflector), true) =
                    (par_reflector_opt, l2.can_build_parallel_ref_emitter)
                {
                    let make_ref_emitter = || -> ReferenceEmitter<'_> {
                        build_parallel_ref_emitter(
                            program,
                            &par_reflector,
                            options_ref,
                            effective_mode,
                            &root_dirs,
                            case_sensitive,
                        )
                    };
                    let par_ctx = crate::transform::api::ParallelAnalysisContext {
                        reflector: &par_reflector,
                        make_ref_emitter: &make_ref_emitter,
                        dep_tracker: None,
                        par_resource_loader: None,
                        can_full_preanalyze: false,
                    };
                    let fast_exported_ts_ok = options_ref
                        .ts_options
                        .root_dirs
                        .as_ref()
                        .is_none_or(Vec::is_empty);
                    pipeline
                        .layer5
                        .template_type_checker
                        .generate_all_type_check_blocks_with_parallel(
                            Some(&par_ctx),
                            fast_exported_ts_ok,
                        );
                } else {
                    pipeline
                        .layer5
                        .template_type_checker
                        .generate_all_type_check_blocks();
                }
            }
            log_phase("  03d_generate_all_tcb_and_tc_prog", &mut diag_t);

            // Fast single-pass fused `03e + 03g` path for clean whole-program builds:
            // checks `tc_sf`, `.ngtypecheck.ts` shims, `TemplateSemanticsChecker`, and
            // `ExtendedTemplateChecker` back-to-back on the same warm `Checker` while running
            // `ParallelSourceFileValidator` concurrently across the remaining Rayon worker threads!
            let can_try_fused = !program.single_threaded()
                && checked_files.len() > 4
                && self.ts_diagnostics_cache.is_empty()
                && self.ng_file_diagnostics_cache.is_empty()
                && !self.options.ts_options.no_check.is_true()
                && !self.options.ts_options.no_lib.is_true()
                && !self.options.ts_options.no_resolve.is_true();

            if can_try_fused
                && let Some(pipeline) = &mut self.pipeline
            {
                let l1 = unsafe { &*pipeline.layer1 };
                let l2 = unsafe { &*pipeline.layer2 };
                let l3a = unsafe { &*pipeline.layer3a };
                let l3b = unsafe { &*pipeline.layer3b };
                let trait_compiler = unsafe { &(*pipeline.layer4).trait_compiler };
                if let (Some(par_reflector), false) = (
                    l1.reflector.as_parallel_host(),
                    l3b.standalone_dts_scope_resolver.has_aliasing_host(),
                ) {
                    let par_dts_reader =
                        l1.dts_meta_reader.with_shared_cache(par_reflector.clone());
                    let par_meta_reader = ParallelCompoundMetadataReader {
                        local: l1.local_meta_registry.as_ref(),
                        program,
                        dts: &par_dts_reader,
                    };
                    let frozen_local_modules = l3a.scope_registry.snapshot_for_parallel();
                    if let Some(par_dts_scope) = l3b
                        .standalone_dts_scope_resolver
                        .with_shared_cache(&par_dts_reader)
                    {
                        let par_standalone = l3b.standalone_scope_reader.with_shared_cache(
                            par_meta_reader,
                            &frozen_local_modules,
                            par_dts_scope,
                        );
                        let par_scope_reader = ParallelCompoundScopeReader {
                            standalone: &par_standalone,
                            local_modules: &frozen_local_modules,
                        };
                        let par_tc_scope_reg = l3b
                            .type_check_scope_registry
                            .with_shared_cache(&par_scope_reader, par_meta_reader);
                        let par_usage_tracker = l2.usage_tracker.with_shared_usage(par_meta_reader);
                        let import_tracker = &l1.import_tracker;
                        let tc_cfg_for_val = options_snapshot.to_type_checking_config();
                        let shared_validator = crate::validation::ParallelSourceFileValidator::new(
                            &par_reflector,
                            import_tracker,
                            &par_usage_tracker,
                            tc_cfg_for_val,
                        );
                        let run_validator = |sf: P<SourceFile>| -> Option<Vec<NgDiagnostic>> {
                            shared_validator.get_diagnostics_for_file(sf)
                        };

                        let mut ext_classes_by_sf: FxHashMap<
                            P<SourceFile>,
                            Vec<ClassDeclaration>,
                        > = FxHashMap::default();
                        if run_extended {
                            for &sf in &checked_files {
                                let mut classes = Vec::new();
                                let _ =
                                    trait_compiler.run_additional_checks(sf, |clazz, handler| {
                                        if handler.name() == "ComponentDecoratorHandler" {
                                            classes.push(clazz.clone());
                                        }
                                        None
                                    });
                                if !classes.is_empty() {
                                    ext_classes_by_sf.insert(sf, classes);
                                }
                            }
                        }
                        let get_ext_classes = |sf: P<SourceFile>| -> Vec<ClassDeclaration> {
                            ext_classes_by_sf.get(&sf).cloned().unwrap_or_default()
                        };

                        let ttc = &mut *pipeline.layer5.template_type_checker;
                        if let Some(fused) = ttc.collect_fused_whole_program_diagnostics_parallel(
                            program,
                            &checked_files,
                            &par_scope_reader,
                            &par_tc_scope_reg,
                            &run_validator,
                            run_extended.then_some((
                                &options_snapshot,
                                &get_ext_classes
                                    as &(dyn Fn(P<SourceFile>) -> Vec<ClassDeclaration> + Sync),
                            )),
                        ) {
                            let tc_prog = ttc.get_type_check_program();
                            let mut tc_to_orig: FxHashMap<P<SourceFile>, P<SourceFile>> =
                                FxHashMap::default();
                            let has_any_ts_diags =
                                fused.per_file_raw_ts.iter().any(|v| !v.is_empty());
                            if has_any_ts_diags || self.global_ts_diagnostics_cached.is_none() {
                                for &orig_sf in program.get_source_files() {
                                    if let Some(tc_sf) =
                                        tc_prog.get_source_file_by_path(orig_sf.path())
                                    {
                                        tc_to_orig.insert(tc_sf, orig_sf);
                                    }
                                }
                            }

                            if self.global_ts_diagnostics_cached.is_none() {
                                let ctx = Context::default();
                                let mut global_out = Vec::new();
                                for d in program.get_config_file_parsing_diagnostics() {
                                    let diag = NgDiagnostic::from_ts_diagnostic(d);
                                    if !diag.flatten_message().contains("target=ES5") {
                                        global_out.push(diag);
                                    }
                                }
                                for d in program.get_program_diagnostics() {
                                    let diag = NgDiagnostic::from_ts_diagnostic(d);
                                    if !diag.flatten_message().contains("target=ES5")
                                        && diag.code != 5011
                                    {
                                        global_out.push(diag);
                                    }
                                }
                                for d in tc_prog.get_global_diagnostics(&ctx) {
                                    let mut diag = NgDiagnostic::from_ts_diagnostic(d);
                                    remap_ng_diagnostic_files(&mut diag, &tc_to_orig);
                                    global_out.push(diag);
                                }
                                self.global_ts_diagnostics_cached = Some(global_out);
                            }

                            for (&orig_sf, raw_ts) in
                                checked_files.iter().zip(fused.per_file_raw_ts)
                            {
                                let mut diags = Vec::with_capacity(raw_ts.len());
                                for d in raw_ts {
                                    let mut ng_d = NgDiagnostic::from_ts_diagnostic(d);
                                    remap_ng_diagnostic_files(&mut ng_d, &tc_to_orig);
                                    diags.push(ng_d);
                                }
                                self.ts_diagnostics_cache
                                    .insert(orig_sf.file_name().to_owned(), diags);
                            }

                            let mut entries = Vec::with_capacity(checked_files.len());
                            for (&sf, mut ng_diags) in
                                checked_files.iter().zip(fused.per_file_ng)
                            {
                                for diag in &mut ng_diags {
                                    enrich_diagnostic_guide(diag);
                                }
                                entries.push((sf, ng_diags));
                            }
                            fused_ng_diags = Some(entries);
                        }
                    }
                }
            }

            if fused_ng_diags.is_some() {
                log_phase("  03e_populate_whole_prog_diags", &mut diag_t);
                all.extend(self.collect_global_ts_diagnostics());
                log_phase("  03f_collect_global_ts_diags", &mut diag_t);
            } else {
                precomputed_shim_diags = self.populate_whole_program_diagnostics(&checked_files);
                log_phase("  03e_populate_whole_prog_diags", &mut diag_t);
                all.extend(self.collect_global_ts_diagnostics());
                log_phase("  03f_collect_global_ts_diags", &mut diag_t);
            }
        }

        // Per-file TypeScript diagnostics (instant cache hit when populated above)
        for sf in &checked_files {
            all.extend(self.collect_ts_diagnostics_for_file(*sf));
        }

        // Angular TraitCompiler + PrivateExport + SourceFileValidator + TemplateTypeChecker + ExtendedTemplateChecker diagnostics
        let mut trait_diags = Vec::new();
        if let Some(pipeline) = &mut self.pipeline {
            for mut diag in pipeline.l4().trait_compiler.diagnostics() {
                enrich_diagnostic_guide(&mut diag);
                trait_diags.push(diag);
            }
            for mut diag in pipeline.private_export_diagnostics.clone() {
                enrich_diagnostic_guide(&mut diag);
                all.push(diag);
            }
            if effective_mode != CompilationMode::Local {
                if let Some(entries) = fused_ng_diags {
                    for (sf, per_file_ng) in entries {
                        if self.one_shot_mode {
                            all.extend(per_file_ng);
                        } else {
                            all.extend(per_file_ng.iter().cloned());
                            self.ng_file_diagnostics_cache
                                .insert(sf.file_name().to_owned(), per_file_ng);
                        }
                    }
                } else {
                    let mut uncached_sfs: Vec<P<SourceFile>> =
                        Vec::with_capacity(checked_files.len());
                    for sf in &checked_files {
                        if let Some(cached_ng) = self.ng_file_diagnostics_cache.get(sf.file_name())
                        {
                            all.extend(cached_ng.iter().cloned());
                        } else {
                            uncached_sfs.push(*sf);
                        }
                    }

                    let mut uncached_entries: Option<Vec<(P<SourceFile>, Vec<NgDiagnostic>)>> =
                        None;

                if !self.program.single_threaded() && uncached_sfs.len() > 4 {
                    let mut ext_t = std::time::Instant::now();
                    let l1 = unsafe { &*pipeline.layer1 };
                    let l2 = unsafe { &*pipeline.layer2 };
                    let l3a = unsafe { &*pipeline.layer3a };
                    let l3b = unsafe { &*pipeline.layer3b };
                    let trait_compiler = unsafe { &(*pipeline.layer4).trait_compiler };

                    if let (Some(par_reflector), false) = (
                        l1.reflector.as_parallel_host(),
                        l3b.standalone_dts_scope_resolver.has_aliasing_host(),
                    ) {
                        let par_dts_reader =
                            l1.dts_meta_reader.with_shared_cache(par_reflector.clone());
                        let par_meta_reader = ParallelCompoundMetadataReader {
                            local: l1.local_meta_registry.as_ref(),
                            program: self.program,
                            dts: &par_dts_reader,
                        };
                        let frozen_local_modules = l3a.scope_registry.snapshot_for_parallel();
                        if let Some(par_dts_scope) = l3b
                            .standalone_dts_scope_resolver
                            .with_shared_cache(&par_dts_reader)
                        {
                            let par_standalone = l3b.standalone_scope_reader.with_shared_cache(
                                par_meta_reader,
                                &frozen_local_modules,
                                par_dts_scope,
                            );
                            let par_scope_reader = ParallelCompoundScopeReader {
                                standalone: &par_standalone,
                                local_modules: &frozen_local_modules,
                            };
                            let par_tc_scope_reg = l3b
                                .type_check_scope_registry
                                .with_shared_cache(&par_scope_reader, par_meta_reader);

                            let par_usage_tracker =
                                l2.usage_tracker.with_shared_usage(par_meta_reader);
                            let import_tracker = &l1.import_tracker;
                            let tc_cfg_for_val = options_snapshot.to_type_checking_config();
                            let shared_validator =
                                crate::validation::ParallelSourceFileValidator::new(
                                    &par_reflector,
                                    import_tracker,
                                    &par_usage_tracker,
                                    tc_cfg_for_val,
                                );
                            let run_validator = |sf: P<SourceFile>| -> Option<Vec<NgDiagnostic>> {
                                shared_validator.get_diagnostics_for_file(sf)
                            };

                            let mut ext_classes_by_sf: FxHashMap<
                                P<SourceFile>,
                                Vec<ClassDeclaration>,
                            > = FxHashMap::default();
                            if run_extended {
                                for &sf in &uncached_sfs {
                                    let mut classes = Vec::new();
                                    let _ =
                                        trait_compiler.run_additional_checks(sf, |clazz, handler| {
                                            if handler.name() == "ComponentDecoratorHandler" {
                                                classes.push(clazz.clone());
                                            }
                                            None
                                        });
                                    if !classes.is_empty() {
                                        ext_classes_by_sf.insert(sf, classes);
                                    }
                                }
                            }
                            let get_ext_classes = |sf: P<SourceFile>| -> Vec<ClassDeclaration> {
                                ext_classes_by_sf.get(&sf).cloned().unwrap_or_default()
                            };

                            let ttc = &mut *pipeline.layer5.template_type_checker;
                            if let Some(par_results) = ttc
                                .collect_whole_program_ng_diagnostics_parallel(
                                    &uncached_sfs,
                                    &precomputed_shim_diags,
                                    &par_scope_reader,
                                    &par_tc_scope_reg,
                                    &run_validator,
                                    run_extended.then_some((
                                        &options_snapshot,
                                        &get_ext_classes
                                            as &(dyn Fn(P<SourceFile>) -> Vec<ClassDeclaration>
                                                  + Sync),
                                    )),
                                )
                            {
                                let mut entries = Vec::with_capacity(uncached_sfs.len());
                                for (sf, mut diags) in uncached_sfs.iter().copied().zip(par_results)
                                {
                                    for diag in &mut diags {
                                        enrich_diagnostic_guide(diag);
                                    }
                                    entries.push((sf, diags));
                                }
                                uncached_entries = Some(entries);
                                log_phase("  03g_extended_template_checker", &mut ext_t);
                            }
                        }
                    }
                }

                let uncached_entries = match uncached_entries {
                    Some(entries) => entries,
                    None => {
                        let mut entries = Vec::with_capacity(uncached_sfs.len());
                        for sf in uncached_sfs {
                            let mut per_file_ng = Vec::new();
                            if let Some(val_diags) = pipeline
                                .l4()
                                .source_file_validator
                                .get_diagnostics_for_file(sf)
                            {
                                for mut diag in val_diags {
                                    enrich_diagnostic_guide(&mut diag);
                                    per_file_ng.push(diag);
                                }
                            }

                            let ttc = &mut *pipeline.layer5.template_type_checker;
                            let optimize_for = if use_single_file_incremental {
                                OptimizeFor::SingleFile
                            } else {
                                OptimizeFor::WholeProgram
                            };
                            for tpl_diag in ttc.get_diagnostics_for_file_with_precomputed_shims(
                                sf,
                                optimize_for,
                                &precomputed_shim_diags,
                            ) {
                                let mut diag = tpl_diag.into_ng_diagnostic();
                                enrich_diagnostic_guide(&mut diag);
                                per_file_ng.push(diag);
                            }
                            entries.push((sf, per_file_ng));
                        }

                        if run_extended && !entries.is_empty() {
                            let mut ext_t = std::time::Instant::now();
                            let trait_compiler = unsafe { &(*pipeline.layer4).trait_compiler };
                            let ttc = &mut *pipeline.layer5.template_type_checker;
                            let mut ext_checker =
                                ExtendedTemplateCheckerImpl::new(ttc, &options_snapshot);
                            ErasedExtendedTemplateChecker::with(&mut ext_checker, |erased_ext| {
                                for (sf, per_file_ng) in &mut entries {
                                    let ext_diags = trait_compiler
                                        .run_additional_checks(*sf, |clazz, handler| {
                                            Some(
                                                handler
                                                    .extended_template_check_erased(clazz, erased_ext),
                                            )
                                        });
                                    for mut diag in ext_diags {
                                        enrich_diagnostic_guide(&mut diag);
                                        per_file_ng.push(diag);
                                    }
                                }
                            });
                            log_phase("  03g_extended_template_checker", &mut ext_t);
                        }
                        entries
                    }
                };

                    for (sf, per_file_ng) in uncached_entries {
                        if self.one_shot_mode {
                            all.extend(per_file_ng);
                        } else {
                            all.extend(per_file_ng.iter().cloned());
                            self.ng_file_diagnostics_cache
                                .insert(sf.file_name().to_owned(), per_file_ng);
                        }
                    }
                }
            }
        }

        if !self.one_shot_mode {
            self.sync_type_check_shims_to_incremental();
        } else if let Some(pipeline) = &mut self.pipeline {
            pipeline
                .layer5
                .template_type_checker
                .drop_transient_one_shot_data();
            unsafe {
                let l1 = &*pipeline.layer1;
                let l3b = &*pipeline.layer3b;
                l1.dts_meta_reader.clear_cache();
                l3b.standalone_scope_reader.clear_cache();
                l3b.type_check_scope_registry.clear_caches();
            }
            pipeline
                .l4_mut()
                .trait_compiler
                .drop_post_typecheck_one_shot_data();
            self.ng_file_diagnostics_cache = FxHashMap::default();
            self.ts_diagnostics_cache = FxHashMap::default();
        }
        let mut deduped = deduplicate_diagnostics(all);
        deduped.extend(trait_diags);
        deduped
    }

    fn sync_type_check_shims_to_incremental(&self) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        let tc_prog = pipeline.layer5.template_type_checker.get_type_check_program();
        let mut shims = IndexMap::new();
        for &sf in tc_prog.get_source_files() {
            if sf.file_name().ends_with(".ngtypecheck.ts") {
                shims.insert(source_file_to_abs_path(&sf), sf.text().to_owned());
            }
        }
        if !shims.is_empty() {
            self.incremental.record_type_check_shim_texts(shims);
        }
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

        let effective_mode = self.effective_compilation_mode();
        let mut file_diags = self.collect_ts_diagnostics_for_file(sf);
        let run_extended =
            self.options.strict_templates || self.options.extended_diagnostics.is_some();
        let options_snapshot = self.options.clone();

        let mut trait_diags = Vec::new();
        if let Some(pipeline) = &mut self.pipeline {
            for mut diag in pipeline.l4().trait_compiler.diagnostics() {
                if diag.file.as_ref().is_some_and(|f| f.file_name() == target_name) {
                    enrich_diagnostic_guide(&mut diag);
                    trait_diags.push(diag);
                }
            }
            for mut diag in pipeline.private_export_diagnostics.clone() {
                if diag.file.as_ref().is_some_and(|f| f.file_name() == target_name) {
                    enrich_diagnostic_guide(&mut diag);
                    file_diags.push(diag);
                }
            }
            if effective_mode != CompilationMode::Local {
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

        self.sync_type_check_shims_to_incremental();
        let mut deduped = deduplicate_diagnostics(file_diags);
        deduped.extend(trait_diags);
        deduped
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
        self.emit_with_custom_transformers(force_emit, emit_js, emit_dts, None)
    }

    /// Extended variant of [`Self::emit_with_options`] also supporting custom `beforeTs` and
    /// `afterTs` [`SourceFile`] transformers.
    pub fn emit_with_custom_transformers(
        &mut self,
        force_emit: bool,
        emit_js: bool,
        emit_dts: bool,
        custom_transformers: Option<&NgCustomTransformers>,
    ) -> NgEmitResult {
        let _owner_guard = crate::transform::api::TraitOwnerScopeGuard::enter(Arc::clone(
            &self.trait_owner_token,
        ));
        self.ensure_analyzed();

        if !emit_js && !emit_dts {
            return NgEmitResult {
                emitted_files: IndexMap::new(),
                diagnostics: Vec::new(),
                emit_skipped: true,
            };
        }

        let emittable_files = self.emittable_source_files();
        let files_to_emit: Vec<P<SourceFile>> = emittable_files
            .into_iter()
            .filter(|&sf| force_emit || !self.incremental.safe_to_skip_emit(sf))
            .collect();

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

        let is_parallel = !self.program.single_threaded();
        let mut emit_t = std::time::Instant::now();
        let prog_const_enum_names = if !emit_declaration_only {
            collect_program_const_enum_names(self.program)
        } else {
            FxHashSet::default()
        };
        let emit_chunk_size = files_to_emit.len().max(1);
        let mut dts_already_emitted = false;
        let flat_index_ts_path = self
            .adapter
            .entry_point()
            .zip(self.options.flat_module_out_file.as_deref())
            .map(|(ep, out)| crate::entry_point::resolve_flat_index_path(ep, out));

        for emit_chunk in files_to_emit.chunks(emit_chunk_size) {
            let can_fuse_parallel_js = is_parallel
                && !emit_declaration_only
                && emit_chunk.len() > 1
                && custom_transformers.is_none()
                && (!support_jit
                    || self
                        .pipeline
                        .as_ref()
                        .is_some_and(|p| p.l1().jit_declaration_registry.is_empty()));

            let stream_components_in_worker = can_fuse_parallel_js
                && !self.options.enable_hmr
                && self
                    .pipeline
                    .as_ref()
                    .is_some_and(|p| p.l4().trait_compiler.can_stream_components_in_emit());

            // Step 1A: Parallel precompilation of `@Component` 75-phase template IR + `ShadowCss`
            // (skipped when `stream_components_in_worker` is active).
            let mut precomputed_pools = if is_parallel
                && !stream_components_in_worker
                && !emit_declaration_only
                && emit_chunk.len() > 1
                && custom_transformers.is_none()
            {
                let pipeline = self.pipeline.as_ref().expect("pipeline initialized");
                pipeline
                    .l4()
                    .trait_compiler
                    .precompile_components_parallel(emit_chunk, is_closure)
            } else {
                FxHashMap::default()
            };
            log_phase("  04a_emit_precompile_parallel", &mut emit_t);

            let suppress_ivy_ts_maps =
                self.options.compilation_mode != crate::transform::CompilationMode::Partial;

            // Step 1B: Run `ivy_source_file_transformer` on every non-skipped emittable project `.ts` file!
            #[allow(clippy::items_after_statements)]
            struct PendingJsEmit {
                orig_sf: P<SourceFile>,
                transformed_sf: P<SourceFile>,
                emit_ctx: P<tsrs_printer::EmitContext>,
                raw_overrides: Vec<(String, String)>,
                recorded_comments:
                    Option<crate::translator::typescript_ast_factory::RecordedSyntheticComments>,
                external_sources:
                    crate::translator::typescript_ast_factory::RecordedExternalSources,
                js_out_path: String,
                _scratch_region: Option<tsrs_core::arena::Region>,
            }

            if can_fuse_parallel_js {
                use rayon::prelude::*;

                #[allow(clippy::items_after_statements)]
                enum FusedJsSlot {
                    Printed {
                        orig_sf: P<SourceFile>,
                        js_out_path: String,
                        js_text: Option<String>,
                        map_text: Option<String>,
                        already_written: bool,
                    },
                    NeedsChecker(PendingJsEmit),
                }

                let can_write_in_worker = self.adapter.supports_parallel_prepared_writes();
                if can_write_in_worker {
                    // Pre-create output directories using at most 1 representative `.ts` file per
                    // unique source directory (`~102` dirs for 1,005 files instead of 1,005 calls)
                    // so worker threads never hit `ENOENT` during parallel JS/`.d.ts` writes!
                    let mut seen_src_dirs: FxHashSet<&str> = FxHashSet::default();
                    let mut rep_paths: Vec<String> = Vec::new();
                    let has_decl_dir = emit_dts && !ts_options.declaration_dir.is_empty();
                    for sf in emit_chunk {
                        let fname = sf.file_name();
                        let src_dir = fname.rfind('/').map_or("", |idx| &fname[..idx]);
                        if seen_src_dirs.insert(src_dir) {
                            let out_paths = outputpaths::get_output_paths_for(
                                *sf,
                                &ts_options,
                                self.program,
                                ForceEmitPaths {
                                    dts: has_decl_dir,
                                    js: true,
                                    declaration_map: false,
                                },
                            );
                            if !out_paths.js_file_path().is_empty() {
                                rep_paths.push(out_paths.js_file_path().to_owned());
                            }
                            if has_decl_dir && !out_paths.declaration_file_path().is_empty() {
                                rep_paths.push(out_paths.declaration_file_path().to_owned());
                            }
                        }
                    }
                    if !rep_paths.is_empty() {
                        let rep_refs: Vec<&str> = rep_paths.iter().map(String::as_str).collect();
                        let _ = self.adapter.prepare_output_dirs(&rep_refs);
                    }
                }
                let retain_files = !self.one_shot_mode;
                let fused_adapter_ref: Option<&(dyn NgCompilerAdapter + Sync)> =
                    can_write_in_worker.then(|| unsafe {
                        std::mem::transmute::<
                            &dyn NgCompilerAdapter,
                            &(dyn NgCompilerAdapter + Sync),
                        >(&*self.adapter)
                    });

                let legacy_i18n = self.options.enable_i18n_legacy_message_id_format;
                let const_enum_names = &prog_const_enum_names;
                let program = self.program;
                let alias_exports = self
                    .pipeline
                    .as_ref()
                    .expect("pipeline initialized")
                    .l4()
                    .trait_compiler
                    .export_statements()
                    .clone();
                let concurrent_flat_id = self.options.flat_module_id.clone();
                let concurrent_flat_ts = flat_index_ts_path.as_ref();

                // Prepare `.d.ts` targets upfront so `tc_prog.emit(EmitOnlyDts)` can start immediately
                // in the background while the main thread runs `04b1_prepare_ivy_transforms`!
                let mut concurrent_tc_to_orig_dts: FxHashMap<P<SourceFile>, P<SourceFile>> =
                    FxHashMap::with_capacity_and_hasher(
                        files_to_emit.len(),
                        rustc_hash::FxBuildHasher,
                    );
                let concurrent_warm_dts: Option<(&'static Program, Vec<P<SourceFile>>)> =
                    if emit_dts
                        && self.one_shot_mode
                        && can_write_in_worker
                        && emit_chunk.len() == files_to_emit.len()
                    {
                        self.pipeline.as_ref().and_then(|pipe| {
                            if pipe.l2().alias_exports_in_dts {
                                return None;
                            }
                            let ttc = &*pipe.layer5.template_type_checker;
                            let tc_prog = ttc.get_type_check_program();
                            if std::ptr::eq(tc_prog, self.program)
                                || ttc.has_any_inline_type_check_blocks()
                                || self.options.ts_options.no_lib.is_true()
                                || self.options.ts_options.no_resolve.is_true()
                            {
                                return None;
                            }
                            let mut mapped = Vec::with_capacity(files_to_emit.len());
                            for &orig_sf in &files_to_emit {
                                let tc_sf = tc_prog.get_source_file_by_path(orig_sf.path())?;
                                let tc_t = tc_sf.text();
                                let orig_t = orig_sf.text();
                                if tc_t.len() != orig_t.len()
                                    || (!std::ptr::eq(tc_t.as_ptr(), orig_t.as_ptr())
                                        && tc_t != orig_t)
                                {
                                    return None;
                                }
                                concurrent_tc_to_orig_dts.insert(tc_sf, orig_sf);
                                mapped.push(tc_sf);
                            }
                            // Traverse `.d.ts` targets in reverse directory order from JS chunks
                            // so `.d.ts` writers and JS writers never collide on the same APFS
                            // directory vnode lock simultaneously!
                            mapped.reverse();
                            Some((tc_prog, mapped))
                        })
                    } else {
                        None
                    };

                let mut prepared_jobs: Vec<
                    Option<(P<SourceFile>, crate::transform::transform::PreparedIvyTransform)>,
                > = Vec::with_capacity(emit_chunk.len());

                for &sf in emit_chunk {
                    let precomputed_constant_pool = precomputed_pools.remove(&sf);
                    let prepared = {
                        let pipeline = self.pipeline.as_mut().expect("pipeline initialized");
                        let l1 = unsafe { &*pipeline.layer1 };
                        let extra_imports_borrow = l1
                            .local_extra_imports_tracker
                            .as_ref()
                            .map(|rc| rc.borrow());
                        crate::transform::transform::prepare_ivy_source_file_transform(
                            sf,
                            &mut pipeline.l4_mut().trait_compiler,
                            &l1.reflector,
                            precomputed_constant_pool,
                            extra_imports_borrow.as_deref(),
                            is_core,
                            is_closure,
                            target,
                        )
                    };
                    prepared_jobs.push(Some((sf, prepared)));
                }

                let concurrent_dts_map = concurrent_warm_dts.as_ref().and_then(|_| {
                    self.pipeline.as_ref().map(|pipeline| {
                        crate::transform::declaration::extract_parallel_dts_fields_map(
                            &pipeline.l1().dts_transforms,
                        )
                    })
                });
                if self.one_shot_mode
                    && (!emit_dts || concurrent_dts_map.is_some())
                    && let Some(pipeline) = &mut self.pipeline
                {
                    pipeline
                        .l4_mut()
                        .trait_compiler
                        .clear_one_shot_records_after_prepare();
                }

                let concurrent_captured_dts: Mutex<
                    Vec<(String, String, Option<P<SourceFile>>)>,
                > = Mutex::new(Vec::new());
                let concurrent_tc_map_ref = &concurrent_tc_to_orig_dts;
                let concurrent_dts_map_ref = concurrent_dts_map.as_ref();
                let concurrent_flat_id_ref = concurrent_flat_id.as_deref();

                log_phase("  04b1_prepare_ivy_transforms", &mut emit_t);

                let js_chunk_size = prepared_jobs.len().div_ceil(8).max(1);
                let run_js_jobs = || -> Vec<FusedJsSlot> {
                    prepared_jobs
                        .par_chunks_mut(js_chunk_size)
                        .flat_map_iter(|chunk| {
                            tsrs_ast::use_id_blocks();
                            chunk.iter_mut().filter_map(|job_slot| {
                                let (orig_sf, mut prepared) = job_slot.take()?;
                                let js_out_path =
                                    compute_js_output_path(orig_sf, &ts_options, program);
                                let scratch_region =
                                    tsrs_core::arena::Region::new_scratch(32 << 10);
                                let scratch_guard = scratch_region.enter_scratch();
                                prepared.materialize_streaming_components();
                                let _ = crate::translator::typescript_ast_factory::take_raw_template_overrides();
                                crate::translator::typescript_ast_factory::clear_recorded_synthetic_comments();
                                crate::transform::transform::clear_tracked_synthetic_comments();

                                {
                                    let _emit_ctx_guard =
                                        crate::translator::ScopedTranslatorEmitContextGuard::enter();

                                    if alias_exports.is_empty() && !is_closure {
                                        if let Some(mut js_text) =
                                            crate::transform::fast_js_emit::try_emit_es2022_from_orig_sf_spans(
                                                &prepared,
                                                ts_options,
                                                const_enum_names,
                                            )
                                        {
                                            if !legacy_i18n && js_text.contains('\u{241F}') {
                                                js_text = strip_spurious_legacy_i18n_ids(&js_text);
                                            }
                                            if let Some(ad) = fused_adapter_ref {
                                                if ad.write_file_prepared(&js_out_path, &js_text).is_err()
                                                {
                                                    let _ = ad.prepare_output_dirs(&[&js_out_path]);
                                                    let _ =
                                                        ad.write_file_prepared(&js_out_path, &js_text);
                                                }
                                                return Some(FusedJsSlot::Printed {
                                                    orig_sf,
                                                    js_out_path,
                                                    js_text: retain_files.then_some(js_text),
                                                    map_text: None,
                                                    already_written: true,
                                                });
                                            }
                                            return Some(FusedJsSlot::Printed {
                                                orig_sf,
                                                js_out_path,
                                                js_text: Some(js_text),
                                                map_text: None,
                                                already_written: false,
                                            });
                                        }
                                    }

                                    let emit_ctx = tsrs_printer::new_emit_context();

                                    if alias_exports.is_empty()
                                        && !is_closure
                                        && prepared.can_defer_ivy_splice_after_type_erase(const_enum_names)
                                    {
                                        let stripped_user_sf =
                                            prepared.strip_decorators_and_signals_only(emit_ctx);
                                        if let Some(plan) = can_lower_sf_syntactically(
                                            stripped_user_sf,
                                            &ts_options,
                                            const_enum_names,
                                        ) && plan.fast_es2022_esm
                                        {
                                            let pre_comments =
                                                crate::translator::typescript_ast_factory::take_recorded_synthetic_comments();
                                            let lowered_user_sf = lower_user_sf_fast_es2022(
                                                program,
                                                stripped_user_sf,
                                                ts_options,
                                                emit_ctx,
                                                plan.needs_es_tx,
                                                Some(&pre_comments),
                                            );
                                            crate::translator::typescript_ast_factory::clear_recorded_synthetic_comments();
                                            crate::transform::transform::clear_tracked_synthetic_comments();

                                            if let Some(mut js_text) =
                                                crate::transform::fast_js_emit::try_emit_fast_es2022_ivy_js_direct(
                                                    &prepared,
                                                    lowered_user_sf,
                                                    ts_options,
                                                    emit_ctx,
                                                    |sf, ctx, known| {
                                                        elide_unused_imports_syntactic_with_known_ivy_idents(
                                                            sf,
                                                            ctx,
                                                            Some(known),
                                                        )
                                                    },
                                                )
                                            {
                                                if !legacy_i18n && js_text.contains('\u{241F}') {
                                                    js_text = strip_spurious_legacy_i18n_ids(&js_text);
                                                }
                                                if let Some(ad) = fused_adapter_ref {
                                                    if ad
                                                        .write_file_prepared(&js_out_path, &js_text)
                                                        .is_err()
                                                    {
                                                        let _ = ad.prepare_output_dirs(&[&js_out_path]);
                                                        let _ = ad
                                                            .write_file_prepared(&js_out_path, &js_text);
                                                    }
                                                    return Some(FusedJsSlot::Printed {
                                                        orig_sf,
                                                        js_out_path,
                                                        js_text: retain_files.then_some(js_text),
                                                        map_text: None,
                                                        already_written: true,
                                                    });
                                                }
                                                return Some(FusedJsSlot::Printed {
                                                    orig_sf,
                                                    js_out_path,
                                                    js_text: Some(js_text),
                                                    map_text: None,
                                                    already_written: false,
                                                });
                                            }

                                            let (mut js_sf, used_default_imports, wrapped_ident_names) =
                                                prepared.splice_ivy_into_lowered_js(lowered_user_sf, emit_ctx);
                                            if !used_default_imports.is_empty() {
                                                let mut tracker = DefaultImportTracker::new();
                                                for decl in used_default_imports {
                                                    tracker.record_used_import(decl);
                                                }
                                                js_sf = tracker
                                                    .preserve_used_imports_in_source_file(js_sf, emit_ctx);
                                            }
                                            js_sf = elide_unused_imports_syntactic_with_known_ivy_idents(
                                                js_sf,
                                                emit_ctx,
                                                Some(&wrapped_ident_names),
                                            );

                                            let raw_overrides =
                                                crate::translator::typescript_ast_factory::take_raw_template_overrides();
                                            let ext_sources =
                                                crate::translator::typescript_ast_factory::take_recorded_external_sources();
                                            let _ = crate::translator::typescript_ast_factory::take_recorded_synthetic_comments();
                                            crate::transform::transform::clear_tracked_synthetic_comments();

                                            let empty_comments =
                                                crate::translator::typescript_ast_factory::RecordedSyntheticComments::default();
                                            let (js_text, map_text) = print_lowered_js_with_comments(
                                                orig_sf,
                                                &js_out_path,
                                                js_sf,
                                                js_sf,
                                                ts_options,
                                                emit_ctx,
                                                false,
                                                legacy_i18n,
                                                &raw_overrides,
                                                Some(&empty_comments),
                                                suppress_ivy_ts_maps,
                                                Some(&ext_sources),
                                            );
                                            if let Some(ad) = fused_adapter_ref {
                                                if ad.write_file_prepared(&js_out_path, &js_text).is_err() {
                                                    let _ = ad.prepare_output_dirs(&[&js_out_path]);
                                                    let _ = ad.write_file_prepared(&js_out_path, &js_text);
                                                }
                                                if ts_options.source_map.is_true()
                                                    && let Some(ref m) = map_text
                                                {
                                                    let _ = ad.write_file_prepared(
                                                        &format!("{js_out_path}.map"),
                                                        m,
                                                    );
                                                }
                                                return Some(FusedJsSlot::Printed {
                                                    orig_sf,
                                                    js_out_path,
                                                    js_text: retain_files.then_some(js_text),
                                                    map_text: retain_files.then_some(map_text).flatten(),
                                                    already_written: true,
                                                });
                                            }
                                            return Some(FusedJsSlot::Printed {
                                                orig_sf,
                                                js_out_path,
                                                js_text: Some(js_text),
                                                map_text,
                                                already_written: false,
                                            });
                                        }
                                        let _ = crate::translator::typescript_ast_factory::take_raw_template_overrides();
                                        crate::translator::typescript_ast_factory::clear_recorded_synthetic_comments();
                                        crate::transform::transform::clear_tracked_synthetic_comments();
                                    }
                                }

                                let emit_ctx = tsrs_printer::new_emit_context();
                                let (mut transformed, used_default_imports) =
                                    crate::transform::transform::execute_prepared_ivy_source_file_transform(
                                        prepared, emit_ctx,
                                    );

                                if !alias_exports.is_empty() {
                                    transformed =
                                        alias_transform(transformed, &alias_exports, Some(emit_ctx));
                                }
                                if is_closure {
                                    transformed =
                                        wrap_closure_metadata_provider_functions(transformed, emit_ctx);
                                }
                                if !used_default_imports.is_empty() {
                                    let mut tracker = DefaultImportTracker::new();
                                    for decl in used_default_imports {
                                        tracker.record_used_import(decl);
                                    }
                                    transformed = tracker
                                        .preserve_used_imports_in_source_file(transformed, emit_ctx);
                                }

                                let raw_overrides =
                                    crate::translator::typescript_ast_factory::take_raw_template_overrides();
                                let ext_sources =
                                    crate::translator::typescript_ast_factory::take_recorded_external_sources();
                                let drained_comments =
                                    crate::translator::typescript_ast_factory::take_recorded_synthetic_comments();
                                crate::transform::transform::clear_tracked_synthetic_comments();

                                if let Some(plan) = can_lower_sf_syntactically(
                                    transformed,
                                    &ts_options,
                                    const_enum_names,
                                ) {
                                    let js_sf = lower_transformed_sf_syntactic(
                                        program,
                                        transformed,
                                        ts_options,
                                        emit_ctx,
                                        plan,
                                    );
                                    let (js_text, map_text) = print_lowered_js_with_comments(
                                        orig_sf,
                                        &js_out_path,
                                        transformed,
                                        js_sf,
                                        ts_options,
                                        emit_ctx,
                                        is_closure,
                                        legacy_i18n,
                                        &raw_overrides,
                                        Some(&drained_comments),
                                        suppress_ivy_ts_maps,
                                        Some(&ext_sources),
                                    );
                                    if let Some(ad) = fused_adapter_ref {
                                        if ad.write_file_prepared(&js_out_path, &js_text).is_err() {
                                            let _ = ad.prepare_output_dirs(&[&js_out_path]);
                                            let _ = ad.write_file_prepared(&js_out_path, &js_text);
                                        }
                                        if ts_options.source_map.is_true()
                                            && let Some(ref m) = map_text
                                        {
                                            let _ = ad.write_file_prepared(
                                                &format!("{js_out_path}.map"),
                                                m,
                                            );
                                        }
                                        Some(FusedJsSlot::Printed {
                                            orig_sf,
                                            js_out_path,
                                            js_text: retain_files.then_some(js_text),
                                            map_text: retain_files.then_some(map_text).flatten(),
                                            already_written: true,
                                        })
                                    } else {
                                        Some(FusedJsSlot::Printed {
                                            orig_sf,
                                            js_out_path,
                                            js_text: Some(js_text),
                                            map_text,
                                            already_written: false,
                                        })
                                    }
                                } else {
                                    drop(scratch_guard);
                                    Some(FusedJsSlot::NeedsChecker(PendingJsEmit {
                                        orig_sf,
                                        transformed_sf: transformed,
                                        emit_ctx,
                                        raw_overrides,
                                        recorded_comments: Some(drained_comments),
                                        external_sources: ext_sources,
                                        js_out_path,
                                        _scratch_region: Some(scratch_region),
                                    }))
                                }
                            })
                        })
                        .collect()
                };

                let mut slots = crate::worker_pool().install(run_js_jobs);
                drop(prepared_jobs);
                let concurrent_dts_res =
                    if let Some((tc_prog, mapped_dts_targets)) = concurrent_warm_dts {
                        let capture_fn = |file_name: &str,
                                          text: &str,
                                          data: &mut WriteFileData|
                         -> Result<(), String> {
                            if is_dts_path(file_name) {
                                let orig_sf = data.source_file.map(|sf| {
                                    concurrent_tc_map_ref
                                        .get(&sf)
                                        .copied()
                                        .unwrap_or(sf)
                                });
                                if let (Some(ad), Some(p_map)) =
                                    (fused_adapter_ref, concurrent_dts_map_ref)
                                {
                                    let write_dts_now = |path: &str, content: &str| {
                                        if ad.write_file_prepared(path, content).is_err() {
                                            let _ = ad.prepare_output_dirs(&[path]);
                                            let _ = ad.write_file_prepared(path, content);
                                        }
                                    };
                                    let logical_name = orig_sf
                                        .as_ref()
                                        .map_or(file_name, |sf| sf.file_name());
                                    let key =
                                        crate::transform::declaration::dts_lookup_key_for_file(
                                            logical_name,
                                        );
                                    let needs_amd = concurrent_flat_id_ref.is_some()
                                        && concurrent_flat_ts.is_some_and(|ft| {
                                            orig_sf.is_some_and(|sf| sf.file_name() == ft.as_str())
                                        })
                                        && !text.contains("<amd-module");
                                    match p_map.get(&key) {
                                        None => {
                                            if needs_amd {
                                                let flat_id = concurrent_flat_id_ref.unwrap();
                                                let final_text = format!(
                                                    "/// <amd-module name=\"{flat_id}\" />\n{text}"
                                                );
                                                write_dts_now(file_name, &final_text);
                                            } else {
                                                write_dts_now(file_name, text);
                                            }
                                            return Ok(());
                                        }
                                        Some(Some(fields)) => {
                                            if let Some(mut spliced) =
                                                crate::transform::fast_js_emit::try_splice_parallel_dts_text(
                                                    text, fields,
                                                )
                                            {
                                                if needs_amd {
                                                    let flat_id = concurrent_flat_id_ref.unwrap();
                                                    spliced = format!(
                                                        "/// <amd-module name=\"{flat_id}\" />\n{spliced}"
                                                    );
                                                }
                                                write_dts_now(file_name, &spliced);
                                                return Ok(());
                                            }
                                        }
                                        Some(None) => {}
                                    }
                                }
                                concurrent_captured_dts.lock().unwrap().push((
                                    file_name.to_owned(),
                                    text.to_owned(),
                                    orig_sf,
                                ));
                            }
                            Ok(())
                        };
                        tc_prog.emit(
                            &Context::default(),
                            &EmitOptions {
                                target_source_files: Some(mapped_dts_targets),
                                emit_only: EmitOnly::EmitOnlyDts,
                                force_emit: true,
                                write_file: Some(&capture_fn),
                            },
                        )
                    } else {
                        None
                    };

                if let Some(ts_emit_res) = concurrent_dts_res {
                    let leftover_dts = concurrent_captured_dts.into_inner().unwrap();
                    if leftover_dts.is_empty() {
                        dts_already_emitted = true;
                        if !ts_emit_res.diagnostics.is_empty()
                            && self.effective_compilation_mode() != CompilationMode::Local
                        {
                            if let Some(pipe) = &self.pipeline {
                                let tc_prog = pipe.layer5.template_type_checker.get_type_check_program();
                                for &orig_sf in self.program.get_source_files() {
                                    if let Some(tc_sf) = tc_prog.get_source_file_by_path(orig_sf.path()) {
                                        concurrent_tc_to_orig_dts.entry(tc_sf).or_insert(orig_sf);
                                    }
                                }
                            }
                            for &ts_diag in &ts_emit_res.diagnostics {
                                let mut ng_diag = NgDiagnostic::from_ts_diagnostic(ts_diag);
                                if !concurrent_tc_to_orig_dts.is_empty() {
                                    remap_ng_diagnostic_files(&mut ng_diag, &concurrent_tc_to_orig_dts);
                                }
                                emit_diagnostics.push(ng_diag);
                            }
                        }
                    }
                }
                log_phase("  04bc_fused_rayon_ivy_lower_print", &mut emit_t);

                // Resolve any rare `NeedsChecker` files (e.g. TypeScript runtime `enum` / `const enum` / `namespace`) in parallel.
                let checker_slot_indices: Vec<usize> = slots
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| matches!(s, FusedJsSlot::NeedsChecker(_)).then_some(i))
                    .collect();

                if !checker_slot_indices.is_empty() {
                    let warm_tc_prog_opt = self.pipeline.as_ref().and_then(|pipe| {
                        let ttc = &*pipe.layer5.template_type_checker;
                        let tc_prog = ttc.get_type_check_program();
                        (!std::ptr::eq(tc_prog, self.program)
                            && !ttc.has_any_inline_type_check_blocks())
                        .then_some(tc_prog)
                    });
                    let mut checker_items: Vec<(usize, PendingJsEmit)> =
                        Vec::with_capacity(checker_slot_indices.len());
                    for idx in checker_slot_indices {
                        let FusedJsSlot::NeedsChecker(p) = std::mem::replace(
                            &mut slots[idx],
                            FusedJsSlot::Printed {
                                orig_sf: emit_chunk[0],
                                js_out_path: String::new(),
                                js_text: None,
                                map_text: None,
                                already_written: true,
                            },
                        ) else {
                            unreachable!()
                        };
                        checker_items.push((idx, p));
                    }

                    let lowered_slots: Vec<Mutex<Option<P<SourceFile>>>> =
                        (0..checker_items.len()).map(|_| Mutex::new(None)).collect();
                    let chosen_prog = warm_tc_prog_opt.filter(|tc_prog| {
                        checker_items.iter().all(|(_, p)| {
                            tc_prog
                                .get_source_file_by_path(p.orig_sf.path())
                                .is_some_and(|tc_sf| tc_sf.text() == p.orig_sf.text())
                        })
                    });
                    if let Some(tc_prog) = chosen_prog {
                        let tc_sfs: Vec<P<SourceFile>> = checker_items
                            .iter()
                            .map(|(_, p)| {
                                tc_prog
                                    .get_source_file_by_path(p.orig_sf.path())
                                    .expect("verified above")
                            })
                            .collect();
                        let group_ctx = Context::default();
                        tc_prog.bind_source_files();
                        tc_prog.for_each_checker_group(&group_ctx, &tc_sfs, |checker, group_idx, _| {
                            tsrs_ast::use_id_blocks();
                            let p = &checker_items[group_idx].1;
                            let js_sf = lower_transformed_sf_with_checker(
                                program,
                                checker,
                                p.transformed_sf,
                                ts_options,
                                p.emit_ctx,
                            );
                            *lowered_slots[group_idx].lock().unwrap() = Some(js_sf);
                        });
                    } else {
                        let orig_sfs: Vec<P<SourceFile>> =
                            checker_items.iter().map(|(_, p)| p.orig_sf).collect();
                        let group_ctx = Context::default();
                        program.bind_source_files();
                        program.for_each_checker_group(&group_ctx, &orig_sfs, |checker, group_idx, _| {
                            tsrs_ast::use_id_blocks();
                            let p = &checker_items[group_idx].1;
                            let js_sf = lower_transformed_sf_with_checker(
                                program,
                                checker,
                                p.transformed_sf,
                                ts_options,
                                p.emit_ctx,
                            );
                            *lowered_slots[group_idx].lock().unwrap() = Some(js_sf);
                        });
                    }

                    let printed_checker_items: Vec<(
                        usize,
                        P<SourceFile>,
                        String,
                        String,
                        Option<String>,
                    )> =
                        crate::worker_pool().install(|| {
                            checker_items
                                .into_iter()
                                .zip(lowered_slots)
                                .collect::<Vec<_>>()
                                .into_par_iter()
                                .map(|((orig_idx, p), slot)| {
                                    tsrs_ast::use_id_blocks();
                                    let js_sf =
                                        slot.into_inner().unwrap().unwrap_or(p.transformed_sf);
                                    let (js_text, map_text) = print_lowered_js_with_comments(
                                        p.orig_sf,
                                        &p.js_out_path,
                                        p.transformed_sf,
                                        js_sf,
                                        ts_options,
                                        p.emit_ctx,
                                        is_closure,
                                        legacy_i18n,
                                        &p.raw_overrides,
                                        p.recorded_comments.as_ref(),
                                        suppress_ivy_ts_maps,
                                        Some(&p.external_sources),
                                    );
                                    (orig_idx, p.orig_sf, p.js_out_path, js_text, map_text)
                                })
                                .collect()
                        });

                    for (orig_idx, orig_sf, js_out_path, js_text, map_text) in printed_checker_items
                    {
                        if let Some(ad) = fused_adapter_ref {
                            let _ = ad.write_file_prepared(&js_out_path, &js_text);
                            if ts_options.source_map.is_true()
                                && let Some(ref m) = map_text
                            {
                                let _ = ad.write_file_prepared(&format!("{js_out_path}.map"), m);
                            }
                            slots[orig_idx] = FusedJsSlot::Printed {
                                orig_sf,
                                js_out_path,
                                js_text: retain_files.then_some(js_text),
                                map_text: retain_files.then_some(map_text).flatten(),
                                already_written: true,
                            };
                        } else {
                            slots[orig_idx] = FusedJsSlot::Printed {
                                orig_sf,
                                js_out_path,
                                js_text: Some(js_text),
                                map_text,
                                already_written: false,
                            };
                        }
                    }
                }

                for slot in slots {
                    if let FusedJsSlot::Printed {
                        orig_sf,
                        js_out_path,
                        js_text,
                        map_text,
                        already_written,
                    } = slot
                    {
                        if !already_written {
                            if let Some(ref text) = js_text {
                                let _ = self.adapter.write_file(&js_out_path, text);
                            }
                            if ts_options.source_map.is_true()
                                && let Some(ref m) = map_text
                            {
                                let _ = self.adapter.write_file(&format!("{js_out_path}.map"), m);
                            }
                        }
                        if !self.one_shot_mode {
                            if let Some(m) = map_text {
                                emitted_files.insert(format!("{js_out_path}.map"), m);
                            }
                            if let Some(text) = js_text {
                                emitted_files.insert(js_out_path, text);
                            }
                            self.incremental.record_successful_emit(orig_sf);
                        }
                    }
                }
                log_phase("  04c_write_js_files", &mut emit_t);
                continue;
            }

            let mut pending_js_emits: Vec<PendingJsEmit> = if !emit_declaration_only {
                Vec::with_capacity(emit_chunk.len())
            } else {
                Vec::new()
            };
            let has_custom_ts_transformers = custom_transformers
                .is_some_and(|c| !c.before_ts.is_empty() || !c.after_ts.is_empty());

            // Clear any leftover thread-local `$localize` overrides and recorded comments prior to per-file AST translation.
            let _ = crate::translator::typescript_ast_factory::take_raw_template_overrides();
            crate::translator::typescript_ast_factory::clear_recorded_synthetic_comments();

            for &sf in emit_chunk {
                let sf_scratch = (!emit_declaration_only
                    && custom_transformers.is_none()
                    && !support_jit)
                    .then(|| tsrs_core::arena::Region::new_scratch(32 << 10));
                let sf_scratch_guard = sf_scratch
                    .as_ref()
                    .map(tsrs_core::arena::Region::enter_scratch);
                let emit_ctx = tsrs_printer::new_emit_context();
                let mut default_import_tracker = DefaultImportTracker::new();
                let precomputed_constant_pool = precomputed_pools.remove(&sf);

                let transformed_sf = {
                    let pipeline = self.pipeline.as_mut().expect("pipeline initialized");
                    let l1 = unsafe { &*pipeline.layer1 };
                    let l2 = unsafe { &*pipeline.layer2 };
                    let extra_imports_borrow = l1
                        .local_extra_imports_tracker
                        .as_ref()
                        .map(|rc| rc.borrow());

                    let mut input_sf = sf;
                    if let Some(custom) = custom_transformers {
                        for before in &custom.before_ts {
                            input_sf = before(input_sf, emit_ctx);
                        }
                    }

                    let mut transformed = ivy_source_file_transformer(
                        input_sf,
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
                            precomputed_constant_pool,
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
                            let orig_file = sf;
                            let mut filter = |node: P<tsrs_ast::Node>| -> bool {
                                let orig = emit_ctx
                                    .most_original(Some(node))
                                    .filter(|&n| tsrs_ast::is_class_declaration(n))
                                    .unwrap_or(node);
                                if let Some(cls) = ClassDeclaration::try_from_node(orig) {
                                    if jit_reg.is_jit_declaration(&cls) {
                                        return true;
                                    }
                                    // If an earlier pass updated `ClassDeclaration` without recording
                                    // `set_original`, match by class name against top-level classes in `sf`.
                                    for &stmt in orig_file.statements().nodes() {
                                        if let Some(orig_cls) = ClassDeclaration::try_from_node(stmt)
                                            && orig_cls.name == cls.name
                                            && jit_reg.is_jit_declaration(&orig_cls)
                                        {
                                            return true;
                                        }
                                    }
                                }
                                false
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
                        if is_closure {
                            transformed =
                                wrap_closure_metadata_provider_functions(transformed, emit_ctx);
                        }
                        transformed = default_import_tracker
                            .preserve_used_imports_in_source_file(transformed, emit_ctx);

                        if let Some(custom) = custom_transformers {
                            for after in &custom.after_ts {
                                transformed = after(transformed, emit_ctx);
                            }
                        }
                    }

                    transformed
                };

                let raw_overrides =
                    crate::translator::typescript_ast_factory::take_raw_template_overrides();
                let ext_sources =
                    crate::translator::typescript_ast_factory::take_recorded_external_sources();
                let drained_comments =
                    crate::translator::typescript_ast_factory::take_recorded_synthetic_comments();
                let recorded_comments = (!has_custom_ts_transformers).then_some(drained_comments);

                drop(sf_scratch_guard);
                if !emit_declaration_only {
                    let js_out_path = compute_js_output_path(sf, &ts_options, self.program);
                    pending_js_emits.push(PendingJsEmit {
                        orig_sf: sf,
                        transformed_sf,
                        emit_ctx,
                        raw_overrides,
                        recorded_comments,
                        external_sources: ext_sources,
                        js_out_path,
                        _scratch_region: sf_scratch,
                    });
                }
            }

            log_phase("  04b_emit_ivy_sf_transformer", &mut emit_t);
            // Step 1C: Lower TS -> JS, restore synthetic pure/closure comments, print JS, and write!
            if !pending_js_emits.is_empty() {
                let legacy_i18n = self.options.enable_i18n_legacy_message_id_format;
                let const_enum_names = &prog_const_enum_names;
                let warm_tc_prog_opt = self.pipeline.as_ref().and_then(|pipe| {
                    let ttc = &*pipe.layer5.template_type_checker;
                    let tc_prog = ttc.get_type_check_program();
                    (!std::ptr::eq(tc_prog, self.program)
                        && !ttc.has_any_inline_type_check_blocks())
                    .then_some(tc_prog)
                });

                if is_parallel && pending_js_emits.len() > 1 {
                    use rayon::prelude::*;

                    let program = self.program;
                    let can_write_in_worker = self.adapter.supports_parallel_prepared_writes();
                    if can_write_in_worker {
                        let out_paths: Vec<&str> = pending_js_emits
                            .iter()
                            .map(|p| p.js_out_path.as_str())
                            .collect();
                        let _ = self.adapter.prepare_output_dirs(&out_paths);
                    }

                    let mut syntactic_plans: Vec<Option<SyntacticLowerPlan>> =
                        Vec::with_capacity(pending_js_emits.len());
                    let mut checker_indices: Vec<usize> = Vec::new();
                    for (idx, p) in pending_js_emits.iter().enumerate() {
                        let plan = can_lower_sf_syntactically(
                            p.transformed_sf,
                            &ts_options,
                            const_enum_names,
                        );
                        if plan.is_none() {
                            checker_indices.push(idx);
                        }
                        syntactic_plans.push(plan);
                    }

                    let checker_lowered_slots: Vec<Mutex<Option<P<SourceFile>>>> =
                        if checker_indices.is_empty() {
                            Vec::new()
                        } else {
                            (0..pending_js_emits.len())
                                .map(|_| Mutex::new(None))
                                .collect()
                        };

                    if !checker_indices.is_empty() {
                        let chosen_prog = warm_tc_prog_opt.filter(|tc_prog| {
                            checker_indices.iter().all(|&idx| {
                                let orig_sf = pending_js_emits[idx].orig_sf;
                                tc_prog
                                    .get_source_file_by_path(orig_sf.path())
                                    .is_some_and(|tc_sf| tc_sf.text() == orig_sf.text())
                            })
                        });
                        if let Some(tc_prog) = chosen_prog {
                            let tc_sfs: Vec<P<SourceFile>> = checker_indices
                                .iter()
                                .map(|&idx| {
                                    tc_prog
                                        .get_source_file_by_path(
                                            pending_js_emits[idx].orig_sf.path(),
                                        )
                                        .expect("verified above")
                                })
                                .collect();
                            let group_ctx = Context::default();
                            tc_prog.bind_source_files();
                            tc_prog.for_each_checker_group(&group_ctx, &tc_sfs, |checker, group_idx, _| {
                                tsrs_ast::use_id_blocks();
                                let orig_idx = checker_indices[group_idx];
                                let p = &pending_js_emits[orig_idx];
                                let js_sf = lower_transformed_sf_with_checker(
                                    program,
                                    checker,
                                    p.transformed_sf,
                                    ts_options,
                                    p.emit_ctx,
                                );
                                *checker_lowered_slots[orig_idx].lock().unwrap() = Some(js_sf);
                            });
                        } else {
                            let orig_sfs: Vec<P<SourceFile>> = checker_indices
                                .iter()
                                .map(|&idx| pending_js_emits[idx].orig_sf)
                                .collect();
                            let group_ctx = Context::default();
                            program.bind_source_files();
                            program.for_each_checker_group(&group_ctx, &orig_sfs, |checker, group_idx, _| {
                                tsrs_ast::use_id_blocks();
                                let orig_idx = checker_indices[group_idx];
                                let p = &pending_js_emits[orig_idx];
                                let js_sf = lower_transformed_sf_with_checker(
                                    program,
                                    checker,
                                    p.transformed_sf,
                                    ts_options,
                                    p.emit_ctx,
                                );
                                *checker_lowered_slots[orig_idx].lock().unwrap() = Some(js_sf);
                            });
                        }
                    }

                    let retain_files = !self.one_shot_mode;
                    let adapter_ref: Option<&(dyn NgCompilerAdapter + Sync)> = can_write_in_worker
                        .then(|| unsafe {
                            std::mem::transmute::<
                                &dyn NgCompilerAdapter,
                                &(dyn NgCompilerAdapter + Sync),
                            >(&*self.adapter)
                        });

                    let work_items: Vec<(
                        PendingJsEmit,
                        Option<SyntacticLowerPlan>,
                        Option<P<SourceFile>>,
                    )> = if checker_lowered_slots.is_empty() {
                        pending_js_emits
                            .into_iter()
                            .zip(syntactic_plans)
                            .map(|(p, plan)| (p, plan, None))
                            .collect()
                    } else {
                        pending_js_emits
                            .into_iter()
                            .zip(syntactic_plans)
                            .zip(checker_lowered_slots)
                            .map(|((p, plan), slot)| {
                                (p, plan, slot.into_inner().unwrap())
                            })
                            .collect()
                    };

                    let js_writes: Vec<(
                        P<SourceFile>,
                        String,
                        Option<String>,
                        Option<String>,
                    )> =
                        crate::worker_pool().install(|| {
                            work_items
                                .into_par_iter()
                                .map(|(p, plan, prelowered)| {
                                    tsrs_ast::use_id_blocks();
                                    let _lower_guard = (plan.is_some())
                                        .then(|| {
                                            p._scratch_region
                                                .as_ref()
                                                .map(tsrs_core::arena::Region::enter_scratch)
                                        })
                                        .flatten();
                                    let js_sf = match (plan, prelowered) {
                                        (Some(syntactic_plan), _) => lower_transformed_sf_syntactic(
                                            program,
                                            p.transformed_sf,
                                            ts_options,
                                            p.emit_ctx,
                                            syntactic_plan,
                                        ),
                                        (None, Some(sf)) => sf,
                                        (None, None) => p.transformed_sf,
                                    };
                                    let (js_text, map_text) = print_lowered_js_with_comments(
                                        p.orig_sf,
                                        &p.js_out_path,
                                        p.transformed_sf,
                                        js_sf,
                                        ts_options,
                                        p.emit_ctx,
                                        is_closure,
                                        legacy_i18n,
                                        &p.raw_overrides,
                                        p.recorded_comments.as_ref(),
                                        suppress_ivy_ts_maps,
                                        Some(&p.external_sources),
                                    );
                                    if let Some(ad) = adapter_ref {
                                        let _ = ad.write_file_prepared(&p.js_out_path, &js_text);
                                        if ts_options.source_map.is_true()
                                            && let Some(ref m) = map_text
                                        {
                                            let _ = ad.write_file_prepared(
                                                &format!("{}.map", p.js_out_path),
                                                m,
                                            );
                                        }
                                        let kept = retain_files.then_some(js_text);
                                        let kept_map = retain_files.then_some(map_text).flatten();
                                        (p.orig_sf, p.js_out_path, kept, kept_map)
                                    } else {
                                        (p.orig_sf, p.js_out_path, Some(js_text), map_text)
                                    }
                                })
                                .collect()
                        });

                    if !can_write_in_worker {
                        for (_, out_path, js_text_opt, map_text_opt) in &js_writes {
                            if let Some(js_text) = js_text_opt {
                                let _ = self.adapter.write_file(out_path, js_text);
                            }
                            if ts_options.source_map.is_true()
                                && let Some(m) = map_text_opt
                            {
                                let _ = self.adapter.write_file(&format!("{out_path}.map"), m);
                            }
                        }
                    }

                    if !self.one_shot_mode {
                        for (orig_sf, out_path, js_text_opt, map_text_opt) in js_writes {
                            if let Some(m) = map_text_opt {
                                emitted_files.insert(format!("{out_path}.map"), m);
                            }
                            if let Some(js_text) = js_text_opt {
                                emitted_files.insert(out_path, js_text);
                            }
                            self.incremental.record_successful_emit(orig_sf);
                        }
                    }
                } else {
                    for p in pending_js_emits {
                        let (js_text, map_text) = if let Some(plan) = can_lower_sf_syntactically(
                            p.transformed_sf,
                            &ts_options,
                            const_enum_names,
                        ) {
                            let _lower_guard = p
                                ._scratch_region
                                .as_ref()
                                .map(tsrs_core::arena::Region::enter_scratch);
                            let js_sf = lower_transformed_sf_syntactic(
                                self.program,
                                p.transformed_sf,
                                ts_options,
                                p.emit_ctx,
                                plan,
                            );
                            print_lowered_js_with_comments(
                                p.orig_sf,
                                &p.js_out_path,
                                p.transformed_sf,
                                js_sf,
                                ts_options,
                                p.emit_ctx,
                                is_closure,
                                legacy_i18n,
                                &p.raw_overrides,
                                p.recorded_comments.as_ref(),
                                suppress_ivy_ts_maps,
                                Some(&p.external_sources),
                            )
                        } else {
                            let active_prog = warm_tc_prog_opt
                                .filter(|tc_prog| {
                                    tc_prog
                                        .get_source_file_by_path(p.orig_sf.path())
                                        .is_some_and(|tc_sf| tc_sf.text() == p.orig_sf.text())
                                })
                                .unwrap_or(self.program);
                            emit_js_with_program_and_comments(
                                active_prog,
                                p.orig_sf,
                                &p.js_out_path,
                                p.transformed_sf,
                                ts_options,
                                p.emit_ctx,
                                is_closure,
                                legacy_i18n,
                                &p.raw_overrides,
                                p.recorded_comments.as_ref(),
                                suppress_ivy_ts_maps,
                                Some(&p.external_sources),
                            )
                        };
                        let _ = self.adapter.write_file(&p.js_out_path, &js_text);
                        if ts_options.source_map.is_true()
                            && let Some(ref m) = map_text
                        {
                            let _ = self
                                .adapter
                                .write_file(&format!("{}.map", p.js_out_path), m);
                        }
                        if !self.one_shot_mode {
                            if let Some(m) = map_text {
                                emitted_files.insert(format!("{}.map", p.js_out_path), m);
                            }
                            emitted_files.insert(p.js_out_path, js_text);
                            self.incremental.record_successful_emit(p.orig_sf);
                        }
                    }
                }
            }

            log_phase("  04c_emit_lower_and_print_js", &mut emit_t);
        }
        // Collect any compilation-time diagnostics added by handlers during `compile_full`/`compile_partial`/`compile_local`
        if let Some(pipeline) = &self.pipeline {
            for mut diag in pipeline.l4().trait_compiler.diagnostics() {
                enrich_diagnostic_guide(&mut diag);
                emit_diagnostics.push(diag);
            }
        }

        if emit_dts && !dts_already_emitted && !files_to_emit.is_empty() {
            // Reuse the already-warm `tc_prog` (and its warm 4-slot `CheckerPool`) from
            // `get_diagnostics()` whenever `tc_prog` has been initialized without inline TCB
            // mutations, avoiding spinning up `self.program`'s cold `CheckerPool` a second time!
            let mut tc_to_orig_dts: FxHashMap<P<SourceFile>, P<SourceFile>> = FxHashMap::default();
            let warm_dts_targets: Option<(&'static Program, Vec<P<SourceFile>>)> =
                self.pipeline.as_ref().and_then(|pipe| {
                    let ttc = &*pipe.layer5.template_type_checker;
                    let tc_prog = ttc.get_type_check_program();
                    if std::ptr::eq(tc_prog, self.program)
                        || ttc.has_any_inline_type_check_blocks()
                        || self.options.ts_options.no_lib.is_true()
                        || self.options.ts_options.no_resolve.is_true()
                    {
                        return None;
                    }
                    let mut mapped = Vec::with_capacity(files_to_emit.len());
                    for &orig_sf in &files_to_emit {
                        let tc_sf = tc_prog.get_source_file_by_path(orig_sf.path())?;
                        if tc_sf.text() != orig_sf.text() {
                            return None;
                        }
                        mapped.push(tc_sf);
                    }
                    for &orig_sf in self.program.get_source_files() {
                        if let Some(tc_sf) = tc_prog.get_source_file_by_path(orig_sf.path()) {
                            tc_to_orig_dts.insert(tc_sf, orig_sf);
                        }
                    }
                    Some((tc_prog, mapped))
                });

            let streaming_dts_map = if is_parallel
                && self.one_shot_mode
                && self.adapter.supports_parallel_prepared_writes()
                && let Some(pipeline) = &self.pipeline
                && !pipeline.l2().alias_exports_in_dts
            {
                Some(crate::transform::declaration::extract_parallel_dts_fields_map(
                    &pipeline.l1().dts_transforms,
                ))
            } else {
                None
            };
            let streaming_dts_adapter: Option<&(dyn NgCompilerAdapter + Sync)> =
                streaming_dts_map.is_some().then(|| unsafe {
                    std::mem::transmute::<&dyn NgCompilerAdapter, &(dyn NgCompilerAdapter + Sync)>(
                        &*self.adapter,
                    )
                });
            let streaming_flat_id = self.options.flat_module_id.as_deref();
            let streaming_flat_ts = flat_index_ts_path.as_ref();

            let captured_dts: Mutex<Vec<(String, String, Option<P<SourceFile>>)>> =
                Mutex::new(Vec::new());
            let tc_map_ref = &tc_to_orig_dts;
            let capture_fn = |file_name: &str, text: &str, data: &mut WriteFileData| -> Result<(), String> {
                if is_dts_path(file_name) {
                    let orig_sf = data
                        .source_file
                        .map(|sf| tc_map_ref.get(&sf).copied().unwrap_or(sf));
                    if let (Some(ad), Some(p_map)) =
                        (streaming_dts_adapter, streaming_dts_map.as_ref())
                    {
                        let logical_name =
                            orig_sf.as_ref().map_or(file_name, |sf| sf.file_name());
                        let key = crate::transform::declaration::dts_lookup_key_for_file(
                            logical_name,
                        );
                        let needs_amd = streaming_flat_id.is_some()
                            && streaming_flat_ts.is_some_and(|ft| {
                                orig_sf.is_some_and(|sf| sf.file_name() == ft.as_str())
                            })
                            && !text.contains("<amd-module");
                        match p_map.get(&key) {
                            None => {
                                let write_res = if needs_amd {
                                    let flat_id = streaming_flat_id.unwrap();
                                    let prefixed =
                                        format!("/// <amd-module name=\"{flat_id}\" />\n{text}");
                                    let r = ad.write_file_prepared(file_name, &prefixed);
                                    if r.is_err() {
                                        let _ = ad.prepare_output_dirs(&[file_name]);
                                        ad.write_file_prepared(file_name, &prefixed)
                                    } else {
                                        r
                                    }
                                } else {
                                    let r = ad.write_file_prepared(file_name, text);
                                    if r.is_err() {
                                        let _ = ad.prepare_output_dirs(&[file_name]);
                                        ad.write_file_prepared(file_name, text)
                                    } else {
                                        r
                                    }
                                };
                                let _ = write_res;
                                return Ok(());
                            }
                            Some(Some(fields)) => {
                                if let Some(mut spliced) =
                                    crate::transform::fast_js_emit::try_splice_parallel_dts_text(
                                        text, fields,
                                    )
                                {
                                    if needs_amd {
                                        let flat_id = streaming_flat_id.unwrap();
                                        spliced = format!(
                                            "/// <amd-module name=\"{flat_id}\" />\n{spliced}"
                                        );
                                    }
                                    if ad.write_file_prepared(file_name, &spliced).is_err() {
                                        let _ = ad.prepare_output_dirs(&[file_name]);
                                        let _ = ad.write_file_prepared(file_name, &spliced);
                                    }
                                    return Ok(());
                                }
                            }
                            Some(None) => {}
                        }
                    }
                    captured_dts.lock().unwrap().push((
                        file_name.to_owned(),
                        text.to_owned(),
                        orig_sf,
                    ));
                }
                Ok(())
            };

            let (dts_prog, target_files) = match warm_dts_targets {
                Some((tc_prog, mapped)) => (tc_prog, mapped),
                None => (self.program, files_to_emit),
            };

            let ts_emit_res = dts_prog
                .emit(
                    &Context::default(),
                    &EmitOptions {
                        target_source_files: Some(target_files),
                        emit_only: EmitOnly::EmitOnlyDts,
                        force_emit: true,
                        write_file: Some(&capture_fn),
                    },
                )
                .expect("background Context cannot be canceled");
            log_phase("  04d_emit_ts_dts_raw", &mut emit_t);

            for &ts_diag in &ts_emit_res.diagnostics {
                if self.effective_compilation_mode() == CompilationMode::Local {
                    // In declaration-only / local mode (`noCheck: true`), ignore cross-file semantic emit errors.
                    continue;
                }
                let mut ng_diag = NgDiagnostic::from_ts_diagnostic(ts_diag);
                if !tc_to_orig_dts.is_empty() {
                    remap_ng_diagnostic_files(&mut ng_diag, &tc_to_orig_dts);
                }
                emit_diagnostics.push(ng_diag);
            }

            let dts_entries = captured_dts.into_inner().unwrap();
            if let Some(pipeline) = &self.pipeline
                && !dts_entries.is_empty()
            {
                let l1 = pipeline.l1();
                let l2 = pipeline.l2();

                if is_parallel && dts_entries.len() > 1 {
                    use crate::transform::declaration::{
                        ParallelDtsFields, PreparedDtsIvyTransform, dts_lookup_key_for_file,
                        execute_prepared_dts_ivy_transform, extract_parallel_dts_fields_map,
                        prepare_dts_ivy_transform, prepare_dts_ivy_transform_parallel,
                    };
                    use rayon::prelude::*;

                    let can_write_dts_in_worker = self.adapter.supports_parallel_prepared_writes();
                    if can_write_dts_in_worker {
                        let dts_out_paths: Vec<&str> =
                            dts_entries.iter().map(|(p, _, _)| p.as_str()).collect();
                        let _ = self.adapter.prepare_output_dirs(&dts_out_paths);
                    }

                    let parallel_dts_map = extract_parallel_dts_fields_map(&l1.dts_transforms);

                    enum DtsPlanItem {
                        FastParallel {
                            dts_path: String,
                            raw_dts_text: String,
                            orig_sf_opt: Option<P<SourceFile>>,
                            parallel_fields: Option<ParallelDtsFields>,
                        },
                        MainThreadPrepared {
                            dts_path: String,
                            dts_sf: P<SourceFile>,
                            emit_ctx: P<tsrs_printer::EmitContext>,
                            orig_sf_opt: Option<P<SourceFile>>,
                            prepared_ivy: Option<PreparedDtsIvyTransform>,
                        },
                    }

                    let mut plan_items: Vec<DtsPlanItem> = Vec::with_capacity(dts_entries.len());
                    for (dts_path, raw_dts_text, orig_sf_opt) in dts_entries {
                        let logical_name = orig_sf_opt
                            .map_or_else(|| dts_path.clone(), |sf| sf.file_name().to_owned());
                        let key = dts_lookup_key_for_file(&logical_name);
                        match parallel_dts_map.get(&key) {
                            None => {
                                plan_items.push(DtsPlanItem::FastParallel {
                                    dts_path,
                                    raw_dts_text,
                                    orig_sf_opt,
                                    parallel_fields: None,
                                });
                            }
                            Some(Some(fields)) => {
                                plan_items.push(DtsPlanItem::FastParallel {
                                    dts_path,
                                    raw_dts_text,
                                    orig_sf_opt,
                                    parallel_fields: Some(Arc::clone(fields)),
                                });
                            }
                            Some(None) => {
                                let parse_opts = SourceFileParseOptions {
                                    file_name: logical_name.clone(),
                                    path: tspath::to_path(&logical_name, &cwd, case_sensitive),
                                    external_module_indicator_options:
                                        ExternalModuleIndicatorOptions::default(),
                                };
                                let dts_sf =
                                    parse_source_file(parse_opts, &raw_dts_text, ScriptKind::TS);
                                dts_sf.is_declaration_file.set(true);
                                let emit_ctx = tsrs_printer::new_emit_context();
                                if let Some(orig_sf) = orig_sf_opt {
                                    emit_ctx.set_original_ex(
                                        dts_sf.as_node(),
                                        orig_sf.as_node(),
                                        true,
                                    );
                                }
                                let prepared_ivy = prepare_dts_ivy_transform(
                                    dts_sf,
                                    &l1.dts_transforms,
                                    &l1.reflector,
                                    &l2.ref_emitter,
                                    emit_ctx,
                                );
                                plan_items.push(DtsPlanItem::MainThreadPrepared {
                                    dts_path,
                                    dts_sf,
                                    emit_ctx,
                                    orig_sf_opt,
                                    prepared_ivy,
                                });
                            }
                        }
                    }

                    let flat_module_id = self.options.flat_module_id.as_deref();
                    let flat_ts_ref = flat_index_ts_path.as_ref();
                    let alias_exports = l2.alias_exports_in_dts;
                    let export_stmts = pipeline.l4().trait_compiler.export_statements();
                    let retain_dts = !self.one_shot_mode;
                    let dts_adapter_ref: Option<&(dyn NgCompilerAdapter + Sync)> =
                        can_write_dts_in_worker.then(|| unsafe {
                            std::mem::transmute::<
                                &dyn NgCompilerAdapter,
                                &(dyn NgCompilerAdapter + Sync),
                            >(&*self.adapter)
                        });

                    let printed_dts: Vec<(String, Option<String>, Option<P<SourceFile>>)> =
                        crate::worker_pool().install(|| {
                            plan_items
                                .into_par_iter()
                                .map(|item| {
                                    tsrs_ast::use_id_blocks();
                                    let (dts_path, dts_sf, emit_ctx, orig_sf_opt, prepared_ivy) =
                                        match item {
                                            DtsPlanItem::FastParallel {
                                                dts_path,
                                                raw_dts_text,
                                                orig_sf_opt,
                                                parallel_fields,
                                            } => {
                                                if !alias_exports {
                                                    let fast_spliced = match &parallel_fields {
                                                        None => Some(raw_dts_text.clone()),
                                                        Some(fields) => {
                                                            crate::transform::fast_js_emit::try_splice_parallel_dts_text(
                                                                &raw_dts_text,
                                                                fields,
                                                            )
                                                        }
                                                    };
                                                    if let Some(mut final_dts_text) = fast_spliced {
                                                        if let (Some(flat_id), Some(flat_ts)) =
                                                            (flat_module_id, flat_ts_ref)
                                                            && orig_sf_opt.is_some_and(|sf| {
                                                                sf.file_name() == flat_ts.as_str()
                                                            })
                                                            && !final_dts_text
                                                                .contains("<amd-module")
                                                        {
                                                            final_dts_text = format!(
                                                                "/// <amd-module name=\"{flat_id}\" />\n{final_dts_text}"
                                                            );
                                                        }
                                                        if let Some(ad) = dts_adapter_ref {
                                                            let _ = ad.write_file_prepared(
                                                                &dts_path,
                                                                &final_dts_text,
                                                            );
                                                            let kept = retain_dts
                                                                .then_some(final_dts_text);
                                                            return (dts_path, kept, orig_sf_opt);
                                                        }
                                                        return (
                                                            dts_path,
                                                            Some(final_dts_text),
                                                            orig_sf_opt,
                                                        );
                                                    }
                                                }
                                                let logical_dts_file_name = orig_sf_opt
                                                    .map_or_else(
                                                        || dts_path.clone(),
                                                        |sf| sf.file_name().to_owned(),
                                                    );
                                                let parse_opts = SourceFileParseOptions {
                                                    file_name: logical_dts_file_name.clone(),
                                                    path: tspath::to_path(
                                                        &logical_dts_file_name,
                                                        &cwd,
                                                        case_sensitive,
                                                    ),
                                                    external_module_indicator_options:
                                                        ExternalModuleIndicatorOptions::default(),
                                                };
                                                let dts_sf = parse_source_file(
                                                    parse_opts,
                                                    &raw_dts_text,
                                                    ScriptKind::TS,
                                                );
                                                dts_sf.is_declaration_file.set(true);
                                                let emit_ctx = tsrs_printer::new_emit_context();
                                                if let Some(orig_sf) = orig_sf_opt {
                                                    emit_ctx.set_original_ex(
                                                        dts_sf.as_node(),
                                                        orig_sf.as_node(),
                                                        true,
                                                    );
                                                }
                                                let prepared_ivy = parallel_fields.and_then(|f| {
                                                    prepare_dts_ivy_transform_parallel(
                                                        dts_sf,
                                                        &f,
                                                        emit_ctx,
                                                    )
                                                });
                                                (
                                                    dts_path,
                                                    dts_sf,
                                                    emit_ctx,
                                                    orig_sf_opt,
                                                    prepared_ivy,
                                                )
                                            }
                                            DtsPlanItem::MainThreadPrepared {
                                                dts_path,
                                                dts_sf,
                                                emit_ctx,
                                                orig_sf_opt,
                                                prepared_ivy,
                                            } => (
                                                dts_path,
                                                dts_sf,
                                                emit_ctx,
                                                orig_sf_opt,
                                                prepared_ivy,
                                            ),
                                        };
                                    let mut transformed_dts = match prepared_ivy {
                                        Some(prep) => execute_prepared_dts_ivy_transform(
                                            dts_sf,
                                            prep,
                                            emit_ctx,
                                        ),
                                        None => dts_sf,
                                    };
                                    if alias_exports {
                                        transformed_dts = alias_transform(
                                            transformed_dts,
                                            export_stmts,
                                            Some(emit_ctx),
                                        );
                                    }
                                    let mut final_dts_text =
                                        print_source_file(transformed_dts, Some(emit_ctx));
                                    if let (Some(flat_id), Some(flat_ts)) =
                                        (flat_module_id, flat_ts_ref)
                                        && orig_sf_opt
                                            .is_some_and(|sf| sf.file_name() == flat_ts.as_str())
                                        && !final_dts_text.contains("<amd-module")
                                    {
                                        final_dts_text = format!(
                                            "/// <amd-module name=\"{flat_id}\" />\n{final_dts_text}"
                                        );
                                    }
                                    if let Some(ad) = dts_adapter_ref {
                                        let _ = ad.write_file_prepared(&dts_path, &final_dts_text);
                                        let kept = retain_dts.then_some(final_dts_text);
                                        (dts_path, kept, orig_sf_opt)
                                    } else {
                                        (dts_path, Some(final_dts_text), orig_sf_opt)
                                    }
                                })
                                .collect()
                        });

                    if !can_write_dts_in_worker {
                        for (dts_path, dts_text_opt, _) in &printed_dts {
                            if let Some(dts_text) = dts_text_opt {
                                let _ = self.adapter.write_file(dts_path, dts_text);
                            }
                        }
                    }

                    if !self.one_shot_mode {
                        for (dts_path, dts_text_opt, orig_sf_opt) in printed_dts {
                            if let Some(final_dts_text) = dts_text_opt {
                                emitted_files.insert(dts_path, final_dts_text);
                            }
                            if let Some(orig_sf) = orig_sf_opt
                                && !orig_sf.is_declaration_file()
                            {
                                self.incremental.record_successful_emit(orig_sf);
                            }
                        }
                    }
                } else {
                    for (dts_path, raw_dts_text, orig_sf_opt) in dts_entries {
                        let emit_ctx = tsrs_printer::new_emit_context();
                        // Use the original `.ts` file's source-tree path as `dts_sf`'s `file_name`
                        // (while marking `is_declaration_file = true`) so `RelativePathStrategy`
                        // computes relative `.d.ts` imports relative to the source directory rather
                        // than `outDir`, and `alias_transform` matches `export_statements` keys!
                        let logical_dts_file_name = orig_sf_opt
                            .map_or_else(|| dts_path.clone(), |sf| sf.file_name().to_owned());
                        let parse_opts = SourceFileParseOptions {
                            file_name: logical_dts_file_name.clone(),
                            path: tspath::to_path(&logical_dts_file_name, &cwd, case_sensitive),
                            external_module_indicator_options:
                                ExternalModuleIndicatorOptions::default(),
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

                        let mut final_dts_text =
                            print_source_file(transformed_dts, Some(emit_ctx));
                        if let (Some(flat_id), Some(flat_ts)) = (
                            self.options.flat_module_id.as_deref(),
                            flat_index_ts_path.as_ref(),
                        ) && orig_sf_opt.is_some_and(|sf| sf.file_name() == flat_ts.as_str())
                            && !final_dts_text.contains("<amd-module")
                        {
                            final_dts_text =
                                format!("/// <amd-module name=\"{flat_id}\" />\n{final_dts_text}");
                        }
                        let _ = self.adapter.write_file(&dts_path, &final_dts_text);
                        emitted_files.insert(dts_path, final_dts_text);
                        if let Some(orig_sf) = orig_sf_opt
                            && !orig_sf.is_declaration_file()
                        {
                            self.incremental.record_successful_emit(orig_sf);
                        }
                    }
                }
            }
        }

        log_phase("  04e_emit_dts_ivy_transform_print", &mut emit_t);
        if let Some(trace_path) = &self.options.trace_performance {
            let perf_json = "{\n  \"events\": {},\n  \"phases\": {},\n  \"memory\": {}\n}";
            let _ = self.adapter.write_file(trace_path, perf_json);
        }

        NgEmitResult {
            emitted_files,
            diagnostics: deduplicate_diagnostics(emit_diagnostics),
            emit_skipped: false,
        }
    }

    /// Source-to-source TypeScript preprocessing pass mirroring
    /// `NgtscIsolatedPreprocessor.transformAndPrint()` in
    /// `@angular/compiler-cli/src/ngtsc/preprocessor.ts`:
    /// 1. Analyzes the program and generates all `.ngtypecheck.ts` blocks.
    /// 2. Transforms each non-declaration, non-TCB `SourceFile` with
    ///    `ivy_source_file_transformer` (`enable_type_reification: true`), `alias_transform`,
    ///    `angular_jit_application_transform` (if `jit: true` classes exist), and
    ///    `DefaultImportTracker`, printing the resulting TypeScript AST back to `.ts` text!
    pub fn emit_preprocessed_ts(&mut self) -> Vec<(String, String)> {
        self.ensure_analyzed();

        let emittable_files = self.emittable_source_files();
        let ts_options = self.options.ts_options;
        let is_core = self.is_core;
        let is_closure = self.options.annotate_for_closure_compiler;
        let support_jit = self.options.support_jit_mode;
        let target = ts_options.target;
        let mut emit_diagnostics = Vec::new();
        let mut results = Vec::new();

        for sf in emittable_files {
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
                        emit_declaration_only: false,
                        ref_emitter: Some(&l2.ref_emitter),
                        enable_type_reification: true,
                        target,
                        emit_context: Some(emit_ctx),
                        precomputed_constant_pool: None,
                    },
                );

                transformed = alias_transform(
                    transformed,
                    pipeline.l4().trait_compiler.export_statements(),
                    Some(emit_ctx),
                );

                if support_jit && !l1.jit_declaration_registry.is_empty() {
                    let jit_reg = &l1.jit_declaration_registry;
                    let orig_file = sf;
                    let mut filter = |node: P<tsrs_ast::Node>| -> bool {
                        let orig = emit_ctx
                            .most_original(Some(node))
                            .filter(|&n| tsrs_ast::is_class_declaration(n))
                            .unwrap_or(node);
                        if let Some(cls) = ClassDeclaration::try_from_node(orig) {
                            if jit_reg.is_jit_declaration(&cls) {
                                return true;
                            }
                            for &stmt in orig_file.statements().nodes() {
                                if let Some(orig_cls) = ClassDeclaration::try_from_node(stmt)
                                    && orig_cls.name == cls.name
                                    && jit_reg.is_jit_declaration(&orig_cls)
                                {
                                    return true;
                                }
                            }
                        }
                        false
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

                default_import_tracker.preserve_used_imports_in_source_file(transformed, emit_ctx)
            };

            let content = print_source_file(transformed_sf, Some(emit_ctx));
            results.push((sf.file_name().to_owned(), content));
            self.incremental.record_successful_emit(sf);
        }

        if let Some(pipeline) = &mut self.pipeline {
            pipeline
                .layer5
                .template_type_checker
                .generate_all_type_check_blocks();
        }
        let current_prog = self.get_current_program();
        for &sf in current_prog.get_source_files() {
            if sf.file_name().ends_with(".ngtypecheck.ts") {
                results.push((sf.file_name().to_owned(), print_source_file(sf, None)));
            }
        }

        results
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
        let scratch_region = tsrs_core::arena::Region::new_scratch(16 << 10);
        let _scratch_guard = scratch_region.enter_scratch();
        let _emit_ctx_guard = crate::translator::ScopedTranslatorEmitContextGuard::enter();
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
        self.abs_path_to_sf.get(&target_abs).copied()
    }

    /// Populates whole-program TypeScript diagnostics (`self.ts_diagnostics_cache` and
    /// `self.global_ts_diagnostics_cached`) AND `.ngtypecheck.ts` shim semantic diagnostics in a
    /// **single unified parallel `CheckerPool` pass** on `tc_prog` whenever no inline TCBs or
    /// `noLib` ambient shims altered user `.ts` semantics, falling back to two parallel
    /// `CheckerPool` batch passes (`self.program` + `tc_prog`) otherwise.
    fn populate_whole_program_diagnostics(
        &mut self,
        checked_files: &[P<SourceFile>],
    ) -> FxHashMap<AbsoluteFsPath, Vec<P<tsrs_ast::Diagnostic>>> {
        let mut shim_diag_map: FxHashMap<AbsoluteFsPath, Vec<P<tsrs_ast::Diagnostic>>> =
            FxHashMap::default();
        let Some(pipeline) = &self.pipeline else {
            return shim_diag_map;
        };

        let ttc = &*pipeline.layer5.template_type_checker;
        let tc_prog = ttc.get_type_check_program();
        let no_lib = self.options.ts_options.no_lib.is_true();
        let no_resolve = self.options.ts_options.no_resolve.is_true();
        let no_check = self.options.ts_options.no_check.is_true();
        let has_inlines = ttc.has_any_inline_type_check_blocks();

        // Collect shim files that still need semantic diagnostics on `tc_prog`.
        let mut shims_by_orig: FxHashMap<P<SourceFile>, Vec<(AbsoluteFsPath, P<SourceFile>)>> =
            FxHashMap::default();
        let mut needed_shim_count = 0usize;
        let mut seen_shims: FxHashSet<AbsoluteFsPath> = FxHashSet::default();
        for &orig_sf in checked_files {
            if self.ng_file_diagnostics_cache.contains_key(orig_sf.file_name()) {
                continue;
            }
            for shim_path in ttc.get_shim_paths_for_file(orig_sf) {
                if seen_shims.insert(shim_path.clone())
                    && let Some(shim_sf) = tc_prog.get_source_file(shim_path.as_str())
                {
                    needed_shim_count += 1;
                    shims_by_orig
                        .entry(orig_sf)
                        .or_default()
                        .push((shim_path, shim_sf));
                }
            }
        }

        // Collect uncached user `.ts` files.
        let uncached_orig: Vec<P<SourceFile>> = checked_files
            .iter()
            .copied()
            .filter(|sf| !self.ts_diagnostics_cache.contains_key(sf.file_name()))
            .collect();

        // Check whether every uncached user `.ts` file is present and unmodified in `tc_prog`.
        let can_unify = !has_inlines
            && !no_lib
            && !no_resolve
            && uncached_orig.iter().all(|&orig_sf| {
                tc_prog
                    .get_source_file_by_path(orig_sf.path())
                    .is_some_and(|tc_sf| tc_sf.text() == orig_sf.text())
            });

        let ctx = Context::default();

        if can_unify {
            // Map `tc_prog` SourceFile handles back to `self.program` SourceFile handles so
            // `NgDiagnostic.file` and `related_information[..].file` preserve exact identity.
            let mut tc_to_orig: FxHashMap<P<SourceFile>, P<SourceFile>> = FxHashMap::default();
            for &orig_sf in self.program.get_source_files() {
                if let Some(tc_sf) = tc_prog.get_source_file_by_path(orig_sf.path()) {
                    tc_to_orig.insert(tc_sf, orig_sf);
                }
            }

            // Interleave each `orig_sf`'s `tc_sf` immediately followed by its paired
            // `.ngtypecheck.ts` shim(s) so the same `tsrs` checker checks both back-to-back with
            // warm `symbolLinks`/`nodeLinks`!
            let mut batch_files: Vec<P<SourceFile>> =
                Vec::with_capacity(uncached_orig.len() + needed_shim_count);
            let mut orig_batch_entries: Vec<(P<SourceFile>, P<SourceFile>, usize)> =
                Vec::with_capacity(uncached_orig.len());
            let mut shim_batch_entries: Vec<(AbsoluteFsPath, usize)> =
                Vec::with_capacity(needed_shim_count);
            for &orig_sf in &uncached_orig {
                let tc_sf = tc_prog
                    .get_source_file_by_path(orig_sf.path())
                    .expect("verified above");
                let idx = batch_files.len();
                batch_files.push(tc_sf);
                orig_batch_entries.push((orig_sf, tc_sf, idx));
                if let Some(paired_shims) = shims_by_orig.remove(&orig_sf) {
                    for (shim_path, shim_sf) in paired_shims {
                        let s_idx = batch_files.len();
                        batch_files.push(shim_sf);
                        shim_batch_entries.push((shim_path, s_idx));
                    }
                }
            }

            for &orig_sf in checked_files {
                if let Some(rem_shims) = shims_by_orig.remove(&orig_sf) {
                    for (shim_path, shim_sf) in rem_shims {
                        let s_idx = batch_files.len();
                        batch_files.push(shim_sf);
                        shim_batch_entries.push((shim_path, s_idx));
                    }
                }
            }

            let mut collected: Vec<Vec<P<tsrs_ast::Diagnostic>>> =
                vec![Vec::new(); batch_files.len()];
            if !no_check && !batch_files.is_empty() {
                tc_prog.bind_source_files();
                if batch_files.len() <= 2 {
                    for (idx, &file) in batch_files.iter().enumerate() {
                        let sem = tc_prog.get_semantic_diagnostics(&ctx, Some(file));
                        collected[idx] = tsrs_compiler::sort_and_deduplicate_diagnostics(&sem);
                    }
                } else {
                    let slots: Vec<Mutex<Vec<P<tsrs_ast::Diagnostic>>>> = (0..batch_files.len())
                        .map(|_| Mutex::new(Vec::new()))
                        .collect();
                    tc_prog.for_each_checker_group(&ctx, &batch_files, |checker, idx, file| {
                        tsrs_ast::use_id_blocks();
                        let sem =
                            tc_prog.get_semantic_diagnostics_with_checker(&ctx, checker, file);
                        *slots[idx].lock().unwrap() =
                            tsrs_compiler::sort_and_deduplicate_diagnostics(&sem);
                    });
                    collected = slots
                        .into_iter()
                        .map(|m| m.into_inner().unwrap())
                        .collect();
                }
            } else if !batch_files.is_empty() {
                tc_prog.bind_source_files();
            }

            // Populate global TS diagnostics using `self.program` config/program metadata + `tc_prog`
            // global diagnostics so `self.program`'s `CheckerPool` never needs to spin up!
            if self.global_ts_diagnostics_cached.is_none() {
                let mut global_out = Vec::new();
                for d in self.program.get_config_file_parsing_diagnostics() {
                    let diag = NgDiagnostic::from_ts_diagnostic(d);
                    if !diag.flatten_message().contains("target=ES5") {
                        global_out.push(diag);
                    }
                }
                for d in self.program.get_program_diagnostics() {
                    let diag = NgDiagnostic::from_ts_diagnostic(d);
                    if !diag.flatten_message().contains("target=ES5") && diag.code != 5011 {
                        global_out.push(diag);
                    }
                }
                for d in tc_prog.get_global_diagnostics(&ctx) {
                    let mut diag = NgDiagnostic::from_ts_diagnostic(d);
                    remap_ng_diagnostic_files(&mut diag, &tc_to_orig);
                    global_out.push(diag);
                }
                self.global_ts_diagnostics_cached = Some(global_out);
            }

            for (orig_sf, tc_sf, idx) in orig_batch_entries {
                let mut diags = Vec::new();
                for d in self.program.get_syntactic_diagnostics(&ctx, Some(orig_sf)) {
                    diags.push(NgDiagnostic::from_ts_diagnostic(d));
                }
                for d in tc_prog.get_bind_diagnostics(&ctx, Some(tc_sf)) {
                    let mut ng_d = NgDiagnostic::from_ts_diagnostic(d);
                    remap_ng_diagnostic_files(&mut ng_d, &tc_to_orig);
                    diags.push(ng_d);
                }
                for &d in &collected[idx] {
                    let mut ng_d = NgDiagnostic::from_ts_diagnostic(d);
                    remap_ng_diagnostic_files(&mut ng_d, &tc_to_orig);
                    diags.push(ng_d);
                }
                self.ts_diagnostics_cache
                    .insert(orig_sf.file_name().to_owned(), diags);
            }

            for (shim_path, idx) in shim_batch_entries {
                shim_diag_map.insert(shim_path, std::mem::take(&mut collected[idx]));
            }

            return shim_diag_map;
        }

        // Fallback when inline TCBs, `noLib`, or `noResolve` are active: batch-check user files on
        // `self.program` in parallel, and batch-check `.ngtypecheck.ts` shims on `tc_prog` in parallel!
        let mut needed_shims: Vec<(AbsoluteFsPath, P<SourceFile>)> =
            Vec::with_capacity(needed_shim_count);
        for &orig_sf in checked_files {
            if let Some(paired) = shims_by_orig.remove(&orig_sf) {
                needed_shims.extend(paired);
            }
        }
        if !uncached_orig.is_empty() {
            let program = self.program;
            program.bind_source_files();
            let mut sem_per_file: Vec<Vec<P<tsrs_ast::Diagnostic>>> =
                vec![Vec::new(); uncached_orig.len()];
            if !no_check {
                let slots: Vec<Mutex<Vec<P<tsrs_ast::Diagnostic>>>> = (0..uncached_orig.len())
                    .map(|_| Mutex::new(Vec::new()))
                    .collect();
                program.for_each_checker_group(&ctx, &uncached_orig, |checker, idx, file| {
                    tsrs_ast::use_id_blocks();
                    let sem = program.get_semantic_diagnostics_with_checker(&ctx, checker, file);
                    *slots[idx].lock().unwrap() =
                        tsrs_compiler::sort_and_deduplicate_diagnostics(&sem);
                });
                sem_per_file = slots
                    .into_iter()
                    .map(|m| m.into_inner().unwrap())
                    .collect();
            }

            for (idx, orig_sf) in uncached_orig.into_iter().enumerate() {
                let mut diags = Vec::new();
                for d in program.get_syntactic_diagnostics(&ctx, Some(orig_sf)) {
                    diags.push(NgDiagnostic::from_ts_diagnostic(d));
                }
                for d in program.get_bind_diagnostics(&ctx, Some(orig_sf)) {
                    diags.push(NgDiagnostic::from_ts_diagnostic(d));
                }
                for &d in &sem_per_file[idx] {
                    if no_lib && d.code() == 2318 {
                        continue;
                    }
                    diags.push(NgDiagnostic::from_ts_diagnostic(d));
                }
                self.ts_diagnostics_cache
                    .insert(orig_sf.file_name().to_owned(), diags);
            }
        }

        if !no_check && !needed_shims.is_empty() {
            tc_prog.bind_source_files();
            let shim_sfs: Vec<P<SourceFile>> = needed_shims.iter().map(|(_, sf)| *sf).collect();
            let slots: Vec<Mutex<Vec<P<tsrs_ast::Diagnostic>>>> = (0..shim_sfs.len())
                .map(|_| Mutex::new(Vec::new()))
                .collect();
            tc_prog.for_each_checker_group(&ctx, &shim_sfs, |checker, idx, file| {
                tsrs_ast::use_id_blocks();
                let sem = tc_prog.get_semantic_diagnostics_with_checker(&ctx, checker, file);
                *slots[idx].lock().unwrap() =
                    tsrs_compiler::sort_and_deduplicate_diagnostics(&sem);
            });
            for ((shim_path, _), slot) in needed_shims.into_iter().zip(slots) {
                shim_diag_map.insert(shim_path, slot.into_inner().unwrap());
            }
        }

        shim_diag_map
    }

    fn collect_global_ts_diagnostics(&mut self) -> Vec<NgDiagnostic> {
        if let Some(cached) = &self.global_ts_diagnostics_cached {
            return cached.clone();
        }
        let ctx = Context::default();
        let mut out = Vec::new();
        for d in self.program.get_config_file_parsing_diagnostics() {
            let diag = NgDiagnostic::from_ts_diagnostic(d);
            if matches!(diag.code, 5090 | 5101 | 5102 | 5103 | 5107 | 5108)
                || diag.flatten_message().contains("target=ES5")
            {
                continue;
            }
            out.push(diag);
        }
        for d in self.program.get_program_diagnostics() {
            let diag = NgDiagnostic::from_ts_diagnostic(d);
            if matches!(diag.code, 5011 | 5090 | 5101 | 5102 | 5103 | 5107 | 5108)
                || diag.flatten_message().contains("target=ES5")
            {
                continue;
            }
            out.push(diag);
        }
        if !self.options.ts_options.no_lib.is_true() {
            for d in self.program.get_global_diagnostics(&ctx) {
                out.push(NgDiagnostic::from_ts_diagnostic(d));
            }
        }
        self.global_ts_diagnostics_cached = Some(out.clone());
        out
    }

    fn effective_compilation_mode(&self) -> CompilationMode {
        let emit_decl_only = self.options.ts_options.emit_declaration_only.is_true()
            && self.options.experimental_allow_emit_declaration_only;
        if self.is_core {
            CompilationMode::Full
        } else if emit_decl_only {
            CompilationMode::Local
        } else {
            self.options.compilation_mode
        }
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

        if self.effective_compilation_mode() != CompilationMode::Local {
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

/// Wraps unparenthesized function/arrow expressions inside `providers` / `viewProviders` metadata
/// in `ɵsetClassMetadata` calls when `annotateForClosureCompiler: true` (matching Angular's
/// `wrapFunctionExpressionsInParens` for Tsickle ASI safety).
fn wrap_closure_metadata_provider_functions(
    sf: P<SourceFile>,
    ctx: P<tsrs_printer::EmitContext>,
) -> P<SourceFile> {
    use tsrs_ast::{Kind, Node, NodeVisitorHooks, new_node_visitor};

    fn wrap_functions_rec(
        node: P<Node>,
        factory: &tsrs_ast::NodeFactory,
        ctx: P<tsrs_printer::EmitContext>,
    ) -> P<Node> {
        let factory_c = factory.clone();
        let visit_inner: tsrs_ast::VisitFn = Rc::new(move |visitor, cur| {
            if matches!(cur.kind(), Kind::FunctionExpression | Kind::ArrowFunction) {
                let visited = visitor
                    .visit_each_child(Some(cur))
                    .unwrap_or(cur);
                let paren = factory_c.new_parenthesized_expression(visited);
                ctx.set_original_ex(paren, cur, true);
                return Some(paren);
            }
            if cur.kind() == Kind::ParenthesizedExpression {
                let inner = cur.as_parenthesized_expression().expression();
                if matches!(inner.kind(), Kind::FunctionExpression | Kind::ArrowFunction) {
                    let visited_inner = visitor
                        .visit_each_child(Some(inner))
                        .unwrap_or(inner);
                    return Some(factory_c.update_parenthesized_expression(cur, visited_inner));
                }
            }
            visitor.visit_each_child(Some(cur))
        });
        let mut nv = new_node_visitor(Some(visit_inner), Some(factory.clone()), NodeVisitorHooks::default());
        nv.visit_node(Some(node)).unwrap_or(node)
    }

    let factory = ctx.factory.as_node_factory().clone();
    let factory_outer = factory.clone();
    let visit_outer: tsrs_ast::VisitFn = Rc::new(move |visitor, node| {
        if node.kind() == Kind::PropertyAssignment {
            let pa = node.as_property_assignment();
            let prop_name = pa.name().text();
            if prop_name == "providers" || prop_name == "viewProviders" {
                let wrapped_init = wrap_functions_rec(pa.initializer(), &factory_outer, ctx);
                if wrapped_init != pa.initializer() {
                    return Some(factory_outer.update_property_assignment(
                        node,
                        pa.modifiers(),
                        pa.name(),
                        pa.postfix_token(),
                        pa.type_(),
                        wrapped_init,
                    ));
                }
            }
        }
        visitor.visit_each_child(Some(node))
    });
    let mut nv = new_node_visitor(Some(visit_outer), Some(factory), NodeVisitorHooks::default());
    nv.visit_node(Some(sf.as_node()))
        .map_or(sf, |n| n.as_source_file_p())
}

fn remap_ng_diagnostic_files(
    diag: &mut NgDiagnostic,
    tc_to_orig: &FxHashMap<P<SourceFile>, P<SourceFile>>,
) {
    if let Some(f) = diag.file
        && let Some(&orig) = tc_to_orig.get(&f)
    {
        diag.file = Some(orig);
    }
    for rel in &mut diag.related_information {
        if let Some(rf) = rel.file
            && let Some(&orig) = tc_to_orig.get(&rf)
        {
            rel.file = Some(orig);
        }
    }
}

fn collect_program_const_enum_names(program: &Program) -> FxHashSet<&'static str> {
    use tsrs_ast::{Kind, ModifierFlags, Node};

    fn collect_rec(node: P<Node>, out: &mut FxHashSet<&'static str>) {
        match node.kind() {
            Kind::EnumDeclaration => {
                if tsrs_ast::has_syntactic_modifier(node, ModifierFlags::Const)
                    && let Some(name) = node.name()
                    && tsrs_ast::is_identifier(name)
                {
                    out.insert(name.text());
                }
            }
            // Do not descend into class/interface/type member lists (preserves lazy `.d.ts` lists!).
            Kind::SourceFile
            | Kind::ModuleDeclaration
            | Kind::ModuleBlock
            | Kind::Block
            | Kind::CaseBlock
            | Kind::CaseClause
            | Kind::DefaultClause => {
                node.for_each_child(&mut |child| {
                    collect_rec(child, out);
                    false
                });
            }
            _ => {}
        }
    }

    let mut out = FxHashSet::default();
    for &sf in program.get_source_files() {
        if program.is_source_file_default_library(sf.path()) {
            continue;
        }
        let text = sf.text();
        if !text.contains("const") || !text.contains("enum") {
            continue;
        }
        collect_rec(sf.as_node(), &mut out);
    }
    out
}

#[derive(Clone, Copy)]
struct SyntacticLowerPlan {
    fast_es2022_esm: bool,
    needs_es_tx: bool,
}

fn can_lower_sf_syntactically(
    transformed_sf: P<SourceFile>,
    ts_options: &CompilerOptions,
    const_enum_names: &FxHashSet<&'static str>,
) -> Option<SyntacticLowerPlan> {
    use tsrs_ast::{Kind, Node};
    use tsrs_core::{ModuleKind, ScriptTarget};

    #[allow(clippy::too_many_arguments)]
    fn inspect_node(
        node: P<Node>,
        parent_kind: Option<Kind>,
        imports: &FxHashSet<&str>,
        const_enum_names: &FxHashSet<&'static str>,
        has_decorator: &mut bool,
        has_ctor_param_prop: &mut bool,
        has_es_next_syntax: &mut bool,
    ) -> bool {
        let k = node.kind();
        if matches!(
            k,
            Kind::EnumDeclaration | Kind::ModuleDeclaration | Kind::ImportEqualsDeclaration
        ) {
            return true;
        }
        if k == Kind::PrivateIdentifier
            || (k == Kind::VariableDeclarationList
                && node.flags().intersects(tsrs_ast::NodeFlags::Using))
        {
            *has_es_next_syntax = true;
        }
        if k == Kind::Decorator {
            *has_decorator = true;
        }
        if let Some(mods) = node.modifiers() {
            for &m in mods.nodes() {
                let mk = m.kind();
                if mk == Kind::Decorator || mk == Kind::AccessorKeyword {
                    *has_decorator = true;
                } else if k == Kind::Parameter
                    && parent_kind == Some(Kind::Constructor)
                    && matches!(
                        mk,
                        Kind::PublicKeyword
                            | Kind::PrivateKeyword
                            | Kind::ProtectedKeyword
                            | Kind::ReadonlyKeyword
                            | Kind::OverrideKeyword
                    )
                {
                    *has_ctor_param_prop = true;
                }
            }
        }
        if !const_enum_names.is_empty()
            && (tsrs_ast::is_identifier(node) || tsrs_ast::is_string_literal(node))
            && const_enum_names.contains(node.text())
        {
            return true;
        }
        if !imports.is_empty()
            && matches!(
                k,
                Kind::Parameter | Kind::VariableDeclaration | Kind::BindingElement
            )
            && let Some(name) = node.name().filter(|&n| tsrs_ast::is_identifier(n))
            && imports.contains(name.text())
        {
            return true;
        }
        let mut found = false;
        node.for_each_child(&mut |child| {
            if inspect_node(
                child,
                Some(k),
                imports,
                const_enum_names,
                has_decorator,
                has_ctor_param_prop,
                has_es_next_syntax,
            ) {
                found = true;
                return true;
            }
            false
        });
        found
    }

    if ts_options.emit_decorator_metadata.is_true()
        || ts_options.verbatim_module_syntax.is_true()
        || tsrs_ast::is_in_js_file(Some(transformed_sf.as_node()))
    {
        return None;
    }

    let emit_module_kind = ts_options.get_emit_module_kind();
    if !matches!(
        emit_module_kind,
        ModuleKind::ES2015
            | ModuleKind::ES2020
            | ModuleKind::ES2022
            | ModuleKind::ES_NEXT
            | ModuleKind::PRESERVE
    ) {
        return None;
    }

    let mut imported_names: FxHashSet<&str> = FxHashSet::default();
    let mut has_esm_syntax = false;
    for &stmt in transformed_sf.statements().nodes() {
        if matches!(
            stmt.kind(),
            Kind::ExportDeclaration
                | Kind::ExportAssignment
                | Kind::ImportEqualsDeclaration
                | Kind::ModuleDeclaration
        ) {
            return None;
        }
        if stmt
            .modifiers()
            .is_some_and(|m| m.nodes().iter().any(|n| n.kind() == Kind::ExportKeyword))
        {
            has_esm_syntax = true;
        }
        if tsrs_ast::is_import_declaration(stmt) {
            has_esm_syntax = true;
            if let Some(clause) = stmt.as_import_declaration().import_clause() {
                let ic = clause.as_import_clause();
                if let Some(def) = ic.name() {
                    imported_names.insert(def.text());
                }
                if let Some(bindings) = ic.named_bindings() {
                    if tsrs_ast::is_named_imports(bindings) {
                        for &el in bindings.as_named_imports().elements().nodes() {
                            let spec = el.as_import_specifier();
                            let orig_name = spec
                                .property_name()
                                .unwrap_or_else(|| spec.name())
                                .text();
                            if !const_enum_names.is_empty() && const_enum_names.contains(orig_name)
                            {
                                return None;
                            }
                            imported_names.insert(spec.name().text());
                        }
                    } else if tsrs_ast::is_namespace_import(bindings) {
                        imported_names.insert(bindings.as_namespace_import().name().text());
                    }
                }
            }
        }
    }

    let mut has_decorator = false;
    let mut has_ctor_param_prop = false;
    let mut has_es_next_syntax = false;
    for &stmt in transformed_sf.statements().nodes() {
        if tsrs_ast::is_import_declaration(stmt) {
            continue;
        }
        if inspect_node(
            stmt,
            None,
            &imported_names,
            const_enum_names,
            &mut has_decorator,
            &mut has_ctor_param_prop,
            &mut has_es_next_syntax,
        ) {
            return None;
        }
    }

    let fast_es2022_esm = ts_options.get_emit_script_target() >= ScriptTarget::ES2022
        && !ts_options.use_define_for_class_fields.is_false()
        && matches!(
            emit_module_kind,
            ModuleKind::ES2015 | ModuleKind::ES2020 | ModuleKind::ES2022 | ModuleKind::ES_NEXT
        )
        && has_esm_syntax
        && !has_decorator
        && !has_ctor_param_prop;
    let needs_es_tx = !fast_es2022_esm || has_es_next_syntax;

    Some(SyntacticLowerPlan {
        fast_es2022_esm,
        needs_es_tx,
    })
}

fn lower_user_sf_fast_es2022(
    program: &'static Program,
    stripped_user_sf: P<SourceFile>,
    ts_options: P<CompilerOptions>,
    emit_ctx: P<tsrs_printer::EmitContext>,
    needs_es_tx: bool,
    pre_comments: Option<
        &crate::translator::typescript_ast_factory::RecordedSyntheticComments,
    >,
) -> P<SourceFile> {
    use tsrs_ast::Node;
    use tsrs_transformers::{ReferenceResolverRef, TransformOptions, tstransforms};

    let reference_resolver = ReferenceResolverRef::Plain(tsrs_binder::new_reference_resolver(
        ts_options,
        tsrs_binder::ReferenceResolverHooks::<()>::default(),
    ));

    let tx_opts = TransformOptions {
        context: emit_ctx,
        compiler_options: ts_options,
        resolver: reference_resolver,
        emit_resolver: None,
        get_emit_module_format_of_file: Rc::new(move |file| {
            let orig_file = emit_ctx
                .most_original(Some(file.as_node()))
                .filter(|&n| tsrs_ast::is_source_file(n))
                .map_or(file, |n| n.as_source_file_p());
            program.get_emit_module_format_of_file(orig_file)
        }),
        content_mapper_extension_rewrites:
            tsrs_tsoptions::outputpaths::OutputPathsHost::content_mapper_extension_rewrites(
                program,
            ),
        content_mapper_extension_for_file_name: Some(Rc::new(move |file_name| {
            program.content_mapper_extension_for_file_name(file_name)
        })),
        use_case_sensitive_file_names: program.use_case_sensitive_file_names(),
    };

    let mut current = stripped_user_sf;
    if let Some(type_eraser) = tstransforms::new_type_eraser_transformer(&tx_opts) {
        current = type_eraser.transform_source_file(current);
    }
    if needs_es_tx
        && let Some(es_tx) = tsrs_transformers::estransforms::get_es_transformer(&tx_opts)
    {
        current = es_tx.transform_source_file(current);
    }

    if let Some(recorded) = pre_comments.filter(|r| !r.is_empty()) {
        fn restore_pre_comments(
            node: P<Node>,
            ctx: P<tsrs_printer::EmitContext>,
            recorded: &crate::translator::typescript_ast_factory::RecordedSyntheticComments,
        ) {
            if !recorded.contains_key(&node) {
                let mut cur = ctx.original(node);
                while let Some(orig) = cur {
                    if orig != node
                        && orig.kind() == node.kind()
                        && orig.pos() < 0.into()
                        && let Some(entries) = recorded.get(&orig)
                    {
                        for (kind, text, trailing_nl) in entries {
                            ctx.add_synthetic_leading_comment(node, *kind, text, *trailing_nl);
                        }
                        break;
                    }
                    cur = ctx.original(orig);
                }
            }
            node.for_each_child(&mut |child| {
                restore_pre_comments(child, ctx, recorded);
                false
            });
        }
        restore_pre_comments(current.as_node(), emit_ctx, recorded);
    }

    current
}

/// Zero-checker syntactic TypeScript -> JavaScript lowering (`type_eraser` -> `runtime_syntax` ->
/// `legacy_decorators` -> `estransforms` -> `use_strict` -> `moduletransforms` ->
/// `elide_unused_imports_syntactic`) running across all Rayon worker threads without acquiring any
/// `tsrs_checker::Checker`!
fn lower_transformed_sf_syntactic(
    program: &'static Program,
    transformed_sf: P<SourceFile>,
    ts_options: P<CompilerOptions>,
    emit_ctx: P<tsrs_printer::EmitContext>,
    plan: SyntacticLowerPlan,
) -> P<SourceFile> {
    use tsrs_core::ModuleKind;
    use tsrs_transformers::{ReferenceResolverRef, TransformOptions, tstransforms};

    let reference_resolver = ReferenceResolverRef::Plain(tsrs_binder::new_reference_resolver(
        ts_options,
        tsrs_binder::ReferenceResolverHooks::<()>::default(),
    ));

    let tx_opts = TransformOptions {
        context: emit_ctx,
        compiler_options: ts_options,
        resolver: reference_resolver,
        emit_resolver: None,
        get_emit_module_format_of_file: Rc::new(move |file| {
            let orig_file = emit_ctx
                .most_original(Some(file.as_node()))
                .filter(|&n| tsrs_ast::is_source_file(n))
                .map_or(file, |n| n.as_source_file_p());
            program.get_emit_module_format_of_file(orig_file)
        }),
        content_mapper_extension_rewrites:
            tsrs_tsoptions::outputpaths::OutputPathsHost::content_mapper_extension_rewrites(
                program,
            ),
        content_mapper_extension_for_file_name: Some(Rc::new(move |file_name| {
            program.content_mapper_extension_for_file_name(file_name)
        })),
        use_case_sensitive_file_names: program.use_case_sensitive_file_names(),
    };

    let mut tx: Vec<P<tsrs_transformers::Transformer>> = Vec::with_capacity(6);
    tx.extend(tstransforms::new_type_eraser_transformer(&tx_opts));
    if !plan.fast_es2022_esm {
        tx.extend(tstransforms::new_runtime_syntax_transformer(&tx_opts));
        if ts_options.experimental_decorators.is_true() {
            tx.extend(tstransforms::new_legacy_decorators_transformer(&tx_opts));
        }
    }
    if plan.needs_es_tx
        && let Some(es_tx) = tsrs_transformers::estransforms::get_es_transformer(&tx_opts)
    {
        tx.push(es_tx);
    }
    if !plan.fast_es2022_esm {
        tx.extend(tsrs_transformers::estransforms::new_use_strict_transformer(&tx_opts));
        let module_tx = match ts_options.get_emit_module_kind() {
            ModuleKind::PRESERVE => {
                tsrs_transformers::moduletransforms::new_es_module_transformer(&tx_opts)
            }
            _ => tsrs_transformers::moduletransforms::new_implied_module_transformer(&tx_opts),
        };
        tx.extend(module_tx);
    }

    let mut current = transformed_sf;
    for transformer in tx {
        current = transformer.transform_source_file(current);
    }
    elide_unused_imports_syntactic(current, emit_ctx)
}

/// Lowers an Ivy-transformed `SourceFile` to JavaScript AST using an already-acquired `Checker`
/// (allowing grouped parallel execution across `Program::for_each_checker_group`).
fn lower_transformed_sf_with_checker(
    program: &'static Program,
    checker: &mut tsrs_checker::Checker,
    transformed_sf: P<SourceFile>,
    ts_options: P<CompilerOptions>,
    emit_ctx: P<tsrs_printer::EmitContext>,
) -> P<SourceFile> {
    use tsrs_core::ModuleKind;
    use tsrs_transformers::{ReferenceResolverRef, TransformOptions, tstransforms};

    let emit_resolver = checker.new_emit_resolver(emit_ctx);
    let checker_slot = P::new(tsrs_checker::CheckerSlot::default());
    let resolver = tsrs_transformers::Resolver::new(emit_resolver, checker_slot);

    checker_slot.lend(checker, || {
        let import_elision_enabled = !ts_options.verbatim_module_syntax.is_true()
            && !tsrs_ast::is_in_js_file(Some(transformed_sf.as_node()));

        let tx_opts = TransformOptions {
            context: emit_ctx,
            compiler_options: ts_options,
            resolver: ReferenceResolverRef::Emit(resolver),
            emit_resolver: Some(resolver),
            get_emit_module_format_of_file: Rc::new(move |file| {
                let orig_file = emit_ctx
                    .most_original(Some(file.as_node()))
                    .filter(|&n| tsrs_ast::is_source_file(n))
                    .map_or(file, |n| n.as_source_file_p());
                program.get_emit_module_format_of_file(orig_file)
            }),
            content_mapper_extension_rewrites:
                tsrs_tsoptions::outputpaths::OutputPathsHost::content_mapper_extension_rewrites(
                    program,
                ),
            content_mapper_extension_for_file_name: Some(Rc::new(move |file_name| {
                program.content_mapper_extension_for_file_name(file_name)
            })),
            use_case_sensitive_file_names: program.use_case_sensitive_file_names(),
        };

        let mut tx: Vec<P<tsrs_transformers::Transformer>> = Vec::new();
        if ts_options.emit_decorator_metadata.is_true() {
            tx.extend(tstransforms::new_metadata_transformer(&tx_opts));
        }
        tx.extend(tstransforms::new_type_eraser_transformer(&tx_opts));
        if import_elision_enabled {
            tx.extend(tstransforms::new_import_elision_transformer(&tx_opts));
        }
        tx.extend(tstransforms::new_runtime_syntax_transformer(&tx_opts));
        if ts_options.experimental_decorators.is_true() {
            tx.extend(tstransforms::new_legacy_decorators_transformer(&tx_opts));
        }
        if let Some(es_tx) = tsrs_transformers::estransforms::get_es_transformer(&tx_opts) {
            tx.push(es_tx);
        }
        tx.extend(tsrs_transformers::estransforms::new_use_strict_transformer(&tx_opts));
        let module_tx = match ts_options.get_emit_module_kind() {
            ModuleKind::PRESERVE => {
                tsrs_transformers::moduletransforms::new_es_module_transformer(&tx_opts)
            }
            ModuleKind::ES_NEXT
            | ModuleKind::ES2022
            | ModuleKind::ES2020
            | ModuleKind::ES2015
            | ModuleKind::NODE20
            | ModuleKind::NODE18
            | ModuleKind::NODE16
            | ModuleKind::NODE_NEXT
            | ModuleKind::COMMON_JS => {
                tsrs_transformers::moduletransforms::new_implied_module_transformer(&tx_opts)
            }
            _ => tsrs_transformers::moduletransforms::new_common_js_module_transformer(&tx_opts),
        };
        tx.extend(module_tx);
        if !ts_options.get_isolated_modules() {
            tx.extend(tsrs_transformers::inliners::new_const_enum_inlining_transformer(
                &tx_opts,
            ));
        }

        let mut current = transformed_sf;
        for transformer in tx {
            current = transformer.transform_source_file(current);
        }
        if !ts_options.emit_decorator_metadata.is_true() {
            current = elide_unused_imports_syntactic(current, emit_ctx);
        }
        current
    })
}

/// Restores synthetic `/*@__PURE__*/`, `/** @pureOrBreakMyCode */`, and `/** @nocollapse */`
/// comments on `js_sf` and prints final JavaScript text (plus an optional AST-accurate VLQ
/// Source Map v3 JSON string when `sourceMap` or `inlineSourceMap` is enabled).
#[allow(clippy::too_many_arguments)]
fn print_lowered_js_with_comments(
    orig_sf: P<SourceFile>,
    js_out_path: &str,
    transformed_sf: P<SourceFile>,
    js_sf: P<SourceFile>,
    ts_options: P<CompilerOptions>,
    emit_ctx: P<tsrs_printer::EmitContext>,
    is_closure: bool,
    enable_i18n_legacy_message_id_format: bool,
    raw_overrides: &[(String, String)],
    recorded_comments: Option<
        &crate::translator::typescript_ast_factory::RecordedSyntheticComments,
    >,
    suppress_synthetic_ivy_ts_maps: bool,
    external_sources: Option<
        &crate::translator::typescript_ast_factory::RecordedExternalSources,
    >,
) -> (String, Option<String>) {
    use tsrs_ast::{Kind, Node};
    use tsrs_printer::{PrintHandlers, PrinterOptions, new_printer};

    #[allow(clippy::items_after_statements)]
    fn restore_recorded_comments_fast(
        node: P<Node>,
        ctx: P<tsrs_printer::EmitContext>,
        is_closure: bool,
        recorded: &crate::translator::typescript_ast_factory::RecordedSyntheticComments,
    ) {
        if !recorded.contains_key(&node) {
            if matches!(
                node.kind(),
                Kind::CallExpression | Kind::ExpressionStatement | Kind::ReturnStatement
            ) {
                let mut cur = ctx.original(node);
                while let Some(orig) = cur {
                    if orig != node
                        && orig.kind() == node.kind()
                        && orig.pos() < 0.into()
                        && let Some(entries) = recorded.get(&orig)
                    {
                        let matched_tag = entries.iter().find_map(|(_, text, _)| {
                            if node.kind() == Kind::CallExpression && text == "@__PURE__" {
                                Some("@__PURE__")
                            } else if node.kind() == Kind::CallExpression
                                && text == "* @pureOrBreakMyCode "
                            {
                                Some("* @pureOrBreakMyCode ")
                            } else if text == " @ts-ignore " {
                                Some(" @ts-ignore ")
                            } else {
                                None
                            }
                        });
                        if let Some(tag) = matched_tag {
                            let trailing_nl =
                                node.kind() != Kind::CallExpression && tag == " @ts-ignore ";
                            ctx.add_synthetic_leading_comment(
                                node,
                                Kind::MultiLineCommentTrivia,
                                tag,
                                trailing_nl,
                            );
                            break;
                        }
                    }
                    cur = ctx.original(orig);
                }
            }
            if is_closure
                && matches!(node.kind(), Kind::PropertyDeclaration | Kind::ExpressionStatement)
            {
                let mut cur = ctx.original(node);
                while let Some(orig) = cur {
                    if orig != node
                        && matches!(
                            orig.kind(),
                            Kind::PropertyDeclaration | Kind::ExpressionStatement
                        )
                        && orig.pos() < 0.into()
                        && let Some(entries) = recorded.get(&orig)
                        && entries.iter().any(|(_, text, _)| text == "* @nocollapse ")
                    {
                        ctx.add_synthetic_leading_comment(
                            node,
                            Kind::MultiLineCommentTrivia,
                            "* @nocollapse ",
                            false,
                        );
                        break;
                    }
                    cur = ctx.original(orig);
                }
            }
        }

        node.for_each_child(&mut |child| {
            restore_recorded_comments_fast(child, ctx, is_closure, recorded);
            false
        });
    }

    #[allow(clippy::items_after_statements)]
    fn restore_comments_rec(
        node: P<Node>,
        transformed_sf: P<SourceFile>,
        js_sf: P<SourceFile>,
        ctx: P<tsrs_printer::EmitContext>,
        is_closure: bool,
        probe: &mut tsrs_printer::Printer,
        pure_cache: &mut FxHashMap<P<Node>, Option<&'static str>>,
        nocollapse_cache: &mut FxHashMap<P<Node>, bool>,
    ) {
        if matches!(
            node.kind(),
            Kind::CallExpression | Kind::ExpressionStatement | Kind::ReturnStatement
        ) {
            let mut cur = ctx.original(node);
            while let Some(orig) = cur {
                if orig != node && orig.kind() == node.kind() && orig.pos() < 0.into() {
                    let pure_tag = *pure_cache.entry(orig).or_insert_with(|| {
                        let s = probe.emit(orig, Some(transformed_sf));
                        let trimmed = s.trim_start();
                        if node.kind() == Kind::CallExpression && trimmed.starts_with("/*@__PURE__*/") {
                            Some("@__PURE__")
                        } else if node.kind() == Kind::CallExpression
                            && trimmed.starts_with("/** @pureOrBreakMyCode */")
                        {
                            Some("* @pureOrBreakMyCode ")
                        } else if trimmed.starts_with("/* @ts-ignore */") {
                            Some(" @ts-ignore ")
                        } else {
                            None
                        }
                    });
                    if let Some(tag) = pure_tag {
                        let cur_printed = probe.emit(node, Some(js_sf));
                        let cur_trimmed = cur_printed.trim_start();
                        if !cur_trimmed.starts_with("/*@__PURE__*/")
                            && !cur_trimmed.starts_with("/** @pureOrBreakMyCode */")
                            && !cur_trimmed.starts_with("/* @ts-ignore */")
                        {
                            let trailing_nl =
                                node.kind() != Kind::CallExpression && tag == " @ts-ignore ";
                            ctx.add_synthetic_leading_comment(
                                node,
                                Kind::MultiLineCommentTrivia,
                                tag,
                                trailing_nl,
                            );
                        }
                        break;
                    }
                }
                cur = ctx.original(orig);
            }
        }
        if is_closure
            && matches!(node.kind(), Kind::PropertyDeclaration | Kind::ExpressionStatement)
        {
            let mut cur = ctx.original(node);
            while let Some(orig) = cur {
                if orig != node
                    && matches!(orig.kind(), Kind::PropertyDeclaration | Kind::ExpressionStatement)
                    && orig.pos() < 0.into()
                {
                    let had_nocollapse = *nocollapse_cache.entry(orig).or_insert_with(|| {
                        probe
                            .emit(orig, Some(transformed_sf))
                            .trim_start()
                            .starts_with("/** @nocollapse */")
                    });
                    if had_nocollapse {
                        let cur_printed = probe.emit(node, Some(js_sf));
                        if !cur_printed.trim_start().starts_with("/** @nocollapse */") {
                            ctx.add_synthetic_leading_comment(
                                node,
                                Kind::MultiLineCommentTrivia,
                                "* @nocollapse ",
                                false,
                            );
                        }
                        break;
                    }
                }
                cur = ctx.original(orig);
            }
        }

        node.for_each_child(&mut |child| {
            restore_comments_rec(
                child,
                transformed_sf,
                js_sf,
                ctx,
                is_closure,
                probe,
                pure_cache,
                nocollapse_cache,
            );
            false
        });
    }

    let printer_opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        target: ts_options.target,
        ..PrinterOptions::default()
    };

    if let Some(recorded) = recorded_comments {
        if !recorded.is_empty() {
            restore_recorded_comments_fast(js_sf.as_node(), emit_ctx, is_closure, recorded);
        }
    } else {
        let mut probe_printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_ctx));
        let mut pure_cache: FxHashMap<P<Node>, Option<&'static str>> = FxHashMap::default();
        let mut nocollapse_cache: FxHashMap<P<Node>, bool> = FxHashMap::default();

        restore_comments_rec(
            js_sf.as_node(),
            transformed_sf,
            js_sf,
            emit_ctx,
            is_closure,
            &mut probe_printer,
            &mut pure_cache,
            &mut nocollapse_cache,
        );
    }

    let want_source_map =
        ts_options.source_map.is_true() || ts_options.inline_source_map.is_true();
    let (mut printed, map_json) = if want_source_map {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;
        use tsrs_printer::SourceMapSource;
        use tsrs_sourcemap::Source as _;

        let sm_scratch = tsrs_core::arena::Region::new_scratch(4 << 10);
        let _sm_guard = sm_scratch.enter_scratch();

        let out_dir = std::path::Path::new(js_out_path)
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("");
        let file_basename = std::path::Path::new(js_out_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(js_out_path);
        let mut sm_gen = tsrs_sourcemap::new_generator(
            file_basename,
            "",
            out_dir,
            tsrs_core::tspath::ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: out_dir.to_owned(),
            },
        );
        let src_idx = sm_gen.add_source(orig_sf.file_name());
        let _ = sm_gen.set_source_content(src_idx, orig_sf.text());

        let mut arena_ext_by_url: FxHashMap<
            String,
            P<crate::translator::ExternalSourceMapSource>,
        > = FxHashMap::default();
        let mut node_ext_map: FxHashMap<
            P<Node>,
            P<crate::translator::ExternalSourceMapSource>,
        > = FxHashMap::default();
        if let Some(ext_map) = external_sources {
            for (&node, arc_src) in ext_map {
                if arc_src.file_name() == orig_sf.file_name() {
                    continue;
                }
                let p_src = *arena_ext_by_url
                    .entry(arc_src.file_name().to_owned())
                    .or_insert_with(|| {
                        let ext_idx = sm_gen.add_source(arc_src.file_name());
                        let _ = sm_gen.set_source_content(ext_idx, arc_src.text());
                        P::new((**arc_src).clone())
                    });
                node_ext_map.insert(node, p_src);
            }
        }

        let mut synthetic_top_stmts: FxHashSet<P<Node>> = FxHashSet::default();
        let mut stripped_decorator_spans: Vec<(u32, u32)> = Vec::new();
        if suppress_synthetic_ivy_ts_maps {
            for &stmt in js_sf.statements().nodes() {
                if tsrs_ast::is_class_declaration(stmt) {
                    emit_ctx.add_emit_flags(
                        stmt,
                        tsrs_printer::EmitFlags::NoTrailingSourceMap
                            | tsrs_printer::EmitFlags::NoTokenTrailingSourceMaps,
                    );
                }
                if matches!(stmt.kind(), Kind::VariableStatement | Kind::ExpressionStatement) {
                    let most_orig = emit_ctx.most_original(Some(stmt)).unwrap_or(stmt);
                    if stmt.pos() < 0.into() && most_orig.pos() < 0.into() {
                        synthetic_top_stmts.insert(stmt);
                    }
                }
            }
            let orig_bytes = orig_sf.text().as_bytes();
            for &orig_stmt in orig_sf.statements().nodes() {
                if !tsrs_ast::is_class_declaration(orig_stmt) {
                    continue;
                }
                let mods = orig_stmt.modifier_nodes();
                let Some(max_dec_end) = mods
                    .iter()
                    .filter(|&&m| tsrs_ast::is_decorator(m))
                    .filter_map(|m| m.end().source_offset())
                    .max()
                else {
                    continue;
                };
                let Some(cls_start) = orig_stmt.pos().source_offset() else {
                    continue;
                };
                let cls_end = orig_stmt.end().source_offset().unwrap_or(max_dec_end);
                let mut after_dec = max_dec_end as usize;
                let limit = (cls_end as usize).min(orig_bytes.len());
                while after_dec < limit && orig_bytes[after_dec].is_ascii_whitespace() {
                    after_dec += 1;
                }
                if let Ok(after_u32) = u32::try_from(after_dec)
                    && after_u32 > cls_start
                {
                    stripped_decorator_spans.push((cls_start, after_u32));
                }
            }
        }

        let orig_text = orig_sf.text();
        let orig_text_len = orig_text.len();
        let orig_line_starts = tsrs_core::compute_ecma_line_starts(orig_text);
        let orig_code_lines = compute_ts_code_lines(orig_text, orig_line_starts.len());

        let active_ext_stack: Rc<
            RefCell<Vec<Option<P<crate::translator::ExternalSourceMapSource>>>>,
        > = Rc::new(RefCell::new(Vec::new()));
        let ivy_suppress_stack: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(Vec::new()));
        let ivy_suppress_depth: Rc<Cell<usize>> = Rc::new(Cell::new(0));

        let ext_before = Rc::clone(&active_ext_stack);
        let ext_after = Rc::clone(&active_ext_stack);
        let ext_mapper = Rc::clone(&active_ext_stack);
        let sup_before = Rc::clone(&ivy_suppress_stack);
        let sup_after = Rc::clone(&ivy_suppress_stack);
        let depth_before = Rc::clone(&ivy_suppress_depth);
        let depth_after = Rc::clone(&ivy_suppress_depth);
        let depth_mapper = Rc::clone(&ivy_suppress_depth);

        let handlers = PrintHandlers {
            on_before_emit_node: Some(Box::new(move |opt_node| {
                let ext_hit = opt_node.and_then(|mut cur| {
                    if node_ext_map.is_empty() {
                        return None;
                    }
                    loop {
                        if let Some(&src) = node_ext_map.get(&cur) {
                            return Some(src);
                        }
                        match emit_ctx.original(cur) {
                            Some(orig) if orig != cur => cur = orig,
                            _ => return None,
                        }
                    }
                });
                ext_before.borrow_mut().push(ext_hit);

                let is_suppressed = suppress_synthetic_ivy_ts_maps
                    && opt_node.is_some_and(|n| {
                        synthetic_top_stmts.contains(&n) || is_synthetic_ivy_def_node(n)
                    });
                sup_before.borrow_mut().push(is_suppressed);
                if is_suppressed {
                    depth_before.set(depth_before.get() + 1);
                }
            })),
            on_after_emit_node: Some(Box::new(move |_| {
                let _ = ext_after.borrow_mut().pop();
                if sup_after.borrow_mut().pop() == Some(true) {
                    depth_after.set(depth_after.get().saturating_sub(1));
                }
            })),
            map_source_position: Some(Box::new(move |default_source: SourceMapSource, mut pos: u32| {
                if let Some(ext_src) = ext_mapper.borrow().iter().rev().find_map(|e| *e) {
                    let dyn_src: SourceMapSource = ext_src.get();
                    return Some((dyn_src, pos));
                }
                if depth_mapper.get() > 0 {
                    return None;
                }
                if (pos as usize) >= orig_text_len {
                    return None;
                }
                for &(dec_start, after_dec) in &stripped_decorator_spans {
                    if pos >= dec_start && pos < after_dec {
                        pos = after_dec;
                        break;
                    }
                }
                if (pos as usize) >= orig_text_len {
                    return None;
                }
                let (line, _) = tsrs_core::position_to_line_and_byte_offset(pos, &orig_line_starts);
                if !orig_code_lines.get(line as usize).copied().unwrap_or(false) {
                    return None;
                }
                Some((default_source, pos))
            })),
            ..PrintHandlers::default()
        };

        let mut writer = tsrs_printer::new_text_writer("\n", 0);
        let mut printer = new_printer(printer_opts, handlers, Some(emit_ctx));
        printer.write(
            js_sf.as_node(),
            Some(js_sf),
            &mut *writer,
            Some(&mut sm_gen),
        );
        let tsrs_raw = sm_gen.raw_source_map();
        let raw_map = crate::sourcemaps::RawSourceMap {
            version: tsrs_raw.version,
            file: (!tsrs_raw.file.is_empty()).then_some(tsrs_raw.file),
            source_root: None,
            sources: tsrs_raw.sources,
            names: tsrs_raw.names,
            sources_content: tsrs_raw.sources_content,
            mappings: tsrs_raw.mappings,
        };
        (writer.string(), Some(raw_map.to_json()))
    } else {
        let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_ctx));
        (printer.emit_source_file(js_sf), None)
    };
    if !raw_overrides.is_empty() {
        printed = crate::translator::typescript_ast_factory::apply_raw_template_overrides_list(
            printed,
            raw_overrides,
        );
    } else {
        printed = crate::translator::typescript_ast_factory::apply_raw_template_overrides(printed);
    }
    printed = unalias_synthetic_ivy_class_self_refs(printed);
    if !enable_i18n_legacy_message_id_format && printed.contains('\u{241F}') {
        printed = strip_spurious_legacy_i18n_ids(&printed);
    }
    if printed.as_bytes().iter().any(|&b| b >= 0xEF)
        && printed.chars().any(|c| c == '\u{FFFD}' || c > '\u{FFFF}')
    {
        printed = escape_replacement_and_astral_chars(&printed);
    }
    if ts_options.target == tsrs_core::ScriptTarget::ES5 {
        printed = downlevel_es5_compat(printed);
    }
    (printed, map_json)
}

/// Emits JavaScript from an Ivy-transformed `SourceFile` backed by `program`'s `EmitResolver`
/// (supporting TypeScript `enum`s, `emitDecoratorMetadata`, and module lowering) while preserving
/// synthetic leading `/*@__PURE__*/`, `/** @pureOrBreakMyCode */`, and `/** @nocollapse */`
/// comments across `tsrs_transformers` AST node updates!
#[allow(clippy::too_many_arguments)]
fn emit_js_with_program_and_comments(
    program: &'static Program,
    orig_sf: P<SourceFile>,
    js_out_path: &str,
    transformed_sf: P<SourceFile>,
    ts_options: P<CompilerOptions>,
    emit_ctx: P<tsrs_printer::EmitContext>,
    is_closure: bool,
    enable_i18n_legacy_message_id_format: bool,
    raw_overrides: &[(String, String)],
    recorded_comments: Option<
        &crate::translator::typescript_ast_factory::RecordedSyntheticComments,
    >,
    suppress_synthetic_ivy_ts_maps: bool,
    external_sources: Option<
        &crate::translator::typescript_ast_factory::RecordedExternalSources,
    >,
) -> (String, Option<String>) {
    let js_sf = {
        let mut checker_handle = program.get_type_checker(&Context::default());
        lower_transformed_sf_with_checker(
            program,
            &mut checker_handle,
            transformed_sf,
            ts_options,
            emit_ctx,
        )
    };
    print_lowered_js_with_comments(
        orig_sf,
        js_out_path,
        transformed_sf,
        js_sf,
        ts_options,
        emit_ctx,
        is_closure,
        enable_i18n_legacy_message_id_format,
        raw_overrides,
        recorded_comments,
        suppress_synthetic_ivy_ts_maps,
        external_sources,
    )
}

fn is_synthetic_ivy_def_node(node: P<tsrs_ast::Node>) -> bool {
    use tsrs_ast::Kind;
    match node.kind() {
        Kind::PropertyDeclaration => {
            let name = node.as_property_declaration().name();
            if matches!(name.kind(), Kind::Identifier | Kind::StringLiteral) {
                let text = name.text();
                return text.starts_with('ɵ')
                    || text.starts_with("ngAcceptInputType_")
                    || text == "ngSkipHydration";
            }
            false
        }
        Kind::BinaryExpression => {
            let bin = node.as_binary_expression();
            if bin.operator_token().kind() == Kind::EqualsToken
                && bin.left().kind() == Kind::PropertyAccessExpression
            {
                let prop_name = bin.left().as_property_access_expression().name();
                if prop_name.kind() == Kind::Identifier {
                    let text = prop_name.text();
                    return text.starts_with('ɵ') || text.starts_with("ngAcceptInputType_");
                }
            }
            false
        }
        _ => false,
    }
}

/// Computes a boolean mask indexed by 0-based ECMA line number where `true` means the line
/// contains at least one non-whitespace token outside `//` and `/* ... */` comments.
fn compute_ts_code_lines(text: &str, line_count: usize) -> Vec<bool> {
    let mut code_lines = vec![false; line_count.max(1)];
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut line = 0usize;
    let mut in_block_comment = false;

    while i < len {
        let b = bytes[i];
        if in_block_comment {
            if b == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                in_block_comment = false;
                i += 2;
                continue;
            }
            if b == b'\r' {
                line += 1;
                if i + 1 < len && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if b == b'\n' {
                line += 1;
            }
            i += 1;
            continue;
        }

        match b {
            b' ' | b'\t' | b'\x0B' | b'\x0C' => {
                i += 1;
            }
            b'\r' => {
                line += 1;
                if i + 1 < len && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                i += 2;
                while i < len && bytes[i] != b'\r' && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                in_block_comment = true;
                i += 2;
            }
            b'\'' | b'"' | b'`' => {
                let quote = b;
                if line < code_lines.len() {
                    code_lines[line] = true;
                }
                i += 1;
                while i < len {
                    let c = bytes[i];
                    if c == b'\\' {
                        i += 2;
                        continue;
                    }
                    if c == b'\r' {
                        line += 1;
                        if i + 1 < len && bytes[i + 1] == b'\n' {
                            i += 2;
                        } else {
                            i += 1;
                        }
                        if quote == b'`' && line < code_lines.len() {
                            code_lines[line] = true;
                        }
                        continue;
                    }
                    if c == b'\n' {
                        line += 1;
                        i += 1;
                        if quote == b'`' && line < code_lines.len() {
                            code_lines[line] = true;
                        }
                        continue;
                    }
                    i += 1;
                    if c == quote {
                        break;
                    }
                }
            }
            _ => {
                if line < code_lines.len() {
                    code_lines[line] = true;
                }
                i += 1;
            }
        }
    }

    code_lines
}

/// Strips spurious `\u{241F}<legacyId>` suffixes from `$localize` metadata blocks when
/// `enableI18nLegacyMessageIdFormat: false`.
fn strip_spurious_legacy_i18n_ids(js: &str) -> String {
    const SEP: char = '\u{241F}';
    let mut out = String::with_capacity(js.len());
    let mut rest = js;
    while let Some(sep_idx) = rest.find(SEP) {
        // Check if this `\u{241F}` is inside a `$localize` `:...␟...:...` metadata header.
        // Walk backwards to find the opening `:` after `` ` `` (or `${...}:...`).
        let before = &rest[..sep_idx];
        let after_sep = &rest[sep_idx + SEP.len_utf8()..];
        if let Some(colon_end_rel) = after_sep.find(':') {
            let legacy_tail = &after_sep[..colon_end_rel];
            let valid_legacy = !legacy_tail.is_empty()
                && legacy_tail
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || c == SEP);
            if valid_legacy {
                if let Some(stripped_before) = before.strip_suffix("$localize `:")
                    .or_else(|| before.strip_suffix("$localize`:"))
                {
                    let prefix_backtick = if before.ends_with("$localize `:") {
                        "$localize `"
                    } else {
                        "$localize`"
                    };
                    out.push_str(stripped_before);
                    out.push_str(prefix_backtick);
                    rest = &after_sep[colon_end_rel + 1..];
                    continue;
                }
                out.push_str(before);
                rest = &after_sep[colon_end_rel..];
                continue;
            }
        }
        out.push_str(before);
        out.push(SEP);
        rest = after_sep;
    }
    out.push_str(rest);
    out
}

/// Escapes `U+FFFD` (`\uFFFD`, used in Angular i18n placeholder values) and supplementary-plane
/// astral characters (`c > U+FFFF`, encoded as UTF-16 surrogate pairs `\uXXXX\uYYYY`) to match
/// TypeScript's JS string literal emitter while keeping BMP identifiers like `ɵ` unescaped.
fn escape_replacement_and_astral_chars(js: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(js.len() + 32);
    for ch in js.chars() {
        if ch == '\u{FFFD}' {
            out.push_str("\\uFFFD");
        } else if ch > '\u{FFFF}' {
            let mut buf = [0u16; 2];
            for code_unit in ch.encode_utf16(&mut buf) {
                let _ = write!(out, "\\u{code_unit:04X}");
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// TypeScript 5.x does not substitute synthetic `Identifier`s (`pos < 0`, e.g. `static ɵfac` /
/// `static ɵprov` / `static ɵcmp`) to `<Class>_1` when lowering a legacy-decorated class under
/// `target >= ES2022`, whereas `tsrs` (`TypeScript 7`) aliases lexical self-references to
/// `static { <Class>_1 = this; }`. When `<Class>_1` was introduced solely for synthetic `static ɵ*`
/// fields, restore `<Class>` to match TypeScript 5.x emit 1:1.
fn unalias_synthetic_ivy_class_self_refs(mut js: String) -> String {
    if !js.contains("_1 = ") {
        return js;
    }
    const MARKER: &str = "static { ";
    const SUFFIX: &str = "_1 = this; }";
    let mut search_from = 0;
    let mut aliases_to_unwrap = Vec::new();
    while let Some(rel) = js[search_from..].find(MARKER) {
        let start = search_from + rel + MARKER.len();
        if let Some(end_rel) = js[start..].find(SUFFIX) {
            let class_name = &js[start..start + end_rel];
            if !class_name.is_empty()
                && class_name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            {
                let alias = format!("{class_name}_1");
                let assign_decor = format!("{class_name} = {alias} = __decorate(");
                let static_init = format!("static {{ {alias} = this; }}");
                if let Some(decor_pos) = js.find(&assign_decor) {
                    let before_decor = &js[..start.saturating_sub(MARKER.len())];
                    let class_start = before_decor
                        .rfind(&format!("class {class_name} "))
                        .or_else(|| before_decor.rfind(&format!("class {class_name}{{")))
                        .unwrap_or(0);
                    let class_slice = &js[class_start..decor_pos];
                    let before_ivy = class_slice
                        .find("static ɵ")
                        .map_or(class_slice, |idx| &class_slice[..idx]);
                    let used_in_user_members =
                        before_ivy.replace(&static_init, "").contains(&alias);
                    let after_assign = &js[decor_pos + assign_decor.len()..];
                    let decor_call_tail = after_assign
                        .find(");")
                        .map_or(after_assign, |idx| &after_assign[..idx]);
                    let used_in_decorators = decor_call_tail.contains(&alias);
                    if class_slice.contains("static ɵ")
                        && !used_in_user_members
                        && !used_in_decorators
                    {
                        aliases_to_unwrap.push(class_name.to_owned());
                    }
                }
            }
            search_from = start + end_rel + SUFFIX.len();
        } else {
            break;
        }
    }

    // Also handle pre-ES2022 class alias form: `let <Class> = <Class>_1 = class <Class> { ... }; <Class>.ɵ* = ...`
    for line in js.lines() {
        if let Some(after_let) = line.trim().strip_prefix("let ")
            && let Some((class_name, rest)) = after_let.split_once(" = ")
            && !class_name.is_empty()
            && class_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        {
            let alias = format!("{class_name}_1");
            let expected_rhs = format!("{alias} = class {class_name}");
            let assign_decor = format!("{class_name} = {alias} = __decorate(");
            if rest.starts_with(&expected_rhs)
                && !aliases_to_unwrap.iter().any(|c| c == class_name)
                && let Some(let_pos) = js.find(&format!("let {class_name} = {expected_rhs}"))
                && let Some(decor_pos) = js[let_pos..].find(&assign_decor).map(|p| let_pos + p)
            {
                let class_slice = &js[let_pos + format!("let {class_name} = {expected_rhs}").len()..decor_pos];
                let ivy_marker = format!("{class_name}.ɵ");
                let before_ivy = class_slice
                    .find(&ivy_marker)
                    .map_or(class_slice, |idx| &class_slice[..idx]);
                let used_in_user_members = before_ivy.contains(&alias);
                let after_assign = &js[decor_pos + assign_decor.len()..];
                let decor_call_tail = after_assign
                    .find(");")
                    .map_or(after_assign, |idx| &after_assign[..idx]);
                let used_in_decorators = decor_call_tail.contains(&alias);
                if class_slice.contains(&ivy_marker) && !used_in_user_members && !used_in_decorators {
                    aliases_to_unwrap.push(class_name.to_owned());
                }
            }
        }
    }

    if aliases_to_unwrap.is_empty() {
        return js;
    }

    let alias_set: FxHashSet<String> = aliases_to_unwrap
        .iter()
        .map(|c| format!("{c}_1"))
        .collect();

    // Strip unwrapped `<Class>_1` declarators from top-level `var ...;` helper lines.
    let mut rewritten_lines = Vec::new();
    for line in js.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some(inner) = trimmed.strip_prefix("var ").and_then(|s| s.strip_suffix(';'))
            && !inner.contains('=')
        {
            let kept: Vec<&str> = inner
                .split(',')
                .map(str::trim)
                .filter(|&d| !alias_set.contains(d))
                .collect();
            if kept.is_empty() {
                continue;
            }
            if kept.len() != inner.split(',').count() {
                rewritten_lines.push(format!("var {};\n", kept.join(", ")));
                continue;
            }
        }
        rewritten_lines.push(line.to_owned());
    }
    js = rewritten_lines.concat();

    for class_name in aliases_to_unwrap {
        let alias = format!("{class_name}_1");
        js = js.replace(&format!("    static {{ {alias} = this; }}\n"), "");
        js = js.replace(
            &format!("let {class_name} = {alias} = class {class_name}"),
            &format!("let {class_name} = class {class_name}"),
        );
        js = js.replace(
            &format!("{class_name} = {alias} = __decorate("),
            &format!("{class_name} = __decorate("),
        );
        js = js.replace(&alias, &class_name);
    }
    js
}

/// Provides ES5 downleveling compatibility (`var` declarations, `(function () { ... })()` IIFEs,
/// and ES5 `/** @class */` IIFE lowering for decorated classes) when `target: ES5` is requested
/// with `ignoreDeprecations: "6.0"` (since `tsrs` / TypeScript 7 removed built-in ES5 lowering).
fn downlevel_es5_compat(mut js: String) -> String {
    js = js.replace("(() => {", "(function () {");
    js = js.replace("consts: () => {", "consts: function () {");
    js = js.replace("{ let ", "{ var ");
    js = js.replace("} let ", "} var ");

    // Downlevel `$localize \`...\`` tagged template literals to `__makeTemplateObject` if present.
    let mut template_obj_decls = Vec::new();
    let mut tpl_idx = 0usize;
    while let Some(loc_pos) = js.find("$localize `") {
        let content_start = loc_pos + "$localize `".len();
        if let Some(end_rel) = js[content_start..].find('`') {
            tpl_idx += 1;
            let raw_str = &js[content_start..content_start + end_rel];
            let cooked_str = raw_str.replace("\\:", ":");
            let raw_escaped = raw_str.replace('\\', "\\\\").replace('"', "\\\"");
            let cooked_escaped = cooked_str.replace('\\', "\\\\").replace('"', "\\\"");
            let var_name = format!("templateObject_{tpl_idx}");
            template_obj_decls.push(format!("var {var_name};"));
            let replacement = format!(
                "$localize({var_name} || ({var_name} = __makeTemplateObject([\"{cooked_escaped}\"], [\"{raw_escaped}\"])))"
            );
            js.replace_range(loc_pos..=(content_start + end_rel), &replacement);
        } else {
            break;
        }
    }

    let mut lines: Vec<String> = js.lines().map(str::to_owned).collect();
    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len() + 16);
    if !template_obj_decls.is_empty() {
        out_lines.push("var __makeTemplateObject = (this && this.__makeTemplateObject) || function (cooked, raw) {".to_owned());
        out_lines.push("    if (Object.defineProperty) { Object.defineProperty(cooked, \"raw\", { value: raw }); } else { cooked.raw = raw; }".to_owned());
        out_lines.push("    return cooked;".to_owned());
        out_lines.push("};".to_owned());
    }
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        let trimmed_start = line.trim_start();
        let indent_len = line.len() - trimmed_start.len();
        let indent = &line[..indent_len];
        if let Some(rest) = trimmed_start.strip_prefix("const ") {
            out_lines.push(format!("{indent}var {rest}"));
            i += 1;
            continue;
        }
        if indent_len > 0
            && let Some(rest) = trimmed_start.strip_prefix("let ")
        {
            out_lines.push(format!("{indent}var {rest}"));
            i += 1;
            continue;
        }
        // Handle `export class Foo { ... }` (without custom decorator) in ES5
        if let Some(after_exp) = line.strip_prefix("export class ")
            && let Some(cls_name) = after_exp.trim().strip_suffix('{').map(str::trim)
            && !cls_name.contains(' ')
        {
            let mut body_lines = Vec::new();
            let mut j = i + 1;
            let mut depth = 1usize;
            let mut has_ctor = false;
            while j < lines.len() {
                let bl = &lines[j];
                for ch in bl.chars() {
                    if ch == '{' {
                        depth += 1;
                    } else if ch == '}' {
                        depth = depth.saturating_sub(1);
                    }
                }
                if depth == 0 && bl.trim() == "}" {
                    break;
                }
                let bt = bl.trim();
                if let Some(stat_rest) = bt.strip_prefix("static ") {
                    body_lines.push(format!("    {cls_name}.{stat_rest}"));
                } else if let Some(ctor_rest) = bt.strip_prefix("constructor(") {
                    has_ctor = true;
                    body_lines.push(format!("    function {cls_name}({ctor_rest}"));
                } else {
                    body_lines.push(bl.clone());
                }
                j += 1;
            }
            if j < lines.len() {
                let mut k = j + 1;
                let ivy_prop_prefix = format!("{cls_name}.ɵ");
                while k < lines.len() && lines[k].trim().starts_with(&ivy_prop_prefix) {
                    let mut prop_depth = 0isize;
                    while k < lines.len() {
                        let pl = &lines[k];
                        for ch in pl.chars() {
                            if ch == '{' || ch == '(' || ch == '[' {
                                prop_depth += 1;
                            } else if ch == '}' || ch == ')' || ch == ']' {
                                prop_depth -= 1;
                            }
                        }
                        let rewritten_pl = if let Some(rest) = pl.trim_start().strip_prefix("const ") {
                            let pl_indent = &pl[..pl.len() - pl.trim_start().len()];
                            format!("{pl_indent}var {rest}")
                        } else if pl.len() > pl.trim_start().len()
                            && let Some(rest) = pl.trim_start().strip_prefix("let ")
                        {
                            let pl_indent = &pl[..pl.len() - pl.trim_start().len()];
                            format!("{pl_indent}var {rest}")
                        } else {
                            pl.clone()
                        };
                        body_lines.push(format!("    {}", rewritten_pl.trim_end()));
                        k += 1;
                        if prop_depth <= 0 && pl.trim_end().ends_with(';') {
                            break;
                        }
                    }
                }
                out_lines.push(format!("var {cls_name} = /** @class */ (function () {{"));
                if !has_ctor {
                    out_lines.push(format!("    function {cls_name}() {{}}"));
                }
                out_lines.extend(body_lines);
                out_lines.push(format!("    return {cls_name};"));
                out_lines.push("})();".to_owned());
                out_lines.push(format!("export {{ {cls_name} }};"));
                i = k;
                continue;
            }
        }
        if let Some(after_let) = line.strip_prefix("let ")
            && let Some((cls_name, after_eq)) = after_let.split_once(" = class ")
            && after_eq.trim() == format!("{cls_name} {{")
        {
            // Collect class body + trailing `Cls = __decorate([...], Cls);`
            let mut body_lines = Vec::new();
            let mut j = i + 1;
            let mut has_ctor = false;
            while j < lines.len() && lines[j].trim() != "};" {
                let bl = lines[j].trim();
                if let Some(stat_rest) = bl.strip_prefix("static ") {
                    body_lines.push(format!("    {cls_name}.{stat_rest}"));
                } else if let Some(ctor_rest) = bl.strip_prefix("constructor(") {
                    has_ctor = true;
                    body_lines.push(format!("    function {cls_name}({ctor_rest}"));
                } else {
                    body_lines.push(lines[j].clone());
                }
                j += 1;
            }
            if j + 1 < lines.len() {
                let mut k = j + 1;
                let ivy_prop_prefix = format!("{cls_name}.ɵ");
                while k < lines.len() && lines[k].trim().starts_with(&ivy_prop_prefix) {
                    body_lines.push(format!("    {}", lines[k].trim()));
                    k += 1;
                }
                let decor_prefix = format!("{cls_name} = __decorate([");
                if k < lines.len() && lines[k].trim().starts_with(&decor_prefix) {
                    let mut decor_lines = Vec::new();
                    while k < lines.len() {
                        decor_lines.push(format!("    {}", lines[k].trim()));
                        if lines[k].trim().ends_with(");") {
                            break;
                        }
                        k += 1;
                    }
                    out_lines.push(format!("var {cls_name} = /** @class */ (function () {{"));
                    if !has_ctor {
                        out_lines.push(format!("    function {cls_name}() {{}}"));
                    }
                    out_lines.extend(body_lines);
                    out_lines.extend(decor_lines);
                    out_lines.push(format!("    return {cls_name};"));
                    out_lines.push("})();".to_owned());
                    i = k + 1;
                    continue;
                }
            }
        }
        out_lines.push(std::mem::take(&mut lines[i]));
        i += 1;
    }
    out_lines.extend(template_obj_decls);
    let mut res = out_lines.join("\n");
    res.push('\n');
    res
}

fn elide_unused_imports_syntactic(
    sf: P<SourceFile>,
    ctx: P<tsrs_printer::EmitContext>,
) -> P<SourceFile> {
    elide_unused_imports_syntactic_with_known_ivy_idents(sf, ctx, None)
}

fn elide_unused_imports_syntactic_with_known_ivy_idents(
    sf: P<SourceFile>,
    ctx: P<tsrs_printer::EmitContext>,
    known_ivy_wrapped_idents: Option<&FxHashSet<String>>,
) -> P<SourceFile> {
    use tsrs_ast::{Kind, Node, is_import_declaration};

    let mut candidate_names: FxHashSet<&str> = FxHashSet::default();
    let mut has_type_only_imports = false;

    for &stmt in sf.statements().nodes() {
        if !is_import_declaration(stmt) || stmt.pos() < 0.into() {
            continue;
        }
        let Some(clause) = stmt.as_import_declaration().import_clause() else {
            continue;
        };
        let ic = clause.as_import_clause();
        if ic.phase_modifier() == Kind::TypeKeyword {
            has_type_only_imports = true;
            continue;
        }
        if let Some(def) = ic.name() {
            candidate_names.insert(def.text());
        }
        if let Some(bindings) = ic.named_bindings() {
            if tsrs_ast::is_named_imports(bindings) {
                for &spec in bindings.as_named_imports().elements().nodes() {
                    let es = spec.as_import_specifier();
                    if es.is_type_only() {
                        has_type_only_imports = true;
                    } else {
                        candidate_names.insert(es.name().text());
                    }
                }
            } else if tsrs_ast::is_namespace_import(bindings) {
                candidate_names.insert(bindings.as_namespace_import().name().text());
            }
        }
    }

    if candidate_names.is_empty() && !has_type_only_imports {
        return sf;
    }

    fn collect_candidate_idents<'a>(
        node: P<Node>,
        parent: Option<P<Node>>,
        candidates: &FxHashSet<&'a str>,
        out: &mut FxHashSet<&'a str>,
    ) -> bool {
        if tsrs_ast::is_not_emitted_statement(node) {
            return false;
        }
        if tsrs_ast::is_identifier(node) {
            let text: &'a str = unsafe { std::mem::transmute::<&str, &'a str>(node.text()) };
            if candidates.contains(text) && !out.contains(text) {
                let is_non_lexical_name = parent.is_some_and(|p| {
                    (p.kind() == Kind::PropertyAccessExpression
                        && p.as_property_access_expression().name() == node)
                        || (p.kind() == Kind::PropertyAssignment
                            && p.as_property_assignment().name() == node)
                        || (matches!(
                            p.kind(),
                            Kind::PropertyDeclaration
                                | Kind::MethodDeclaration
                                | Kind::GetAccessor
                                | Kind::SetAccessor
                                | Kind::ClassDeclaration
                                | Kind::ClassExpression
                                | Kind::FunctionDeclaration
                                | Kind::FunctionExpression
                        ) && p.name() == Some(node))
                });
                if !is_non_lexical_name {
                    out.insert(text);
                    if out.len() == candidates.len() {
                        return true;
                    }
                }
            }
        }
        let mut done = false;
        node.for_each_child(&mut |child| {
            if collect_candidate_idents(child, Some(node), candidates, out) {
                done = true;
                return true;
            }
            false
        });
        done
    }

    let mut used_identifiers: FxHashSet<&str> = FxHashSet::with_capacity_and_hasher(
        candidate_names.len(),
        rustc_hash::FxBuildHasher,
    );

    if !candidate_names.is_empty() {
        if let Some(known_ivy) = known_ivy_wrapped_idents {
            for &cand in &candidate_names {
                if known_ivy.contains(cand) {
                    used_identifiers.insert(cand);
                }
            }
        }
        // Pass 1: Scan cheap user statements and non-synthetic class members FIRST — when
        // `known_ivy_wrapped_idents` is provided, ALL synthetic Ivy identifiers (`ConstantPool`,
        // `static ɵfac`/`ɵcmp`, `ɵsetClassMetadata`) are ALREADY accounted for, so Pass 2 is
        // completely skipped!
        let mut all_found = used_identifiers.len() == candidate_names.len();
        if !all_found {
            for &stmt in sf.statements().nodes() {
                if is_import_declaration(stmt) || tsrs_ast::is_not_emitted_statement(stmt) {
                    continue;
                }
                if stmt.pos() < 0.into()
                    && (stmt.kind() == Kind::VariableStatement || known_ivy_wrapped_idents.is_some())
                {
                    continue;
                }
                if tsrs_ast::is_class_declaration(stmt) {
                    let cd = stmt.as_class_declaration();
                    if let Some(mods) = stmt.modifiers() {
                        for &m in mods.nodes() {
                            if collect_candidate_idents(
                                m,
                                Some(stmt),
                                &candidate_names,
                                &mut used_identifiers,
                            ) {
                                all_found = true;
                                break;
                            }
                        }
                    }
                    if !all_found && let Some(hc_list) = cd.heritage_clauses() {
                        for &hc in hc_list.nodes() {
                            if collect_candidate_idents(
                                hc,
                                Some(stmt),
                                &candidate_names,
                                &mut used_identifiers,
                            ) {
                                all_found = true;
                                break;
                            }
                        }
                    }
                    if !all_found {
                        for &member in stmt.members() {
                            if member.pos() < 0.into() {
                                continue;
                            }
                            if collect_candidate_idents(
                                member,
                                Some(stmt),
                                &candidate_names,
                                &mut used_identifiers,
                            ) {
                                all_found = true;
                                break;
                            }
                        }
                    }
                    if all_found {
                        break;
                    }
                    continue;
                }
                if collect_candidate_idents(stmt, None, &candidate_names, &mut used_identifiers) {
                    all_found = true;
                    break;
                }
            }
        }

        // Pass 2: Only needed when `known_ivy_wrapped_idents` was NOT recorded (fallback path).
        if !all_found && known_ivy_wrapped_idents.is_none() {
            'outer: for &stmt in sf.statements().nodes() {
                if stmt.pos() < 0.into() && stmt.kind() == Kind::VariableStatement {
                    if collect_candidate_idents(
                        stmt,
                        None,
                        &candidate_names,
                        &mut used_identifiers,
                    ) {
                        break;
                    }
                } else if tsrs_ast::is_class_declaration(stmt) {
                    for &member in stmt.members() {
                        if member.pos() < 0.into()
                            && collect_candidate_idents(
                                member,
                                Some(stmt),
                                &candidate_names,
                                &mut used_identifiers,
                            )
                        {
                            break 'outer;
                        }
                    }
                }
            }
        }
    }

    if used_identifiers.len() == candidate_names.len() && !has_type_only_imports {
        return sf;
    }

    let factory = ctx.factory.as_node_factory();
    let mut changed = false;
    let mut new_stmts = Vec::with_capacity(sf.statements().nodes().len());

    for &stmt in sf.statements().nodes() {
        if !is_import_declaration(stmt) || stmt.pos() < 0.into() {
            new_stmts.push(stmt);
            continue;
        }
        let id = stmt.as_import_declaration();
        let Some(clause) = id.import_clause() else {
            new_stmts.push(stmt);
            continue;
        };
        let ic = clause.as_import_clause();
        if ic.phase_modifier() == Kind::TypeKeyword {
            changed = true;
            continue;
        }
        let default_name = ic.name().filter(|&n| used_identifiers.contains(n.text()));
        if ic.name().is_some() && default_name.is_none() {
            changed = true;
        }

        let mut new_named_bindings = ic.named_bindings();
        if let Some(bindings) = ic.named_bindings() {
            if tsrs_ast::is_named_imports(bindings) {
                let elems = bindings.as_named_imports().elements().nodes();
                let kept: Vec<P<Node>> = elems
                    .iter()
                    .copied()
                    .filter(|&spec| {
                        let es = spec.as_import_specifier();
                        !es.is_type_only() && used_identifiers.contains(es.name().text())
                    })
                    .collect();
                if kept.len() != elems.len() {
                    changed = true;
                    new_named_bindings = (!kept.is_empty())
                        .then(|| factory.new_named_imports(factory.new_node_list(kept)));
                }
            } else if tsrs_ast::is_namespace_import(bindings) {
                let ns_name = bindings.as_namespace_import().name().text();
                if !used_identifiers.contains(ns_name) {
                    changed = true;
                    new_named_bindings = None;
                }
            }
        }

        if default_name.is_none() && new_named_bindings.is_none() {
            changed = true;
            continue;
        }

        if default_name != ic.name() || new_named_bindings != ic.named_bindings() {
            let updated_clause =
                factory.update_import_clause(clause, Kind::Unknown, default_name, new_named_bindings);
            new_stmts.push(factory.update_import_declaration(
                stmt,
                id.modifiers(),
                Some(updated_clause),
                id.module_specifier(),
                id.attributes(),
            ));
        } else {
            new_stmts.push(stmt);
        }
    }

    if !changed {
        return sf;
    }

    factory
        .update_source_file(
            sf.as_node(),
            factory.new_node_list(new_stmts),
            sf.end_of_file_token,
        )
        .as_source_file_p()
}
