//! Shared `NgtscTestEnvironment` test harness for 1:1 Angular `ngtsc` conformance tests
//! (`_submodules/angular/packages/compiler-cli/test/ngtsc/env.ts`).
//!
//! Strictly enforces MANDATORY `tsrs` thread, memory, and deadlock safety rules:
//! - `no_lib: Tristate::True` and `single_threaded: Tristate::True` on `CompilerOptions`
//! - `prog_opts.single_threaded = Tristate::True` on `ProgramOptions` (via `perform_compilation` /
//!   `NgCompilerHost::create_single_threaded_program`)
//! - Lightweight `@angular/core`, `@angular/common`, `@angular/forms`, `rxjs`, and minimal ES/DOM
//!   `.d.ts` stubs in the in-memory `MockFileSystemPosix`.

#![allow(dead_code)]

use std::sync::Arc;

use ngrs_ngtsc::core::{NgCompilerHost, core_version_supports_feature};
use ngrs_ngtsc::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageText, NgRelatedInformation,
    ng_error_code,
};
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, set_file_system};
use ngrs_ngtsc::indexer::IndexedComponent;
use ngrs_ngtsc::perform_compile::{
    PerformCompilationOptions, perform_compilation, read_configuration_with_fs,
};
use ngrs_ngtsc::reflection::{ClassDeclaration, DeclarationNode};
use ngrs_ngtsc::transform::CompilationMode;
use rustc_hash::FxHashMap;
use serde_json::{Map as JsonMap, Value as JsonValue, json};
use tsrs_ast::{Node, is_class_declaration, is_identifier};
use tsrs_core::{P, Tristate};

pub const MINIMAL_LIB_DTS: &str = r#"
type Partial<T> = { [P in keyof T]?: T[P]; };
type Required<T> = { [P in keyof T]-?: T[P]; };
type Readonly<T> = { readonly [P in keyof T]: T[P]; };
type Pick<T, K extends keyof T> = { [P in K]: T[P]; };
type Record<K extends keyof any, T> = { [P in K]: T; };
type Exclude<T, U> = T extends U ? never : T;
type Extract<T, U> = T extends U ? T : never;
type Omit<T, K extends keyof any> = Pick<T, Exclude<keyof T, K>>;
type NonNullable<T> = T extends null | undefined ? never : T;
type Parameters<T extends (...args: any) => any> = T extends (...args: infer P) => any ? P : never;
type ReturnType<T extends (...args: any) => any> = T extends (...args: any) => infer R ? R : any;
type ClassDecorator = <TFunction extends Function>(target: TFunction) => TFunction | void;
type PropertyDecorator = (target: Object, propertyKey: string | symbol) => void;
type MethodDecorator = <T>(target: Object, propertyKey: string | symbol, descriptor: TypedPropertyDescriptor<T>) => TypedPropertyDescriptor<T> | void;
type ParameterDecorator = (target: Object, propertyKey: string | symbol | undefined, parameterIndex: number) => void;

interface TypedPropertyDescriptor<T> {
    enumerable?: boolean;
    configurable?: boolean;
    writable?: boolean;
    value?: T;
    get?: () => T;
    set?: (value: T) => void;
}

interface Object {
    constructor: Function;
    toString(): string;
    valueOf(): Object;
}
declare var Object: {
    assign<T extends {}, U>(target: T, source: U): T & U;
    assign<T extends {}, U, V>(target: T, source1: U, source2: V): T & U & V;
    assign(target: object, ...sources: any[]): any;
};

interface Boolean {
    valueOf(): boolean;
}
interface Number {
    toFixed(fractionDigits?: number): string;
    valueOf(): number;
}
interface IArguments {}
interface RegExp {}
interface Symbol {}
interface SymbolConstructor {
    readonly iterator: unique symbol;
}
declare var Symbol: SymbolConstructor;

interface Function {
    apply(this: Function, thisArg: any, argArray?: any): any;
    call(this: Function, thisArg: any, ...argArray: any[]): any;
    bind(this: Function, thisArg: any, ...argArray: any[]): any;
    prototype: any;
    readonly length: number;
    readonly name: string;
}
interface CallableFunction extends Function {}
interface NewableFunction extends Function {}

interface Error {
    name: string;
    message: string;
    stack?: string;
}
interface ErrorConstructor {
    new (message?: string): Error;
    (message?: string): Error;
    readonly prototype: Error;
}
declare var Error: ErrorConstructor;

interface Date {
    toString(): string;
    getTime(): number;
}
interface DateConstructor {
    new (): Date;
    new (value: number | string | Date): Date;
    now(): number;
    readonly prototype: Date;
}
declare var Date: DateConstructor;

interface PromiseLike<T> {
    then<TResult1 = T, TResult2 = never>(
        onfulfilled?: ((value: T) => TResult1 | PromiseLike<TResult1>) | undefined | null,
        onrejected?: ((reason: any) => TResult2 | PromiseLike<TResult2>) | undefined | null
    ): PromiseLike<TResult1 | TResult2>;
}
interface Promise<T> {
    then<TResult1 = T, TResult2 = never>(
        onfulfilled?: ((value: T) => TResult1 | PromiseLike<TResult1>) | undefined | null,
        onrejected?: ((reason: any) => TResult2 | PromiseLike<TResult2>) | undefined | null
    ): Promise<TResult1 | TResult2>;
}
interface PromiseConstructor {
    readonly prototype: Promise<any>;
    new <T>(executor: (resolve: (value: T | PromiseLike<T>) => void, reject: (reason?: any) => void) => void): Promise<T>;
    resolve<T>(value: T | PromiseLike<T>): Promise<Awaited<T>>;
    resolve(): Promise<void>;
}
declare var Promise: PromiseConstructor;
type Awaited<T> = T extends null | undefined ? T : T extends object & { then(onfulfilled: infer F, ...args: infer _): any } ? F extends ((value: infer V, ...args: infer _) => any) ? Awaited<V> : never : T;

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
interface ConcatArray<T> {
    readonly length: number;
    readonly [n: number]: T;
}
interface Array<T> {
    [n: number]: T;
    length: number;
    push(...items: T[]): number;
    pop(): T | undefined;
    concat(...items: (T | ConcatArray<T>)[]): T[];
    join(separator?: string): string;
    slice(start?: number, end?: number): T[];
    indexOf(searchElement: T, fromIndex?: number): number;
    forEach(callbackfn: (value: T, index: number, array: T[]) => void, thisArg?: any): void;
    map<U>(callbackfn: (value: T, index: number, array: T[]) => U, thisArg?: any): U[];
    filter(predicate: (value: T, index: number, array: T[]) => unknown, thisArg?: any): T[];
    [Symbol.iterator](): IterableIterator<T>;
}
interface ReadonlyArray<T> {
    readonly [n: number]: T;
    readonly length: number;
    slice(start?: number, end?: number): T[];
    map<U>(callbackfn: (value: T, index: number, array: readonly T[]) => U, thisArg?: any): U[];
    [Symbol.iterator](): IterableIterator<T>;
}
interface String {
    readonly length: number;
    charAt(pos: number): string;
    toUpperCase(): string;
    toLowerCase(): string;
    trim(): string;
    slice(start?: number, end?: number): string;
    substring(start: number, end?: number): string;
    split(separator: string | RegExp, limit?: number): string[];
    includes(searchString: string, position?: number): boolean;
    [index: number]: string;
}

interface EventTarget {
    addEventListener(type: string, listener: any, options?: any): void;
}
interface Event {
    readonly target: EventTarget | null;
    preventDefault(): void;
    stopPropagation(): void;
}
interface UIEvent extends Event {}
interface MouseEvent extends UIEvent {
    readonly x: number;
    readonly y: number;
    readonly clientX: number;
    readonly clientY: number;
}
interface FocusEvent extends UIEvent {}
interface KeyboardEvent extends UIEvent {
    readonly key: string;
}
interface SubmitEvent extends Event {}
interface GlobalEventHandlersEventMap {
    "click": MouseEvent;
    "focus": FocusEvent;
    "blur": FocusEvent;
    "keydown": KeyboardEvent;
    "keyup": KeyboardEvent;
    "input": Event;
    "change": Event;
    "submit": SubmitEvent;
}
interface HTMLElementEventMap extends GlobalEventHandlersEventMap {}
interface Node {
    readonly textContent: string | null;
}
interface Element extends Node {
    readonly id: string;
    readonly className: string;
    getAttribute(qualifiedName: string): string | null;
}
interface HTMLElement extends Element, EventTarget {
    title: string;
    lang: string;
    dir: string;
    hidden: boolean;
    tabIndex: number;
    innerText: string;
    style: any;
    focus(): void;
    blur(): void;
    click(): void;
    addEventListener<K extends keyof HTMLElementEventMap>(type: K, listener: (this: HTMLElement, ev: HTMLElementEventMap[K]) => any, options?: any): void;
    addEventListener(type: string, listener: (evt: Event) => void, options?: any): void;
}
interface HTMLDivElement extends HTMLElement {}
interface HTMLSpanElement extends HTMLElement {}
interface HTMLParagraphElement extends HTMLElement {}
interface HTMLAnchorElement extends HTMLElement {
    href: string;
    target: string;
}
interface HTMLButtonElement extends HTMLElement {
    disabled: boolean;
    type: string;
    value: string;
}
interface HTMLInputElement extends HTMLElement {
    value: string;
    checked: boolean;
    disabled: boolean;
    type: string;
    name: string;
    placeholder: string;
    readOnly: boolean;
    required: boolean;
    min: string;
    max: string;
    valueAsNumber: number;
}
interface HTMLTextAreaElement extends HTMLElement {
    value: string;
    disabled: boolean;
    rows: number;
    cols: number;
}
interface HTMLSelectElement extends HTMLElement {
    value: string;
    disabled: boolean;
    selectedIndex: number;
}
interface HTMLFormElement extends HTMLElement {
    name: string;
    action: string;
    method: string;
}
interface HTMLTemplateElement extends HTMLElement {}
interface HTMLElementTagNameMap {
    "div": HTMLDivElement;
    "span": HTMLSpanElement;
    "p": HTMLParagraphElement;
    "a": HTMLAnchorElement;
    "button": HTMLButtonElement;
    "input": HTMLInputElement;
    "textarea": HTMLTextAreaElement;
    "select": HTMLSelectElement;
    "form": HTMLFormElement;
}
interface Document {
    createElement<K extends keyof HTMLElementTagNameMap>(tagName: K): HTMLElementTagNameMap[K];
    createElement(tagName: string): HTMLElement;
}
declare var document: Document;
declare var console: { log(...args: any[]): void; error(...args: any[]): void; warn(...args: any[]): void; };
declare function parseInt(string: string, radix?: number): number;
declare const ngDevMode: boolean;
declare const ngJitMode: boolean;
"#;

pub const ANGULAR_CORE_DTS: &str = r"
export declare const ɵSIGNAL: unique symbol;
export declare const ɵWRITABLE_SIGNAL: unique symbol;
export declare const ɵINPUT_SIGNAL_BRAND_WRITE_TYPE: unique symbol;

export interface Signal<T = any> {
    (): T;
    [ɵSIGNAL]: T;
}
export interface WritableSignal<T = any> extends Signal<T> {
    [ɵWRITABLE_SIGNAL]: T;
    set(value: T): void;
    update(updateFn: (value: T) => T): void;
    asReadonly(): Signal<T>;
}
export interface InputSignalWithTransform<T, TransformT> extends Signal<T> {
    [ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]: TransformT;
}
export type InputSignal<T = any> = InputSignalWithTransform<T, T>;
export interface ModelSignal<T = any> extends WritableSignal<T>, OutputRef<T> {
    [ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]: T;
}

export interface CreateSignalOptions<T> {
    equal?: (a: T, b: T) => boolean;
    debugName?: string;
}
export interface CreateComputedOptions<T> {
    equal?: (a: T, b: T) => boolean;
    debugName?: string;
}
export interface CreateEffectOptions {
    injector?: any;
    manualCleanup?: boolean;
    allowSignalWrites?: boolean;
    debugName?: string;
}
export interface AfterRenderRef {
    destroy(): void;
}
export interface ResourceRef<T = any> {
    readonly value: WritableSignal<T>;
    reload(): boolean;
    destroy(): void;
}

export interface InputOptions<T, TransformT> {
    alias?: string;
    transform?: (v: TransformT) => T;
    debugName?: string;
}
export interface InputOptionsWithoutTransform<T> {
    alias?: string;
    transform?: undefined;
    debugName?: string;
}
export interface InputOptionsWithTransform<T, TransformT> {
    alias?: string;
    transform: (v: TransformT) => T;
    debugName?: string;
}
export interface ModelOptions {
    alias?: string;
    debugName?: string;
}
export interface OutputOptions {
    alias?: string;
}

export interface OutputRefSubscription {
    unsubscribe(): void;
}
export interface OutputRef<T = unknown> {
    subscribe(callback: (value: T) => void): OutputRefSubscription;
}
export declare class OutputEmitterRef<T = unknown> implements OutputRef<T> {
    subscribe(callback: (value: T) => void): OutputRefSubscription;
    emit(value: T): void;
}
export declare class EventEmitter<T = any> {
    constructor(isAsync?: boolean);
    emit(value?: T): void;
    subscribe(next?: (value: T) => any, error?: (error: any) => any, complete?: () => any): any;
}

export declare class ElementRef<T = any> {
    nativeElement: T;
    constructor(nativeElement: T);
}
export declare class TemplateRef<C = any> {
    readonly elementRef: ElementRef;
    createEmbeddedView(context: C): any;
}
export declare class ViewContainerRef {
    readonly element: ElementRef;
    clear(): void;
}
export declare class ApplicationRef {}
export declare class InjectionToken<T = any> {
    constructor(desc: string, options?: { providedIn?: 'root' | 'platform' | 'any' | null; factory: () => T });
}

export type NgIterable<T = any> = Array<T> | Iterable<T>;
export interface TrackByFunction<T> {
    (index: number, item: T): any;
}
export interface PipeTransform {
    transform(value: any, ...args: any[]): any;
}
export interface ModuleWithProviders<T = any> {
    ngModule: any;
    providers?: any[];
}
export interface SchemaMetadata {
    name: string;
}
export declare const CUSTOM_ELEMENTS_SCHEMA: SchemaMetadata;
export declare const NO_ERRORS_SCHEMA: SchemaMetadata;

export declare enum ChangeDetectionStrategy {
    OnPush = 0,
    Default = 1,
}
export declare enum ViewEncapsulation {
    Emulated = 0,
    None = 2,
    ShadowDom = 3,
    ExperimentalIsolatedShadowDom = 4,
}

export declare function booleanAttribute(value: unknown): boolean;
export declare function numberAttribute(value: unknown, fallbackValue?: number): number;
export declare function forwardRef(forwardRefFn: () => any): any;

export type ɵUnwrapDirectiveSignalInputs<Dir, Fields extends keyof Dir> = {
    [P in Fields]: Dir[P] extends InputSignalWithTransform<any, infer WriteT> ? WriteT : Dir[P];
};
export declare function ɵunwrapWritableSignal<T>(value: T | { [ɵWRITABLE_SIGNAL]: T }): T;
export declare function ɵassertType<T>(value: unknown): asserts value is T;

export declare function signal<T>(initialValue: T, options?: CreateSignalOptions<T>): WritableSignal<T>;
export declare function computed<T>(computation: () => T, options?: CreateComputedOptions<T>): Signal<T>;
export declare function linkedSignal<D>(computation: () => D, options?: CreateSignalOptions<D>): WritableSignal<D>;
export declare function linkedSignal<S, D>(options: {
    source: () => S;
    computation: (source: NoInfer<S>, previous?: { source: NoInfer<S>; value: NoInfer<D> }) => D;
    equal?: (a: NoInfer<D>, b: NoInfer<D>) => boolean;
    debugName?: string;
}): WritableSignal<D>;
type NoInfer<T> = [T][T extends any ? 0 : never];

export declare function effect(effectFn: (onCleanup: any) => void, options?: CreateEffectOptions): any;
export declare function afterRenderEffect(callbackOrPhases: any, options?: CreateEffectOptions): AfterRenderRef;
export declare function resource<T, R = unknown>(options: {
    request?: () => R;
    params?: () => R;
    loader: (param: any) => Promise<T>;
    defaultValue?: T;
    equal?: (a: T, b: T) => boolean;
    debugName?: string;
}): ResourceRef<T>;

export interface InputFunction {
    <T>(): InputSignal<T | undefined>;
    <T>(initialValue: T, opts?: InputOptionsWithoutTransform<T>): InputSignal<T>;
    <T>(initialValue: undefined, opts: InputOptionsWithoutTransform<T>): InputSignal<T | undefined>;
    <T, TransformT>(initialValue: T, opts: InputOptionsWithTransform<T, TransformT>): InputSignalWithTransform<T, TransformT>;
    <T, TransformT>(initialValue: undefined, opts: InputOptionsWithTransform<T | undefined, TransformT>): InputSignalWithTransform<T | undefined, TransformT>;
    <T>(initialValue: T, opts: InputOptionsWithTransform<T, unknown>): InputSignalWithTransform<T, unknown>;
    <T>(initialValue: undefined, opts: InputOptionsWithTransform<T | undefined, unknown>): InputSignalWithTransform<T | undefined, unknown>;
    required: {
        <T>(opts?: InputOptionsWithoutTransform<T>): InputSignal<T>;
        <T, TransformT>(opts: InputOptionsWithTransform<T, TransformT>): InputSignalWithTransform<T, TransformT>;
    };
}
export declare const input: InputFunction;

export interface ModelFunction {
    <T>(): ModelSignal<T | undefined>;
    <T>(initialValue: T, opts?: ModelOptions): ModelSignal<T>;
    required: {
        <T>(opts?: ModelOptions): ModelSignal<T>;
    };
}
export declare const model: ModelFunction;

export declare function output<T = void>(opts?: OutputOptions): OutputEmitterRef<T>;

export interface QueryOptions<ReadT = any> {
    read?: ReadT;
    descendants?: boolean;
    debugName?: string;
}
export interface ViewChildFunction {
    <LocatorT>(locator: LocatorT | string, opts?: { debugName?: string }): Signal<LocatorT | undefined>;
    <LocatorT, ReadT>(locator: LocatorT | string, opts: { read: ReadT; debugName?: string }): Signal<ReadT | undefined>;
    required: {
        <LocatorT>(locator: LocatorT | string, opts?: { debugName?: string }): Signal<LocatorT>;
        <LocatorT, ReadT>(locator: LocatorT | string, opts: { read: ReadT; debugName?: string }): Signal<ReadT>;
    };
}
export declare const viewChild: ViewChildFunction;
export declare function viewChildren<LocatorT>(locator: LocatorT | string, opts?: { read?: any; debugName?: string }): Signal<readonly any[]>;
export declare const contentChild: ViewChildFunction;
export declare function contentChildren<LocatorT>(locator: LocatorT | string, opts?: { read?: any; descendants?: boolean; debugName?: string }): Signal<readonly any[]>;

export interface ComponentDecorator {
    (obj: any): any;
    new (obj: any): any;
}
export declare const Component: ComponentDecorator;

export interface DirectiveDecorator {
    (obj?: any): any;
    new (obj?: any): any;
}
export declare const Directive: DirectiveDecorator;

export interface PipeDecorator {
    (obj: any): any;
    new (obj: any): any;
}
export declare const Pipe: PipeDecorator;

export interface InjectableDecorator {
    (obj?: any): any;
    new (obj?: any): any;
}
export declare const Injectable: InjectableDecorator;

export interface NgModuleDecorator {
    (obj?: any): any;
    new (obj?: any): any;
}
export declare const NgModule: NgModuleDecorator;

export declare function Service(meta?: any): any;

export interface InputDecorator {
    (arg?: string | { alias?: string; required?: boolean; transform?: (value: any) => any }): any;
    new (arg?: string | { alias?: string; required?: boolean; transform?: (value: any) => any }): any;
}
export declare const Input: InputDecorator;

export interface OutputDecorator {
    (alias?: string): any;
    new (alias?: string): any;
}
export declare const Output: OutputDecorator;

export interface HostBindingDecorator {
    (hostPropertyName?: string): any;
    new (hostPropertyName?: string): any;
}
export declare const HostBinding: HostBindingDecorator;

export interface HostListenerDecorator {
    (eventName: string, args?: string[]): any;
    new (eventName: string, args?: string[]): any;
}
export declare const HostListener: HostListenerDecorator;

export interface QueryDecorator {
    (selector: any, opts?: any): any;
    new (selector: any, opts?: any): any;
}
export declare const ViewChild: QueryDecorator;
export declare const ViewChildren: QueryDecorator;
export declare const ContentChild: QueryDecorator;
export declare const ContentChildren: QueryDecorator;

export interface InjectDecorator {
    (token: any): any;
    new (token: any): any;
}
export declare const Inject: InjectDecorator;

export interface OptionalDecorator {
    (): any;
    new (): any;
}
export declare const Optional: OptionalDecorator;
export declare const Self: OptionalDecorator;
export declare const SkipSelf: OptionalDecorator;
export declare const Host: OptionalDecorator;

export interface AttributeDecorator {
    (attributeName: string): any;
    new (attributeName: string): any;
}
export declare const Attribute: AttributeDecorator;

export type ɵɵFactoryDeclaration<T, CtorDependencies> = any;
export type ɵɵComponentDeclaration<
    T,
    Selector,
    ExportAs,
    Inputs,
    Outputs,
    Queries,
    NgContentSelectors,
    IsStandalone = false,
    HostDirectives = never,
    IsSignal = false
> = any;
export type ɵɵDirectiveDeclaration<
    T,
    Selector,
    ExportAs,
    Inputs,
    Outputs,
    Queries,
    NgContentSelectors = never,
    IsStandalone = false,
    HostDirectives = never,
    IsSignal = false
> = any;
export type ɵɵPipeDeclaration<T, Name, IsStandalone = false> = any;
export type ɵɵInjectorDeclaration<T> = any;
export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = any;
export type ɵɵInjectableDeclaration<T> = any;
";

pub const RXJS_DTS: &str = r"
export interface Subscribable<T> {
    subscribe(next?: (value: T) => void): { unsubscribe(): void };
}
export declare class Observable<T = unknown> implements Subscribable<T> {
    subscribe(observerOrNext?: ((value: T) => void) | any): { unsubscribe(): void };
}
";

pub const ANGULAR_CORE_RXJS_INTEROP_DTS: &str = r"
import { OutputOptions, OutputRef, Signal } from '@angular/core';
import { Observable, Subscribable } from 'rxjs';

export declare function outputFromObservable<T>(observable: Observable<T> | Subscribable<T>, opts?: OutputOptions): OutputRef<T>;
export declare function toObservable<T>(source: Signal<T>, options?: any): Observable<T>;
";

pub const FAKE_COMMON_DTS: &str = r"
import {
    NgIterable,
    TemplateRef,
    TrackByFunction,
    ɵɵDirectiveDeclaration,
    ɵɵNgModuleDeclaration,
    ɵɵPipeDeclaration,
} from '@angular/core';

export interface NgForOfContext<T, U extends NgIterable<T>> {
    $implicit: T;
    ngForOf: U;
    odd: boolean;
    event: boolean;
    first: boolean;
    last: boolean;
    count: number;
    index: number;
}

export interface NgIfContext<T = unknown> {
    $implicit: T;
    ngIf: T;
}

export declare class NgForOf<T, U extends NgIterable<T>> {
    ngForOf: (U & NgIterable<T>) | null | undefined;
    ngForTrackBy: TrackByFunction<T>;
    ngForTemplate: TemplateRef<NgForOfContext<T, U>>;
    static ɵdir: ɵɵDirectiveDeclaration<
        NgForOf<any, any>,
        '[ngFor][ngForOf]',
        never,
        {
            'ngForOf': 'ngForOf';
            'ngForTrackBy': 'ngForTrackBy';
            'ngForTemplate': 'ngForTemplate';
        },
        {},
        never
    >;
    static ngTemplateContextGuard<T, U extends NgIterable<T>>(
        dir: NgForOf<T, U>,
        ctx: any,
    ): ctx is NgForOfContext<T, U>;
}

export declare class NgIf<T = unknown> {
    ngIf: T;
    ngIfThen: TemplateRef<NgIfContext<T>> | null;
    ngIfElse: TemplateRef<NgIfContext<T>> | null;
    static ɵdir: ɵɵDirectiveDeclaration<
        NgIf<any>,
        '[ngIf]',
        never,
        {
            'ngIf': 'ngIf';
            'ngIfThen': 'ngIfThen';
            'ngIfElse': 'ngIfElse';
        },
        {},
        never
    >;
    static ngTemplateGuard_ngIf: 'binding';
    static ngTemplateContextGuard<T>(
        dir: NgIf<T>,
        ctx: any,
    ): ctx is NgIfContext<Exclude<T, false | 0 | '' | null | undefined>>;
}

export declare class NgTemplateOutlet<C = unknown> {
    ngTemplateOutlet: TemplateRef<C> | null;
    ngTemplateOutletContext: C | null;
    static ɵdir: ɵɵDirectiveDeclaration<
        NgTemplateOutlet<any>,
        '[ngTemplateOutlet]',
        never,
        {
            'ngTemplateOutlet': 'ngTemplateOutlet';
            'ngTemplateOutletContext': 'ngTemplateOutletContext';
        },
        {},
        never
    >;
    static ngTemplateContextGuard<T>(dir: NgTemplateOutlet<T>, ctx: any): ctx is T;
}

export declare class DatePipe {
    transform(value: Date | string | number, format?: string, timezone?: string, locale?: string): string | null;
    transform(value: null | undefined, format?: string, timezone?: string, locale?: string): null;
    transform(value: Date | string | number | null | undefined, format?: string, timezone?: string, locale?: string): string | null;
    static ɵpipe: ɵɵPipeDeclaration<DatePipe, 'date'>;
}

export declare class IndexPipe {
    transform<T>(value: T[], index: number): T;
    static ɵpipe: ɵɵPipeDeclaration<IndexPipe, 'index'>;
}

export declare class CommonModule {
    static ɵmod: ɵɵNgModuleDeclaration<
        CommonModule,
        [typeof NgForOf, typeof NgIf, typeof DatePipe, typeof IndexPipe, typeof NgTemplateOutlet],
        never,
        [typeof NgForOf, typeof NgIf, typeof DatePipe, typeof IndexPipe, typeof NgTemplateOutlet]
    >;
}

export declare class MatCard {
    static ɵcmp: ɵɵComponentDeclaration<
        MatCard,
        'mat-card',
        ['matCard'],
        { 'appearance': { 'alias': 'appearance'; 'required': false } },
        {},
        never,
        never,
        true,
        never
    >;
}
";

pub const FAKE_COMMON_HTTP_DTS: &str = r"
import { ResourceRef } from '@angular/core';

export interface HttpResourceRef<T = any> extends ResourceRef<T> {}
export declare function httpResource<T = unknown>(urlOrRequest: () => string | undefined | any, options?: { debugName?: string; defaultValue?: T }): HttpResourceRef<T>;
";

pub const ANGULAR_FORMS_DTS: &str = r"
export interface ControlValueAccessor {
    writeValue(obj: any): void;
    registerOnChange(fn: any): void;
    registerOnTouched(fn: any): void;
    setDisabledState?(isDisabled: boolean): void;
}
";

pub const ANGULAR_FORMS_SIGNALS_DTS: &str = r"
import {
    InputSignal,
    InputSignalWithTransform,
    ModelSignal,
    OutputRef,
    Signal,
    WritableSignal,
    ɵɵDirectiveDeclaration,
} from '@angular/core';

export declare const ɵNgFieldDirective: unique symbol;

export interface FieldState<TValue, TKey extends string | number = string | number> {
    readonly value: WritableSignal<TValue>;
    readonly errors: Signal<readonly any[]>;
    readonly touched: Signal<boolean>;
    readonly dirty: Signal<boolean>;
    readonly disabled: Signal<boolean>;
    readonly disabledReasons: Signal<readonly any[]>;
    readonly readonly: Signal<boolean>;
    readonly hidden: Signal<boolean>;
    readonly invalid: Signal<boolean>;
    readonly valid: Signal<boolean>;
    readonly pending: Signal<boolean>;
    readonly name: Signal<string>;
    readonly required: Signal<boolean>;
    readonly min?: Signal<NonNullable<TValue> | undefined>;
    readonly minLength?: Signal<number | undefined>;
    readonly max?: Signal<NonNullable<TValue> | undefined>;
    readonly maxLength?: Signal<number | undefined>;
    readonly pattern: Signal<readonly RegExp[]>;
}

export type Field<TValue, TKey extends string | number = string | number> = () => FieldState<TValue, TKey>;
export type FieldTree<TModel, TKey extends string | number = string | number> = Field<TModel, TKey>;

export interface FormUiControl<TValue = unknown> {
    readonly errors?: InputSignal<readonly any[]> | InputSignalWithTransform<readonly any[], unknown>;
    readonly disabled?: InputSignal<boolean> | InputSignalWithTransform<boolean, unknown>;
    readonly disabledReasons?: InputSignal<readonly any[]> | InputSignalWithTransform<readonly any[], unknown>;
    readonly readonly?: InputSignal<boolean> | InputSignalWithTransform<boolean, unknown>;
    readonly hidden?: InputSignal<boolean> | InputSignalWithTransform<boolean, unknown>;
    readonly invalid?: InputSignal<boolean> | InputSignalWithTransform<boolean, unknown>;
    readonly pending?: InputSignal<boolean> | InputSignalWithTransform<boolean, unknown>;
    readonly touched?: InputSignal<boolean> | InputSignalWithTransform<boolean, unknown>;
    readonly dirty?: InputSignal<boolean> | InputSignalWithTransform<boolean, unknown>;
    readonly name?: InputSignal<string> | InputSignalWithTransform<string, unknown>;
    readonly required?: InputSignal<boolean> | InputSignalWithTransform<boolean, unknown>;
    readonly min?: InputSignal<NonNullable<TValue> | undefined> | InputSignalWithTransform<NonNullable<TValue> | undefined, unknown>;
    readonly minLength?: InputSignal<number | undefined> | InputSignalWithTransform<number | undefined, unknown>;
    readonly max?: InputSignal<NonNullable<TValue> | undefined> | InputSignalWithTransform<NonNullable<TValue> | undefined, unknown>;
    readonly maxLength?: InputSignal<number | undefined> | InputSignalWithTransform<number | undefined, unknown>;
    readonly pattern?: InputSignal<readonly RegExp[]> | InputSignalWithTransform<readonly RegExp[], unknown>;
    readonly touch?: OutputRef<void>;
}

export interface FormValueControl<TValue> extends FormUiControl<TValue> {
    readonly value: ModelSignal<TValue>;
    readonly checked?: undefined;
}

export interface FormCheckboxControl extends FormUiControl<boolean> {
    readonly checked: ModelSignal<boolean>;
    readonly value?: undefined;
}

export declare class FormField<T> {
    readonly field: InputSignal<Field<T>>;
    readonly [ɵNgFieldDirective]: unknown;
    static ɵdir: ɵɵDirectiveDeclaration<
        FormField<any>,
        '[formField]',
        ['formField'],
        { 'field': { 'alias': 'formField'; 'required': true; 'isSignal': true } },
        {},
        never,
        never,
        true,
        never
    >;
}

export declare function form<TModel>(
    model: WritableSignal<TModel>,
    schemaOrOptions?: any,
    options?: any,
): FieldTree<TModel>;
";

const TSCONFIG_BASE_JSON: &str = r#"{
  "compilerOptions": {
    "emitDecoratorMetadata": false,
    "strictPropertyInitialization": false,
    "experimentalDecorators": true,
    "skipLibCheck": true,
    "noImplicitAny": true,
    "noEmitOnError": true,
    "outDir": "built",
    "rootDir": ".",
    "allowJs": true,
    "declaration": true,
    "target": "es2015",
    "newLine": "lf",
    "module": "es2015",
    "moduleResolution": "bundler",
    "noLib": true
  },
  "exclude": [
    "built"
  ]
}"#;

#[derive(Debug, Clone, Copy, Default)]
pub struct TestEnvOptions {
    pub fake_common: bool,
    pub rxjs: bool,
    pub forms: bool,
}

impl TestEnvOptions {
    pub const fn with_fake_common() -> Self {
        Self {
            fake_common: true,
            rxjs: false,
            forms: false,
        }
    }

    pub const fn with_forms() -> Self {
        Self {
            fake_common: false,
            rxjs: false,
            forms: true,
        }
    }
}

/// 1:1 Rust port of Angular's `NgtscTestEnvironment` (`test/ngtsc/env.ts`).
pub struct NgtscTestEnvironment {
    pub fs: Arc<dyn FileSystem>,
    pub out_dir: AbsoluteFsPath,
    pub base_path: AbsoluteFsPath,
}

impl NgtscTestEnvironment {
    pub fn setup(opts: TestEnvOptions) -> Self {
        Self::setup_in(opts, "/")
    }

    pub fn setup_in(opts: TestEnvOptions, working_dir: &str) -> Self {
        let fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
        set_file_system(Arc::clone(&fs));

        let out_dir = fs.resolve(&["/built"]);
        let base_path = fs.resolve(&[working_dir]);
        let _ = fs.ensure_dir(&base_path);
        fs.chdir(&base_path);

        let env = Self {
            fs,
            out_dir,
            base_path,
        };

        env.write("/__minimal_lib__.d.ts", MINIMAL_LIB_DTS);
        env.write("/node_modules/@angular/core/index.d.ts", ANGULAR_CORE_DTS);
        env.write(
            "/node_modules/@angular/core/rxjs-interop/index.d.ts",
            ANGULAR_CORE_RXJS_INTEROP_DTS,
        );
        env.write("/node_modules/rxjs/index.d.ts", RXJS_DTS);

        if opts.fake_common {
            env.write("/node_modules/@angular/common/index.d.ts", FAKE_COMMON_DTS);
            env.write(
                "/node_modules/@angular/common/http/index.d.ts",
                FAKE_COMMON_HTTP_DTS,
            );
        }

        if opts.forms {
            env.write("/node_modules/@angular/forms/index.d.ts", ANGULAR_FORMS_DTS);
            env.write(
                "/node_modules/@angular/forms/signals/index.d.ts",
                ANGULAR_FORMS_SIGNALS_DTS,
            );
        }

        env.write("/tsconfig-base.json", TSCONFIG_BASE_JSON);

        env
    }

    pub fn write(&self, file_name: &str, content: &str) {
        let abs_path = self.fs.resolve(&[self.base_path.as_str(), file_name]);
        let parent = AbsoluteFsPath::new_unchecked(self.fs.dirname_str(abs_path.as_str()));
        self.fs.ensure_dir(&parent).expect("ensure_dir");
        self.fs
            .write_file(&abs_path, content.as_bytes(), false)
            .expect("write_file");
    }

    pub fn tsconfig(&self, extra_opts: JsonValue) {
        self.tsconfig_full(extra_opts, None, None);
    }

    pub fn tsconfig_with_ts_options(&self, extra_opts: JsonValue, compiler_options: JsonValue) {
        self.tsconfig_full(extra_opts, Some(compiler_options), None);
    }

    pub fn tsconfig_full(
        &self,
        extra_opts: JsonValue,
        compiler_options: Option<JsonValue>,
        files: Option<&[&str]>,
    ) {
        let mut obj = JsonMap::new();
        obj.insert("extends".to_owned(), json!("./tsconfig-base.json"));
        obj.insert("angularCompilerOptions".to_owned(), extra_opts);
        if let Some(files_slice) = files {
            obj.insert("files".to_owned(), json!(files_slice));
        }
        if let Some(co) = compiler_options {
            obj.insert("compilerOptions".to_owned(), co);
        }
        let formatted = serde_json::to_string_pretty(&JsonValue::Object(obj)).unwrap();
        self.write("tsconfig.json", &formatted);
    }

    pub fn assert_exists(&self, file_name: &str) {
        let path = self.fs.resolve(&[self.out_dir.as_str(), file_name]);
        assert!(
            self.fs.exists(&path),
            "Expected {file_name} to be emitted (outDir: {})",
            self.out_dir
        );
    }

    pub fn assert_does_not_exist(&self, file_name: &str) {
        let path = self.fs.resolve(&[self.out_dir.as_str(), file_name]);
        assert!(
            !self.fs.exists(&path),
            "Did not expect {file_name} to be emitted (outDir: {})",
            self.out_dir
        );
    }

    pub fn get_contents(&self, file_name: &str) -> String {
        let rel = file_name.strip_prefix('/').unwrap_or(file_name);
        self.assert_exists(rel);
        let path = self.fs.resolve(&[self.out_dir.as_str(), rel]);
        self.fs.read_file(&path).expect("read emitted file")
    }

    fn load_prepared_options(&self) -> Result<PerformCompilationOptions, Vec<NgDiagnostic>> {
        set_file_system(Arc::clone(&self.fs));
        let mut cfg = read_configuration_with_fs(self.base_path.as_str(), None, None, &self.fs);
        if !cfg.errors.is_empty() {
            return Err(cfg.errors);
        }

        // MANDATORY TSRS SAFETY RULE #4: Always enforce `no_lib` + `single_threaded`!
        cfg.ts_options.no_lib = Tristate::True;
        cfg.ts_options.single_threaded = Tristate::True;

        // In Angular (`compiler.ts`), `strictTemplates` defaults to `true` (`options.strictTemplates !== false`)!
        if cfg.ng_options.strict_templates_explicit.is_none() {
            cfg.ng_options.strict_templates = true;
        }
        // In Angular (`compiler.ts`), when `strictTemplates` is `true` and `strictNullInputBindings`
        // is not explicitly disabled, Angular enables `strictNullChecks: true` on the TCB program.
        if cfg.ng_options.strict_templates
            && cfg.ng_options.strict_null_input_types != Some(false)
            && cfg.ts_options.strict_null_checks.is_unknown()
        {
            cfg.ts_options.strict_null_checks = Tristate::True;
        }

        // Read raw merged `angularCompilerOptions` for internal flags (`_experimentalAllowEmitDeclarationOnly`, `_angularCoreVersion`).
        let raw_ng_opts = self.read_raw_ng_options();

        if cfg.ts_options.emit_declaration_only.is_true() {
            let allow_decl_only = raw_ng_opts
                .get("_experimentalAllowEmitDeclarationOnly")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);
            if !allow_decl_only {
                return Err(vec![NgDiagnostic {
                    category: NgDiagnosticCategory::Error,
                    code: ng_error_code(ErrorCode::ConfigEmitDeclarationOnlyUnsupported),
                    file: None,
                    file_name: None,
                    start: None,
                    length: None,
                    message_text: NgDiagnosticMessageText::Flat(
                        "TS compiler option \"emitDeclarationOnly\" is not supported.".to_owned(),
                    ),
                    related_information: Vec::new(),
                    source: "ngtsc",
                    reports_unnecessary: false,
                    reports_deprecated: false,
                }]);
            }
            cfg.ng_options.compilation_mode = CompilationMode::Local;
        }

        if let Some(core_ver) = raw_ng_opts
            .get("_angularCoreVersion")
            .and_then(JsonValue::as_str)
        {
            cfg.ng_options.enable_block_syntax = core_version_supports_feature(core_ver, "17.0.0");
            cfg.ng_options.enable_let_syntax = core_version_supports_feature(core_ver, "18.1.0");
            cfg.ng_options.implicit_standalone_value =
                Some(core_version_supports_feature(core_ver, "19.0.0"));
        }

        cfg.ng_options.ts_options = P::new(cfg.ts_options.clone());

        let lib_str = "/__minimal_lib__.d.ts".to_owned();
        if !cfg.root_names.contains(&lib_str) {
            cfg.root_names.insert(0, lib_str);
        }

        let mut opts = PerformCompilationOptions::from_config(&cfg);
        opts.fs = Some(Arc::clone(&self.fs));
        Ok(opts)
    }

    fn read_raw_ng_options(&self) -> JsonMap<String, JsonValue> {
        let tsconfig_path = self.fs.resolve(&[self.base_path.as_str(), "tsconfig.json"]);
        let Ok(text) = self.fs.read_file(&tsconfig_path) else {
            return JsonMap::new();
        };
        let Ok(val) = serde_json::from_str::<JsonValue>(&text) else {
            return JsonMap::new();
        };
        val.get("angularCompilerOptions")
            .and_then(JsonValue::as_object)
            .cloned()
            .unwrap_or_default()
    }

    pub fn drive_main(&self) {
        let opts = match self.load_prepared_options() {
            Ok(o) => o,
            Err(diags) => {
                let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
                panic!("Unexpected configuration errors in drive_main:\n{}", msgs.join("\n"));
            }
        };
        let result = perform_compilation(opts);
        let errors: Vec<String> = result
            .diagnostics
            .iter()
            .filter(|d| d.category == NgDiagnosticCategory::Error)
            .map(|d| format!("[{}] {}", d.code, d.flatten_message()))
            .collect();
        assert!(
            errors.is_empty(),
            "Expected zero compilation errors in drive_main, got:\n{}",
            errors.join("\n")
        );
    }

    pub fn drive_diagnostics(&self) -> Vec<NgDiagnostic> {
        let opts = match self.load_prepared_options() {
            Ok(o) => o,
            Err(diags) => return diags,
        };
        let result = perform_compilation(opts);
        result.diagnostics
    }

    pub fn drive_indexer(&self) -> FxHashMap<DeclarationNode, IndexedComponent<DeclarationNode>> {
        let mut opts = self.load_prepared_options().expect("valid tsconfig");
        opts.ts_options.no_emit = Tristate::True;
        opts.ng_options.ts_options = P::new(opts.ts_options.clone());
        let mut result = perform_compilation(opts);
        let compiler = result.compiler.as_mut().expect("compiler created");
        compiler.get_indexed_components()
    }

    pub fn drive_hmr(&self, file_name: &str, class_name: &str) -> Option<String> {
        let mut opts = self.load_prepared_options().expect("valid tsconfig");
        opts.ts_options.no_emit = Tristate::True;
        opts.ng_options.ts_options = P::new(opts.ts_options.clone());

        let abs_file = self.fs.resolve(&[self.base_path.as_str(), file_name]);
        let host = NgCompilerHost::wrap(
            Arc::clone(&self.fs),
            opts.root_names.clone(),
            &opts.ng_options,
        );
        let program = host.create_single_threaded_program(opts.ng_options.ts_options);
        let sf = program
            .get_source_file(abs_file.as_str())
            .unwrap_or_else(|| panic!("Cannot find file at \"{file_name}\" ({abs_file})"));

        let mut target_cls: Option<ClassDeclaration> = None;
        for &stmt in sf.statements().nodes() {
            if is_class_declaration(stmt)
                && let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                target_cls = Some(cls);
                break;
            }
        }
        let class_decl = target_cls.unwrap_or_else(|| {
            panic!("Cannot find class with name \"{class_name}\" in \"{file_name}\"")
        });

        let adapter = host.create_adapter(program, &opts.ng_options);
        let mut compiler =
            ngrs_ngtsc::core::NgCompiler::new(program, Box::new(adapter), opts.ng_options);
        compiler.emit_hmr_update_module(&class_decl)
    }
}

/// Extracts the top-level message string of a diagnostic (matching `extractMessage(diag)` in Angular specs).
pub fn extract_message(diag: &NgDiagnostic) -> &str {
    match &diag.message_text {
        NgDiagnosticMessageText::Flat(s) => s.as_str(),
        NgDiagnosticMessageText::Chain(c) => c.message_text.as_str(),
    }
}

/// Collapses newlines and surrounding whitespace into a single space (`cleanNewLines` in Angular specs).
pub fn clean_newlines(contents: &str) -> String {
    let mut out = String::with_capacity(contents.len());
    let mut lines = contents.split('\n').peekable();
    while let Some(line) = lines.next() {
        let trimmed = if out.is_empty() {
            line.trim_end()
        } else {
            line.trim()
        };
        out.push_str(trimmed);
        if lines.peek().is_some() {
            out.push(' ');
        }
    }
    out
}

/// Collapses all contiguous whitespace sequences into single spaces.
pub fn collapse_ws(contents: &str) -> String {
    contents.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Returns the source-code substring highlighted by `diag` (`getSourceCodeForDiagnostic` in Angular).
pub fn get_diagnostic_source_code(diag: &NgDiagnostic) -> String {
    let sf = diag
        .file
        .expect("Expected diagnostic to carry a SourceFile");
    let start = diag.start.expect("Expected diagnostic start") as usize;
    let len = diag.length.expect("Expected diagnostic length") as usize;
    sf.text()[start..start + len].to_owned()
}

/// Returns the source-code substring highlighted by `related` (`getSourceCodeForDiagnostic(related)`).
pub fn get_related_source_code(related: &NgRelatedInformation) -> String {
    let sf = related
        .file
        .expect("Expected related info to carry a SourceFile");
    let start = related.start as usize;
    let len = related.length as usize;
    sf.text()[start..start + len].to_owned()
}

/// Finds the smallest AST node at `(diag.start, diag.start + diag.length)` satisfying `pred`,
/// mirroring `diagnosticToNode` in `@angular/compiler-cli/src/ngtsc/testing`.
pub fn diagnostic_to_node(diag: &NgDiagnostic, pred: impl Fn(P<Node>) -> bool) -> P<Node> {
    let sf = diag
        .file
        .expect("Expected diagnostic to carry a SourceFile");
    let start = diag.start.expect("Expected diagnostic start");
    let end = start + diag.length.expect("Expected diagnostic length");
    find_node_at_span(sf.as_node(), start, end, &pred).unwrap_or_else(|| {
        panic!(
            "No matching AST node at [{start}, {end}) in {} (text: {:?})",
            sf.file_name(),
            &sf.text()[start as usize..end as usize]
        )
    })
}

pub fn related_to_identifier_node(related: &NgRelatedInformation) -> P<Node> {
    let sf = related
        .file
        .expect("Expected related info to carry a SourceFile");
    let start = related.start;
    let end = start + related.length;
    find_node_at_span(sf.as_node(), start, end, &is_identifier).unwrap_or_else(|| {
        panic!(
            "No identifier node at [{start}, {end}) in {}",
            sf.file_name()
        )
    })
}

fn find_node_at_span(
    node: P<Node>,
    start: u32,
    end: u32,
    pred: &impl Fn(P<Node>) -> bool,
) -> Option<P<Node>> {
    let sf = tsrs_ast::get_source_file_of_node(node)?;
    let node_full_start = node.pos().source_offset()?;
    let node_end = node.end().source_offset()?;
    if start < node_full_start || end > node_end {
        return None;
    }

    let mut child_match = None;
    node.for_each_child(&mut |child| {
        if child_match.is_none() {
            child_match = find_node_at_span(child, start, end, pred);
        }
        child_match.is_some()
    });
    if child_match.is_some() {
        return child_match;
    }

    let text = sf.text();
    let mut trimmed_start = node_full_start as usize;
    let bytes = text.as_bytes();
    while trimmed_start < (node_end as usize) && bytes[trimmed_start].is_ascii_whitespace() {
        trimmed_start += 1;
    }
    if trimmed_start as u32 == start && node_end == end && pred(node) {
        return Some(node);
    }
    None
}

pub fn find_containing_class(mut node: P<Node>) -> P<Node> {
    while !is_class_declaration(node) {
        if let Some(parent) = node.parent()
            && parent != node
        {
            node = parent;
        } else {
            panic!("Expected node to have a ClassDeclaration parent");
        }
    }
    node
}

/// Pure-Rust AST minifier mirroring `esbuild.transform(js, { minifySyntax: true, treeShaking: true, keepNames: true, define: { ngDevMode: 'true'|'false' } })`
/// for `debug_transform_spec.ts` tree-shaking verification.
pub fn minify_with_ng_dev_mode(js: &str, dev_mode: bool) -> String {
    use std::rc::Rc;
    use tsrs_ast::{
        ExternalModuleIndicatorOptions, Kind, NodeFlags, NodeVisitorHooks, SourceFileParseOptions,
        TokenFlags, is_array_literal_expression, is_call_expression, is_conditional_expression,
        is_object_literal_expression, is_parenthesized_expression, is_spread_assignment,
        is_spread_element, is_string_literal, new_node_visitor,
    };
    use tsrs_core::{ScriptKind, tspath::Path};
    use tsrs_parser::parse_source_file;
    use tsrs_printer::{PrintHandlers, PrinterOptions, new_printer};

    fn unwrap_parens(mut n: P<Node>) -> P<Node> {
        while is_parenthesized_expression(n) {
            n = n.as_parenthesized_expression().expression();
        }
        n
    }

    fn is_bool_bang(n: P<Node>) -> Option<bool> {
        let n = unwrap_parens(n);
        if n.kind() == Kind::TrueKeyword {
            return Some(true);
        }
        if n.kind() == Kind::FalseKeyword {
            return Some(false);
        }
        if n.kind() == Kind::PrefixUnaryExpression {
            let pre = n.as_prefix_unary_expression();
            let op = unwrap_parens(pre.operand());
            if pre.operator() == Kind::ExclamationToken && op.kind() == Kind::NumericLiteral {
                if op.text() == "0" {
                    return Some(true);
                }
                if op.text() == "1" {
                    return Some(false);
                }
            }
        }
        None
    }

    let parse_opts = SourceFileParseOptions {
        file_name: "/minified.js".to_owned(),
        path: Path::new("/minified.js"),
        external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
    };
    let sf = parse_source_file(parse_opts, js, ScriptKind::JS);
    let ctx = ngrs_ngtsc::translator::default_translator_emit_context();
    let factory = ctx.factory.as_node_factory().clone();
    let factory_cb = factory.clone();

    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node| {
        if node.kind() == Kind::TypeOfExpression {
            let operand = unwrap_parens(node.expression().unwrap_or(node));
            if is_identifier(operand) && operand.text() == "ngDevMode" {
                return Some(factory_cb.new_string_literal("boolean", TokenFlags::None));
            }
        }

        if is_identifier(node) && node.text() == "ngDevMode" {
            return Some(factory_cb.new_prefix_unary_expression(
                Kind::ExclamationToken,
                factory_cb.new_numeric_literal(if dev_mode { "0" } else { "1" }, TokenFlags::None),
            ));
        }

        let visited = ts_visitor.visit_each_child(Some(node)).unwrap_or(node);

        if visited.kind() == Kind::BinaryExpression {
            let bin = visited.as_binary_expression();
            let left = unwrap_parens(bin.left());
            let right = unwrap_parens(bin.right());
            let op = bin.operator_token().kind();
            if (op == Kind::EqualsEqualsEqualsToken || op == Kind::EqualsEqualsToken)
                && is_string_literal(left)
                && is_string_literal(right)
            {
                let eq = left.text() == right.text();
                return Some(factory_cb.new_prefix_unary_expression(
                    Kind::ExclamationToken,
                    factory_cb.new_numeric_literal(if eq { "0" } else { "1" }, TokenFlags::None),
                ));
            }
            if op == Kind::BarBarToken
                && let Some(lb) = is_bool_bang(left)
            {
                return Some(if lb { bin.left() } else { bin.right() });
            }
            if op == Kind::AmpersandAmpersandToken
                && let Some(lb) = is_bool_bang(left)
            {
                return Some(if lb { bin.right() } else { bin.left() });
            }
        }

        if is_conditional_expression(visited) {
            let cond_expr = visited.as_conditional_expression();
            let cond = unwrap_parens(cond_expr.condition());
            if let Some(b) = is_bool_bang(cond) {
                return Some(if b {
                    cond_expr.when_true()
                } else {
                    cond_expr.when_false()
                });
            }
        }

        if is_parenthesized_expression(visited) {
            let inner = visited.as_parenthesized_expression().expression();
            if is_array_literal_expression(inner) || is_object_literal_expression(inner) {
                return Some(inner);
            }
        }

        if is_call_expression(visited) {
            let call = visited.as_call_expression();
            let mut new_args = Vec::with_capacity(call.arguments().nodes().len());
            let mut changed = false;
            for &arg in call.arguments().nodes() {
                if is_spread_element(arg) {
                    let inner = unwrap_parens(arg.as_spread_element().expression());
                    if is_array_literal_expression(inner) {
                        changed = true;
                        new_args.extend_from_slice(
                            inner.as_array_literal_expression().elements().nodes(),
                        );
                        continue;
                    }
                }
                new_args.push(arg);
            }
            if changed {
                return Some(factory_cb.update_call_expression(
                    visited,
                    call.expression(),
                    call.question_dot_token(),
                    call.type_arguments(),
                    factory_cb.new_node_list(new_args),
                    NodeFlags::None,
                ));
            }
        }

        if is_object_literal_expression(visited) {
            let obj = visited.as_object_literal_expression();
            let mut new_props = Vec::with_capacity(obj.properties().nodes().len());
            for &prop in obj.properties().nodes() {
                if is_spread_assignment(prop) {
                    let inner = unwrap_parens(prop.as_spread_assignment().expression());
                    if is_object_literal_expression(inner) {
                        new_props.extend_from_slice(
                            inner.as_object_literal_expression().properties().nodes(),
                        );
                        continue;
                    }
                }
                new_props.push(prop);
            }
            return Some(
                factory_cb
                    .new_object_literal_expression(factory_cb.new_node_list(new_props), false),
            );
        }

        if visited.kind() == Kind::TrueKeyword {
            return Some(factory_cb.new_prefix_unary_expression(
                Kind::ExclamationToken,
                factory_cb.new_numeric_literal("0", TokenFlags::None),
            ));
        }

        if visited.kind() == Kind::FalseKeyword {
            return Some(factory_cb.new_prefix_unary_expression(
                Kind::ExclamationToken,
                factory_cb.new_numeric_literal("1", TokenFlags::None),
            ));
        }

        if is_string_literal(visited) {
            return Some(factory_cb.new_string_literal(visited.text(), TokenFlags::None));
        }

        Some(visited)
    });

    let mut visitor = new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
    let transformed_sf = visitor
        .visit_node(Some(sf.as_node()))
        .map_or(sf, |n| n.as_source_file_p());
    let opts = PrinterOptions {
        remove_comments: true,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(opts, PrintHandlers::default(), Some(ctx));
    printer.emit_source_file(transformed_sf)
}

/// 1:1 port of `looseMatch(expected)` from `debug_transform_spec.ts`: matches `expected` against
/// `actual` while tolerating `/* @ts-ignore */ `, whitespace inside `(...)`, and optional `, }`
/// spacing.
pub fn loose_match(actual: &str, expected: &str) -> bool {
    fn normalize_loose(s: &str) -> String {
        let s = s.replace("/* @ts-ignore */ ", "");
        let mut out = String::with_capacity(s.len());
        let chars: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '(' {
                out.push('(');
                i += 1;
                while i < chars.len() && chars[i].is_whitespace() {
                    i += 1;
                }
                continue;
            }
            if c.is_whitespace() {
                let mut j = i;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if j < chars.len() && (chars[j] == ')' || chars[j] == '}') {
                    if chars[j] == '}' && out.ends_with(',') {
                        out.pop();
                    }
                    if chars[j] == '}' && !out.ends_with('{') && !out.ends_with(' ') {
                        out.push(' ');
                    }
                    out.push(chars[j]);
                    i = j + 1;
                    continue;
                }
                out.push(' ');
                i = j;
                continue;
            }
            if c == ',' && i + 1 < chars.len() && chars[i + 1] == '}' {
                i += 1;
                continue;
            }
            out.push(c);
            i += 1;
        }
        out
    }

    let norm_actual = normalize_loose(&clean_newlines(actual));
    let norm_expected = normalize_loose(&clean_newlines(expected));
    norm_actual.contains(&norm_expected)
}
