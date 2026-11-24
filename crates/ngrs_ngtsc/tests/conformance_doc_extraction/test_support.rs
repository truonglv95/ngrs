//! Shared test environment for Angular `doc_extraction` 1:1 conformance tests.
//!
//! Mirrors `NgtscTestEnvironment.driveDocsExtraction` and
//! `NgtscTestEnvironment.driveDocsExtractionForSymbols` from
//! `_submodules/angular/packages/compiler-cli/test/ngtsc/env.ts` while strictly enforcing
//! `tsrs` single-threaded & `no_lib` safety rules.
#![allow(dead_code)]

use std::collections::HashSet;

use indexmap::IndexMap;
use ngrs_ngtsc::core::{NgCompiler, NgCompilerOptions};
use ngrs_ngtsc::docs::{DocEntry, DocsError, DocsExtractionResult, DocsExtractor};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
};

/// Minimal global ES declarations for `no_lib: Tristate::True` without polluting the global
/// namespace with `@angular/*` symbols.
const MINIMAL_ES_LIB_DTS: &str = r#"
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
declare var Symbol: SymbolConstructor;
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
interface PromiseLike<T> {
    then<TResult1 = T, TResult2 = never>(
        onfulfilled?: ((value: T) => TResult1 | PromiseLike<TResult1>) | undefined | null,
        onrejected?: ((reason: any) => TResult2 | PromiseLike<TResult2>) | undefined | null,
    ): PromiseLike<TResult1 | TResult2>;
}
interface Promise<T> {
    then<TResult1 = T, TResult2 = never>(
        onfulfilled?: ((value: T) => TResult1 | PromiseLike<TResult1>) | undefined | null,
        onrejected?: ((reason: any) => TResult2 | PromiseLike<TResult2>) | undefined | null,
    ): Promise<TResult1 | TResult2>;
}
type Partial<T> = { [P in keyof T]?: T[P]; };
type Pick<T, K extends keyof T> = { [P in K]: T[P]; };
"#;

/// Lightweight `@angular/core` stub matching `loadStandardTestFiles()` in Angular's `ngtsc` test
/// harness (including un-defaulted `InjectionToken<T>` and `ApplicationRef`).
const ANGULAR_CORE_STUB_DTS: &str = r#"
export interface Type<T> extends Function {
    new (...args: any[]): T;
}
export declare class ApplicationRef {}
export declare function Component(meta: any): ClassDecorator;
export declare function Directive(meta?: any): ClassDecorator;
export declare function Pipe(meta: any): ClassDecorator;
export declare function Injectable(meta?: any): ClassDecorator;
export declare function NgModule(meta?: any): ClassDecorator;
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
export declare enum ViewEncapsulation { Emulated = 0, None = 2, ShadowDom = 3 }
export declare class EventEmitter<T = any> {
    emit(value?: T): void;
    subscribe(next?: (value: T) => any): any;
}
export declare class InjectionToken<T> {
    readonly ɵprov: unknown;
    constructor(_desc?: string, options?: {
        providedIn?: Type<any> | 'root' | 'platform' | 'any' | null;
        factory: () => T;
    });
}
export interface PipeTransform {
    transform(value: any, ...args: any[]): any;
}
export interface ModuleWithProviders<T> {
    ngModule: any;
    providers?: any[];
}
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
"#;

const ANGULAR_FORMS_STUB_DTS: &str = r#"
export interface FormGroup {}
export interface AbstractControl {}
export type ValidationErrors = { [key: string]: any };
"#;

const ANGULAR_COMMON_STUB_DTS: &str = r#"
export declare class NgIf {}
export declare class NgForOf<T> {}
"#;

/// Test environment mirroring Angular's `NgtscTestEnvironment` for `doc_extraction` specs.
pub struct DocExtractionEnv {
    files: IndexMap<String, String>,
}

impl DocExtractionEnv {
    /// Mirrors `NgtscTestEnvironment.setup(testFiles); env.tsconfig();`.
    pub fn setup() -> Self {
        let mut files = IndexMap::new();
        files.insert("/__es_lib.d.ts".to_owned(), MINIMAL_ES_LIB_DTS.to_owned());
        files.insert(
            "/node_modules/@angular/core/index.d.ts".to_owned(),
            ANGULAR_CORE_STUB_DTS.to_owned(),
        );
        files.insert(
            "/node_modules/@angular/common/index.d.ts".to_owned(),
            ANGULAR_COMMON_STUB_DTS.to_owned(),
        );
        files.insert(
            "/node_modules/@angular/forms/index.d.ts".to_owned(),
            ANGULAR_FORMS_STUB_DTS.to_owned(),
        );
        Self { files }
    }

    /// Mirrors `NgtscTestEnvironment.setup({}); env.tsconfig();` (used by `docs_private_spec.ts`).
    pub fn setup_empty() -> Self {
        let mut files = IndexMap::new();
        files.insert("/__es_lib.d.ts".to_owned(), MINIMAL_ES_LIB_DTS.to_owned());
        files.insert(
            "/node_modules/@angular/core/index.d.ts".to_owned(),
            "export {};".to_owned(),
        );
        Self { files }
    }

    /// Mirrors `env.write(fileName, content)`.
    pub fn write(&mut self, file_name: &str, content: &str) {
        let normalized = if file_name.starts_with('/') {
            file_name.to_owned()
        } else {
            format!("/{file_name}")
        };
        self.files.insert(normalized, content.to_owned());
    }

    fn run_extraction(&self, entry_point: &str) -> Result<DocsExtractionResult, DocsError> {
        let ts_opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict_null_checks: Tristate::True,
            no_implicit_any: Tristate::True,
            strict_property_initialization: Tristate::False,
            skip_lib_check: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });

        let file_pairs: Vec<(&str, &str)> = self
            .files
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();

        let (mut compiler, _fs) =
            NgCompiler::from_files_in_memory(&file_pairs, NgCompilerOptions::with_ts_options(ts_opts));

        DocsExtractor::extract_from_compiler(&mut compiler, entry_point, "/", &HashSet::new())
    }

    /// Mirrors `env.driveDocsExtraction(entryPoint)` returning `Result` for error-testing specs.
    pub fn try_drive_docs_extraction(&self, entry_point: &str) -> Result<Vec<DocEntry>, DocsError> {
        Ok(self.run_extraction(entry_point)?.entries)
    }

    /// Mirrors `env.driveDocsExtraction(entryPoint)`.
    pub fn drive_docs_extraction(&self, entry_point: &str) -> Vec<DocEntry> {
        self.try_drive_docs_extraction(entry_point)
            .expect("driveDocsExtraction should succeed")
    }

    /// Mirrors `env.driveDocsExtractionForSymbols(entryPoint)`.
    pub fn drive_docs_extraction_for_symbols(&self, entry_point: &str) -> IndexMap<String, String> {
        self.run_extraction(entry_point)
            .expect("driveDocsExtractionForSymbols should succeed")
            .symbols
    }
}
