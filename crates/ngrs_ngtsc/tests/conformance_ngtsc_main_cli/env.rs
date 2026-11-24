//! 1:1 port of `@angular/compiler-cli/test/ngtsc/env.ts` (`NgtscTestEnvironment`,
//! `MultiCompileHostExt`, `FileNameToModuleNameHost`, lightweight `@angular/core` +
//! `@angular/common` + `rxjs` + ES/DOM `.d.ts` stubs, enforcing `no_lib: Tristate::True` and
//! `single_threaded: Tristate::True` at all times).

#![allow(dead_code, clippy::needless_pass_by_value, clippy::wildcard_imports)]

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use ngrs_ngtsc::core::{
    FileNameToModuleNameFn, NgCompiler, NgCompilerHost, NgCustomTransformers, WriteFileCallbackFn,
};
use ngrs_ngtsc::diagnostics::{NgDiagnostic, NgDiagnosticCategory};
use ngrs_ngtsc::extract_i18n::main_xi18n;
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileSystem, into_tsrs_vfs, relative_from, set_file_system,
};
use ngrs_ngtsc::indexer::IndexedComponent;
use ngrs_ngtsc::perform_compile::{
    ParsedConfiguration, PerformCompilationOptions, PriorCompilationState, perform_compilation,
};
use ngrs_ngtsc::reflection::{ClassDeclaration, DeclarationNode};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::{Map as JsonMap, Value as JsonValue, json};
use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_compiler::{CompilerHost, Program};
use tsrs_core::{P, Tristate};

/// Lightweight ES + DOM global declarations loaded at `/__minimal_lib__.d.ts` as a top-level
/// ambient script so `no_lib: Tristate::True` never loads bundled `lib.dom.d.ts` while providing
/// full built-in global types to user `.ts` files AND `.ngtypecheck.ts` shims!
pub const MINIMAL_GLOBAL_DTS: &str = r#"
interface Object {
    constructor: Function;
    toString(): string;
    valueOf(): Object;
    hasOwnProperty(v: string | number | symbol): boolean;
}
interface ObjectConstructor {
    new(value?: any): Object;
    (): any;
    readonly prototype: Object;
    assign<T extends {}, U>(target: T, source: U): T & U;
    keys(o: object): string[];
    values<T>(o: { [s: string]: T } | ArrayLike<T>): T[];
    entries<T>(o: { [s: string]: T } | ArrayLike<T>): [string, T][];
    freeze<T>(o: T): Readonly<T>;
    create(o: object | null): any;
    defineProperty<T>(o: T, p: PropertyKey, attributes: any): T;
}
declare var Object: ObjectConstructor;

interface Function {
    apply(this: Function, thisArg: any, argArray?: any): any;
    call(this: Function, thisArg: any, ...argArray: any[]): any;
    bind(this: Function, thisArg: any, ...argArray: any[]): any;
    prototype: any;
    readonly name: string;
    readonly length: number;
}
interface CallableFunction extends Function {}
interface NewableFunction extends Function {}
interface FunctionConstructor {
    new(...args: string[]): Function;
    (...args: string[]): Function;
    readonly prototype: Function;
}
declare var Function: FunctionConstructor;

interface IArguments {
    [index: number]: any;
    length: number;
    callee: Function;
}
type PropertyKey = string | number | symbol;

interface Number {
    toFixed(fractionDigits?: number): string;
    toString(radix?: number): string;
    valueOf(): number;
}
interface NumberConstructor {
    new(value?: any): Number;
    (value?: any): number;
    readonly prototype: Number;
    isNaN(number: unknown): boolean;
    parseInt(string: string, radix?: number): number;
    parseFloat(string: string): number;
}
declare var Number: NumberConstructor;
declare function parseInt(string: string, radix?: number): number;
declare function parseFloat(string: string): number;
declare function isNaN(number: number): boolean;

interface Boolean {
    valueOf(): boolean;
}
interface BooleanConstructor {
    new(value?: any): Boolean;
    <T>(value?: T): boolean;
    readonly prototype: Boolean;
}
declare var Boolean: BooleanConstructor;

interface Symbol {
    readonly description: string | undefined;
    toString(): string;
    valueOf(): symbol;
}
interface SymbolConstructor {
    readonly iterator: unique symbol;
    readonly asyncIterator: unique symbol;
    for(key: string): symbol;
    (description?: string | number): symbol;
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
interface Iterator<T, TReturn = any, TNext = any> {
    next(...args: [] | [TNext]): IteratorResult<T, TReturn>;
}
interface Iterable<T, TReturn = any, TNext = any> {
    [Symbol.iterator](): Iterator<T, TReturn, TNext>;
}
interface IterableIterator<T, TReturn = any, TNext = any> extends Iterator<T, TReturn, TNext> {
    [Symbol.iterator](): IterableIterator<T, TReturn, TNext>;
}
interface AsyncIterator<T, TReturn = any, TNext = any> {
    next(...args: [] | [TNext]): Promise<IteratorResult<T, TReturn>>;
}
interface AsyncIterable<T, TReturn = any, TNext = any> {
    [Symbol.asyncIterator](): AsyncIterator<T, TReturn, TNext>;
}

interface ArrayLike<T> {
    readonly length: number;
    readonly [n: number]: T;
}
interface TemplateStringsArray extends ReadonlyArray<string> {
    readonly raw: readonly string[];
}

interface String {
    readonly length: number;
    charAt(pos: number): string;
    indexOf(searchString: string, position?: number): number;
    slice(start?: number, end?: number): string;
    substring(start: number, end?: number): string;
    toLowerCase(): string;
    toUpperCase(): string;
    trim(): string;
    split(separator: string | RegExp, limit?: number): string[];
    replace(searchValue: string | RegExp, replaceValue: string): string;
    includes(searchString: string, position?: number): boolean;
    startsWith(searchString: string, position?: number): boolean;
    endsWith(searchString: string, endPosition?: number): boolean;
    [index: number]: string;
    [Symbol.iterator](): IterableIterator<string>;
}
interface StringConstructor {
    new(value?: any): String;
    (value?: any): string;
    readonly prototype: String;
}
declare var String: StringConstructor;

interface ReadonlyArray<T> {
    readonly length: number;
    readonly [n: number]: T;
    [Symbol.iterator](): IterableIterator<T>;
    indexOf(searchElement: T, fromIndex?: number): number;
    includes(searchElement: T, fromIndex?: number): boolean;
    slice(start?: number, end?: number): T[];
    concat(...items: (T | ConcatArray<T>)[]): T[];
    join(separator?: string): string;
    forEach(callbackfn: (value: T, index: number, array: readonly T[]) => void, thisArg?: any): void;
    map<U>(callbackfn: (value: T, index: number, array: readonly T[]) => U, thisArg?: any): U[];
    filter<S extends T>(predicate: (value: T, index: number, array: readonly T[]) => value is S, thisArg?: any): S[];
    filter(predicate: (value: T, index: number, array: readonly T[]) => unknown, thisArg?: any): T[];
    some(predicate: (value: T, index: number, array: readonly T[]) => unknown, thisArg?: any): boolean;
    every(predicate: (value: T, index: number, array: readonly T[]) => unknown, thisArg?: any): boolean;
    find<S extends T>(predicate: (value: T, index: number, obj: readonly T[]) => value is S): S | undefined;
    find(predicate: (value: T, index: number, obj: readonly T[]) => unknown): T | undefined;
}
interface ConcatArray<T> {
    readonly length: number;
    readonly [n: number]: T;
    join(separator?: string): string;
    slice(start?: number, end?: number): T[];
}
interface Array<T> {
    length: number;
    [n: number]: T;
    [Symbol.iterator](): IterableIterator<T>;
    push(...items: T[]): number;
    pop(): T | undefined;
    shift(): T | undefined;
    unshift(...items: T[]): number;
    concat(...items: (T | ConcatArray<T>)[]): T[];
    join(separator?: string): string;
    slice(start?: number, end?: number): T[];
    splice(start: number, deleteCount?: number, ...items: T[]): T[];
    indexOf(searchElement: T, fromIndex?: number): number;
    includes(searchElement: T, fromIndex?: number): boolean;
    forEach(callbackfn: (value: T, index: number, array: T[]) => void, thisArg?: any): void;
    map<U>(callbackfn: (value: T, index: number, array: T[]) => U, thisArg?: any): U[];
    filter<S extends T>(predicate: (value: T, index: number, array: T[]) => value is S, thisArg?: any): S[];
    filter(predicate: (value: T, index: number, array: T[]) => unknown, thisArg?: any): T[];
    some(predicate: (value: T, index: number, array: T[]) => unknown, thisArg?: any): boolean;
    every(predicate: (value: T, index: number, array: T[]) => unknown, thisArg?: any): boolean;
    find<S extends T>(predicate: (value: T, index: number, obj: T[]) => value is S): S | undefined;
    find(predicate: (value: T, index: number, obj: T[]) => unknown): T | undefined;
    reduce<U>(callbackfn: (previousValue: U, currentValue: T, currentIndex: number, array: T[]) => U, initialValue: U): U;
}
interface ArrayConstructor {
    new<T>(...items: T[]): T[];
    <T>(...items: T[]): T[];
    readonly prototype: any[];
    isArray(arg: any): arg is any[];
    from<T>(iterable: Iterable<T> | ArrayLike<T>): T[];
}
declare var Array: ArrayConstructor;

interface RegExp {
    exec(string: string): RegExpExecArray | null;
    test(string: string): boolean;
    readonly source: string;
}
interface RegExpExecArray extends Array<string> {
    index: number;
    input: string;
}
interface RegExpConstructor {
    new(pattern: RegExp | string, flags?: string): RegExp;
    (pattern: RegExp | string, flags?: string): RegExp;
    readonly prototype: RegExp;
}
declare var RegExp: RegExpConstructor;

interface Date {
    getTime(): number;
    toISOString(): string;
}
interface DateConstructor {
    new(): Date;
    new(value: number | string | Date): Date;
    readonly prototype: Date;
    now(): number;
}
declare var Date: DateConstructor;

interface Error {
    name: string;
    message: string;
    stack?: string;
}
interface ErrorConstructor {
    new(message?: string): Error;
    (message?: string): Error;
    readonly prototype: Error;
}
declare var Error: ErrorConstructor;

interface PromiseLike<T> {
    then<TResult1 = T, TResult2 = never>(
        onfulfilled?: ((value: T) => TResult1 | PromiseLike<TResult1>) | undefined | null,
        onrejected?: ((reason: any) => TResult2 | PromiseLike<TResult2>) | undefined | null
    ): PromiseLike<TResult1 | TResult2>;
}
interface Promise<T> extends PromiseLike<T> {
    then<TResult1 = T, TResult2 = never>(
        onfulfilled?: ((value: T) => TResult1 | PromiseLike<TResult1>) | undefined | null,
        onrejected?: ((reason: any) => TResult2 | PromiseLike<TResult2>) | undefined | null
    ): Promise<TResult1 | TResult2>;
    catch<TResult = never>(
        onrejected?: ((reason: any) => TResult | PromiseLike<TResult>) | undefined | null
    ): Promise<T | TResult>;
    finally(onfinally?: (() => void) | undefined | null): Promise<T>;
}
interface PromiseConstructor {
    readonly prototype: Promise<any>;
    new<T>(executor: (resolve: (value: T | PromiseLike<T>) => void, reject: (reason?: any) => void) => void): Promise<T>;
    resolve(): Promise<void>;
    resolve<T>(value: T | PromiseLike<T>): Promise<Awaited<T>>;
    reject<T = never>(reason?: any): Promise<T>;
    all<T extends readonly unknown[] | []>(values: T): Promise<{ -readonly [P in keyof T]: Awaited<T[P]> }>;
}
declare var Promise: PromiseConstructor;

type Awaited<T> = T extends null | undefined ? T : T extends object & { then(onfulfilled: infer F, ...args: infer _): any } ? F extends ((value: infer V, ...args: infer _) => any) ? Awaited<V> : never : T;

interface ReadonlyMap<K, V> {
    forEach(callbackfn: (value: V, key: K, map: ReadonlyMap<K, V>) => void, thisArg?: any): void;
    get(key: K): V | undefined;
    has(key: K): boolean;
    readonly size: number;
    [Symbol.iterator](): IterableIterator<[K, V]>;
}
interface Map<K, V> extends ReadonlyMap<K, V> {
    clear(): void;
    delete(key: K): boolean;
    set(key: K, value: V): this;
}
interface MapConstructor {
    new<K = any, V = any>(entries?: readonly (readonly [K, V])[] | null): Map<K, V>;
    readonly prototype: Map<any, any>;
}
declare var Map: MapConstructor;

interface ReadonlySet<T> {
    has(value: T): boolean;
    readonly size: number;
    [Symbol.iterator](): IterableIterator<T>;
}
interface Set<T> extends ReadonlySet<T> {
    add(value: T): this;
    clear(): void;
    delete(value: T): boolean;
}
interface SetConstructor {
    new<T = any>(values?: readonly T[] | null): Set<T>;
    readonly prototype: Set<any>;
}
declare var Set: SetConstructor;

type Partial<T> = { [P in keyof T]?: T[P] };
type Required<T> = { [P in keyof T]-?: T[P] };
type Readonly<T> = { readonly [P in keyof T]: T[P] };
type Pick<T, K extends keyof T> = { [P in K]: T[P] };
type Record<K extends keyof any, T> = { [P in K]: T };
type Exclude<T, U> = T extends U ? never : T;
type Extract<T, U> = T extends U ? T : never;
type Omit<T, K extends keyof any> = Pick<T, Exclude<keyof T, K>>;
type NonNullable<T> = T extends null | undefined ? never : T;
type Parameters<T extends (...args: any) => any> = T extends (...args: infer P) => any ? P : never;
type ReturnType<T extends (...args: any) => any> = T extends (...args: any) => infer R ? R : any;
type InstanceType<T extends abstract new (...args: any) => any> = T extends abstract new (...args: any) => infer R ? R : any;
type Uppercase<S extends string> = intrinsic;
type Lowercase<S extends string> = intrinsic;
type Capitalize<S extends string> = intrinsic;
type Uncapitalize<S extends string> = intrinsic;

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

// Minimal DOM declarations
interface EventTarget {
    addEventListener(type: string, listener: any, options?: any): void;
    removeEventListener(type: string, listener: any, options?: any): void;
    dispatchEvent(event: Event): boolean;
}
interface Event {
    readonly type: string;
    readonly target: EventTarget | null;
    readonly currentTarget: EventTarget | null;
    preventDefault(): void;
    stopPropagation(): void;
}
interface CustomEvent<T = any> extends Event {
    readonly detail: T;
}
interface UIEvent extends Event {}
interface MouseEvent extends UIEvent {
    readonly clientX: number;
    readonly clientY: number;
    readonly button: number;
}
interface KeyboardEvent extends UIEvent {
    readonly key: string;
    readonly code: string;
}
interface FocusEvent extends UIEvent {}
interface InputEvent extends UIEvent {
    readonly data: string | null;
}
interface SubmitEvent extends Event {}
interface AnimationEvent extends Event {}
interface TransitionEvent extends Event {}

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

interface Node extends EventTarget {
    readonly nodeName: string;
    readonly parentNode: Node | null;
    textContent: string | null;
}
interface DOMTokenList {
    readonly length: number;
    value: string;
    add(...tokens: string[]): void;
    remove(...tokens: string[]): void;
    contains(token: string): boolean;
    toggle(token: string, force?: boolean): boolean;
}
interface Element extends Node {
    id: string;
    className: string;
    readonly classList: DOMTokenList;
    innerHTML: string;
    getAttribute(qualifiedName: string): string | null;
    setAttribute(qualifiedName: string, value: string): void;
}
interface HTMLElement extends Element {
    title: string;
    lang: string;
    dir: string;
    hidden: boolean;
    tabIndex: number;
    style: any;
    click(): void;
    focus(): void;
    blur(): void;
    addEventListener<K extends keyof HTMLElementEventMap>(type: K, listener: (this: HTMLElement, ev: HTMLElementEventMap[K]) => any, options?: any): void;
    addEventListener(type: string, listener: (evt: Event) => void, options?: any): void;
}
interface SVGElement extends Element {}
interface MathMLElement extends Element {}
interface HTMLInputElement extends HTMLElement {
    value: string;
    checked: boolean;
    disabled: boolean;
    type: string;
    name: string;
    placeholder: string;
    readOnly: boolean;
    required: boolean;
    valueAsNumber: number;
}
interface HTMLButtonElement extends HTMLElement {
    disabled: boolean;
    type: string;
    value: string;
}
interface HTMLSelectElement extends HTMLElement {
    value: string;
    disabled: boolean;
    selectedIndex: number;
}
interface HTMLOptionElement extends HTMLElement {
    value: string;
    selected: boolean;
    disabled: boolean;
}
interface HTMLTextAreaElement extends HTMLElement {
    value: string;
    disabled: boolean;
    rows: number;
    cols: number;
}
interface HTMLAnchorElement extends HTMLElement {
    href: string;
    target: string;
    rel: string;
}
interface HTMLImageElement extends HTMLElement {
    src: string;
    alt: string;
    width: number;
    height: number;
}
interface HTMLIFrameElement extends HTMLElement {
    src: string;
    srcdoc: string;
    allow: string;
    readonly sandbox: any;
    credentialless: boolean;
}
interface HTMLFormElement extends HTMLElement {
    action: string;
    method: string;
}
interface HTMLDivElement extends HTMLElement {}
interface HTMLSpanElement extends HTMLElement {}
interface HTMLParagraphElement extends HTMLElement {}
interface HTMLHeadingElement extends HTMLElement {}
interface HTMLUListElement extends HTMLElement {}
interface HTMLLIElement extends HTMLElement {}
interface HTMLLabelElement extends HTMLElement {
    htmlFor: string;
}
interface HTMLTableElement extends HTMLElement {}
interface HTMLTableRowElement extends HTMLElement {}
interface HTMLTableCellElement extends HTMLElement {
    colSpan: number;
    rowSpan: number;
}
interface HTMLTemplateElement extends HTMLElement {}
interface HTMLAudioElement extends HTMLElement {
    src: string;
}
interface HTMLVideoElement extends HTMLElement {
    src: string;
}
interface HTMLCanvasElement extends HTMLElement {
    width: number;
    height: number;
}

interface HTMLElementTagNameMap {
    a: HTMLAnchorElement;
    audio: HTMLAudioElement;
    button: HTMLButtonElement;
    canvas: HTMLCanvasElement;
    div: HTMLDivElement;
    form: HTMLFormElement;
    h1: HTMLHeadingElement;
    h2: HTMLHeadingElement;
    h3: HTMLHeadingElement;
    iframe: HTMLIFrameElement;
    img: HTMLImageElement;
    input: HTMLInputElement;
    label: HTMLLabelElement;
    li: HTMLLIElement;
    option: HTMLOptionElement;
    p: HTMLParagraphElement;
    select: HTMLSelectElement;
    span: HTMLSpanElement;
    table: HTMLTableElement;
    td: HTMLTableCellElement;
    template: HTMLTemplateElement;
    textarea: HTMLTextAreaElement;
    th: HTMLTableCellElement;
    tr: HTMLTableRowElement;
    ul: HTMLUListElement;
    video: HTMLVideoElement;
}

interface Document extends Node {
    createElement<K extends keyof HTMLElementTagNameMap>(tagName: K): HTMLElementTagNameMap[K];
    createElement(tagName: string): HTMLElement;
}
interface Window extends EventTarget {
    readonly document: Document;
}

interface Math {
    readonly E: number;
    readonly LN10: number;
    readonly LN2: number;
    readonly LOG2E: number;
    readonly LOG10E: number;
    readonly PI: number;
    readonly SQRT1_2: number;
    readonly SQRT2: number;
    abs(x: number): number;
    acos(x: number): number;
    asin(x: number): number;
    atan(x: number): number;
    atan2(y: number, x: number): number;
    ceil(x: number): number;
    cos(x: number): number;
    exp(x: number): number;
    floor(x: number): number;
    log(x: number): number;
    max(...values: number[]): number;
    min(...values: number[]): number;
    pow(x: number, y: number): number;
    random(): number;
    round(x: number): number;
    sign(x: number): number;
    sin(x: number): number;
    sqrt(x: number): number;
    tan(x: number): number;
    trunc(x: number): number;
}
declare var Math: Math;
declare function setTimeout(handler: (...args: any[]) => void, timeout?: number, ...args: any[]): any;
declare function clearTimeout(id?: any): void;
declare function setInterval(handler: (...args: any[]) => void, timeout?: number, ...args: any[]): any;
declare function clearInterval(id?: any): void;
declare var document: Document;
declare var window: Window;
declare var console: {
    log(...data: any[]): void;
    warn(...data: any[]): void;
    error(...data: any[]): void;
};
declare var $localize: {
    (messageParts: TemplateStringsArray, ...expressions: readonly any[]): string;
    translate?: any;
};
declare var ngDevMode: boolean | undefined;
declare var ngJitMode: boolean | undefined;
declare var ngI18nClosureMode: boolean | undefined;
declare var goog: {
    getMsg(str: string, values?: Record<string, any>, options?: Record<string, any>): string;
};
"#;

/// Comprehensive lightweight `@angular/core` `.d.ts` stub for conformance tests.
pub const FAKE_ANGULAR_CORE_DTS: &str = r#"
import {Subject, Subscription} from 'rxjs';

export interface Type<T> extends Function {
    new (...args: any[]): T;
}
export type AbstractType<T> = abstract new (...args: any[]) => T;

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
export declare const Service: InjectableDecorator;
export interface AnimationCallbackEvent {
    target: Element;
    animationComplete(): void;
}
export interface NgModuleDecorator {
    (obj?: any): any;
    new (obj?: any): any;
}
export declare const NgModule: NgModuleDecorator;
export interface InputDecorator {
    (aliasOrOpts?: any): any;
    new (aliasOrOpts?: any): any;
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
export interface ParameterFlagDecorator {
    (): any;
    new (): any;
}
export declare const Optional: ParameterFlagDecorator;
export declare const Self: ParameterFlagDecorator;
export declare const SkipSelf: ParameterFlagDecorator;
export declare const Host: ParameterFlagDecorator;
export interface AttributeDecorator {
    (attributeName: string): any;
    new (attributeName: string): any;
}
export declare const Attribute: AttributeDecorator;
export declare function forwardRef(forwardRefFn: () => any): Type<any>;
export declare function resolveForwardRef<T>(type: T): T;
export declare function inject<T>(token: any, options?: any): T;

export declare class InjectionToken<T = any> {
    readonly _desc: string;
    readonly ɵprov?: unknown;
    constructor(desc: string, options?: { providedIn?: Type<any> | 'root' | 'platform' | 'any' | null; factory: () => T });
}
export abstract class Injector {
    abstract get<T>(token: any, notFoundValue?: T, options?: any): T;
    static create(options: any, parent?: Injector): Injector;
}
export abstract class EnvironmentInjector extends Injector {}
export declare class ElementRef<T = any> {
    nativeElement: T;
    constructor(nativeElement: T);
}
export abstract class TemplateRef<C = any> {
    abstract readonly elementRef: ElementRef;
    abstract createEmbeddedView(context: C, injector?: Injector): EmbeddedViewRef<C>;
}
export interface ViewRef {
    destroy(): void;
    readonly destroyed: boolean;
}
export interface EmbeddedViewRef<C> extends ViewRef {
    context: C;
    readonly rootNodes: any[];
}
export abstract class ViewContainerRef {
    abstract clear(): void;
    abstract createEmbeddedView<C>(templateRef: TemplateRef<C>, context?: C, options?: any): EmbeddedViewRef<C>;
    abstract createComponent<C>(componentType: Type<C>, options?: any): ComponentRef<C>;
}
export abstract class ComponentRef<C> {
    abstract readonly instance: C;
    abstract readonly location: ElementRef;
    abstract destroy(): void;
}
export abstract class ChangeDetectorRef {
    abstract markForCheck(): void;
    abstract detach(): void;
    abstract detectChanges(): void;
    abstract checkNoChanges(): void;
    abstract reattach(): void;
}
export abstract class Renderer2 {}
export declare class NgZone {
    run<T>(fn: (...args: any[]) => T, applyThis?: any, applyArgs?: any[]): T;
    runOutsideAngular<T>(fn: (...args: any[]) => T): T;
}
export declare class ApplicationRef {}
export abstract class DestroyRef {
    abstract onDestroy(callback: () => void): () => void;
}

export declare class SimpleChange {
    previousValue: any;
    currentValue: any;
    firstChange: boolean;
    constructor(previousValue: any, currentValue: any, firstChange: boolean);
    isFirstChange(): boolean;
}
export interface SimpleChanges {
    [propName: string]: SimpleChange;
}
export interface OnChanges {
    ngOnChanges(changes: SimpleChanges): void;
}
export interface OnInit {
    ngOnInit(): void;
}
export interface DoCheck {
    ngDoCheck(): void;
}
export interface AfterContentInit {
    ngAfterContentInit(): void;
}
export interface AfterContentChecked {
    ngAfterContentChecked(): void;
}
export interface AfterViewInit {
    ngAfterViewInit(): void;
}
export interface AfterViewChecked {
    ngAfterViewChecked(): void;
}
export interface OnDestroy {
    ngOnDestroy(): void;
}

export interface PipeTransform {
    transform(value: any, ...args: any[]): any;
}
export interface OutputRefSubscription {
    unsubscribe(): void;
}
export interface OutputRef<T> {
    subscribe(callback: (value: T) => void): OutputRefSubscription;
}
export interface EventEmitter<T> extends Subject<T>, OutputRef<T> {
    new (isAsync?: boolean): EventEmitter<T>;
    emit(value?: T): void;
    subscribe(next?: (value: T) => void, error?: (error: any) => void, complete?: () => void): Subscription;
    subscribe(observerOrNext?: any, error?: any, complete?: any): Subscription;
}
export declare const EventEmitter: {
    new (isAsync?: boolean): EventEmitter<any>;
    new <T>(isAsync?: boolean): EventEmitter<T>;
    readonly prototype: EventEmitter<any>;
};
export declare class QueryList<T> implements Iterable<T> {
    readonly dirty: boolean;
    readonly results: Array<T>;
    readonly changes: any;
    readonly length: number;
    readonly first: T;
    readonly last: T;
    get(index: number): T | undefined;
    map<U>(fn: (item: T, index: number, array: T[]) => U): U[];
    filter(fn: (item: T, index: number, array: T[]) => boolean): T[];
    find(fn: (item: T, index: number, array: T[]) => boolean): T | undefined;
    forEach(fn: (item: T, index: number, array: T[]) => void): void;
    toArray(): T[];
    [Symbol.iterator](): Iterator<T>;
}

export type NgIterable<T> = Array<T> | Iterable<T>;
export interface TrackByFunction<T> {
    <U extends T>(index: number, item: T & U): any;
}

export type Provider = any;
export type EnvironmentProviders = any;
export interface ModuleWithProviders<T> {
    ngModule: Type<T>;
    providers?: Provider[];
}
export interface SchemaMetadata {
    name: string;
}
export declare const CUSTOM_ELEMENTS_SCHEMA: SchemaMetadata;
export declare const NO_ERRORS_SCHEMA: SchemaMetadata;
export declare const LOCALE_ID: InjectionToken<string>;
export declare const APP_ID: InjectionToken<string>;
export declare const DOCUMENT: InjectionToken<Document>;

export declare enum ChangeDetectionStrategy {
    OnPush = 0,
    Default = 1,
    Eager = 1,
}
export declare enum ViewEncapsulation {
    Emulated = 0,
    None = 2,
    ShadowDom = 3,
    ExperimentalIsolatedShadowDom = 4,
}
export declare enum SecurityContext {
    NONE = 0,
    HTML = 1,
    STYLE = 2,
    SCRIPT = 3,
    URL = 4,
    RESOURCE_URL = 5,
}

export declare function booleanAttribute(value: unknown): boolean;
export declare function numberAttribute(value: unknown, fallbackValue?: number): number;

// Signals, Signal Inputs, Model Inputs, Outputs & Signal Queries
export declare const ɵINPUT_SIGNAL_BRAND_WRITE_TYPE: unique symbol;
export declare const ɵSIGNAL: unique symbol;

export interface Signal<T> {
    (): T;
    readonly [ɵSIGNAL]: unknown;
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
export interface InputFunction {
    <T>(): InputSignal<T | undefined>;
    <T>(initialValue: T, opts?: InputOptionsWithoutTransform<T>): InputSignal<T>;
    <T>(initialValue: undefined, opts: InputOptionsWithoutTransform<T>): InputSignal<T | undefined>;
    <T, TransformT>(initialValue: T, opts: InputOptionsWithTransform<T, TransformT>): InputSignalWithTransform<T, TransformT>;
    <T, TransformT>(initialValue: undefined, opts: InputOptionsWithTransform<T | undefined, TransformT>): InputSignalWithTransform<T | undefined, TransformT>;
    required: {
        <T>(opts?: InputOptionsWithoutTransform<T>): InputSignal<T>;
        <T, TransformT>(opts: InputOptionsWithTransform<T, TransformT>): InputSignalWithTransform<T, TransformT>;
    };
}
export declare const input: InputFunction;

export interface ModelOptions {
    alias?: string;
    debugName?: string;
}
export interface ModelSignal<T> extends WritableSignal<T>, OutputRef<T> {
    [ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]: T;
}
export interface ModelFunction {
    <T>(): ModelSignal<T | undefined>;
    <T>(initialValue: T, opts?: ModelOptions): ModelSignal<T>;
    required<T>(opts?: ModelOptions): ModelSignal<T>;
}
export declare const model: ModelFunction;

export interface OutputOptions {
    alias?: string;
}
export declare class OutputEmitterRef<T> implements OutputRef<T> {
    subscribe(callback: (value: T) => void): OutputRefSubscription;
    emit(value: T): void;
}
export declare function output<T = void>(opts?: OutputOptions): OutputEmitterRef<T>;

export interface SignalQueryFunction {
    <LocatorT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts?: { debugName?: string }): Signal<LocatorT | undefined>;
    <LocatorT, ReadT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts: { read: Type<ReadT> | AbstractType<ReadT> | InjectionToken<ReadT>; debugName?: string }): Signal<ReadT | undefined>;
    required: {
        <LocatorT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts?: { debugName?: string }): Signal<LocatorT>;
        <LocatorT, ReadT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts: { read: Type<ReadT> | AbstractType<ReadT> | InjectionToken<ReadT>; debugName?: string }): Signal<ReadT>;
    };
}
export declare const viewChild: SignalQueryFunction;
export declare const contentChild: {
    <LocatorT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts?: { descendants?: boolean; debugName?: string }): Signal<LocatorT | undefined>;
    <LocatorT, ReadT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts: { descendants?: boolean; read: Type<ReadT> | AbstractType<ReadT> | InjectionToken<ReadT>; debugName?: string }): Signal<ReadT | undefined>;
    required: {
        <LocatorT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts?: { descendants?: boolean; debugName?: string }): Signal<LocatorT>;
        <LocatorT, ReadT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts: { descendants?: boolean; read: Type<ReadT> | AbstractType<ReadT> | InjectionToken<ReadT>; debugName?: string }): Signal<ReadT>;
    };
};
export declare function viewChildren<LocatorT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts?: { debugName?: string }): Signal<readonly LocatorT[]>;
export declare function viewChildren<LocatorT, ReadT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts: { read: Type<ReadT> | AbstractType<ReadT> | InjectionToken<ReadT>; debugName?: string }): Signal<readonly ReadT[]>;
export declare function contentChildren<LocatorT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts?: { descendants?: boolean; debugName?: string }): Signal<readonly LocatorT[]>;
export declare function contentChildren<LocatorT, ReadT>(locator: Type<LocatorT> | AbstractType<LocatorT> | InjectionToken<LocatorT> | string, opts: { descendants?: boolean; read: Type<ReadT> | AbstractType<ReadT> | InjectionToken<ReadT>; debugName?: string }): Signal<readonly ReadT[]>;

export declare function signal<T>(initialValue: T, options?: any): WritableSignal<T>;
export declare function computed<T>(computation: () => T, options?: any): Signal<T>;
export declare function effect(effectFn: (onCleanup: any) => void, options?: any): any;
export declare function linkedSignal<D>(computation: () => D, options?: any): WritableSignal<D>;
export declare function untracked<T>(nonReactiveReadsFn: () => T): T;

export type ɵUnwrapDirectiveSignalInputs<Dir, Fields extends keyof Dir> = {
    [P in Fields]: Dir[P] extends InputSignalWithTransform<any, infer WriteT> ? WriteT : Dir[P];
};
export type ɵUnwrapWritableSignal<Field> = Field extends WritableSignal<infer T> ? T : Field;

// Ivy Declaration Types & Runtime Instructions
export type ɵɵFactoryDeclaration<T, CtorDependencies> = any;
export type ɵɵComponentDeclaration<T, Selector, ExportAs, Inputs, Outputs, Queries, NgContentSelectors, IsStandalone = boolean, HostDirectives = never, Signal = boolean> = any;
export type ɵɵDirectiveDeclaration<T, Selector, ExportAs, Inputs, Outputs, Queries, IsStandalone = boolean, HostDirectives = never, Signal = boolean> = any;
export type ɵɵPipeDeclaration<T, Name, IsStandalone = boolean> = any;
export type ɵɵInjectorDeclaration<T> = any;
export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = any;
export type ɵɵInjectableDeclaration<T> = any;
export type ɵɵComponentDefWithMeta<T, Selector, ExportAs, Inputs, Outputs, Queries, NgContentSelectors = any, IsStandalone = boolean, HostDirectives = never, Signal = boolean> = any;
export type ɵɵDirectiveDefWithMeta<T, Selector, ExportAs, Inputs, Outputs, Queries, IsStandalone = boolean, HostDirectives = never, Signal = boolean> = any;
export type ɵɵPipeDefWithMeta<T, Name, IsStandalone = boolean> = any;
export type ɵɵNgModuleDefWithMeta<T, Declarations, Imports, Exports> = any;

export declare function ɵsetClassMetadata(type: any, decorators: any, ctorParameters?: any, propDecorators?: any): void;
export declare function ɵsetClassMetadataAsync(type: any, dependencyLoader: () => Promise<any[]>, metadataSetter: (...deps: any[]) => void): void;
export declare function ɵsetClassDebugInfo(type: any, info: any): void;
export declare function ɵɵdefineComponent(def: any): any;
export declare function ɵɵdefineDirective(def: any): any;
export declare function ɵɵdefinePipe(def: any): any;
export declare function ɵɵdefineInjectable(def: any): any;
export declare function ɵɵdefineInjector(def: any): any;
export declare function ɵɵdefineNgModule(def: any): any;
export declare function ɵɵsetComponentScope(type: any, directives: any, pipes: any): void;
export declare function ɵɵsetNgModuleScope(type: any, scope: any): void;
export declare function ɵɵFactoryTarget(): any;
export declare function ɵɵdirectiveInject(token: any, flags?: number): any;
export declare function ɵɵinject(token: any, flags?: number): any;
export declare function ɵɵinjectAttribute(attrNameToInject: string): string | null;
export declare function ɵɵinvalidFactory(): never;
export declare function ɵɵinvalidFactoryDep(index: number): never;
export declare function ɵɵgetInheritedFactory(type: any): (t?: any) => any;
export declare function ɵassertType<T>(value: unknown): asserts value is T;
export declare function ɵunwrapWritableSignal<T>(value: T): T extends WritableSignal<infer U> ? U : T;
export type ɵɵInjectorDef<T> = any;
export declare const ɵɵControlFeature: any;
export declare const ɵɵExternalStylesFeature: any;
export declare const ɵɵHostDirectivesFeature: any;
export declare const ɵɵInheritDefinitionFeature: any;
export declare const ɵɵNgOnChangesFeature: any;
export declare const ɵɵProvidersFeature: any;
export declare const ɵɵStandaloneFeature: any;
export declare const ɵɵCopyDefinitionFeature: any;
export declare function ɵɵadvance(delta?: number): void;
export declare function ɵɵanimateEnter(value: any): any;
export declare function ɵɵanimateEnterListener(fn: any): any;
export declare function ɵɵanimateLeave(value: any): any;
export declare function ɵɵanimateLeaveListener(fn: any): any;
export declare function ɵɵariaProperty(propName: string, value: any): any;
export declare function ɵɵarrowFunction(slotOffset: number, factory: any, context: any): any;
export declare function ɵɵattachSourceLocations(filePath: string, locations: any): void;
export declare function ɵɵattribute(name: string, value: any, sanitizer?: any, namespace?: string): any;
export declare function ɵɵboundaryCreate(...args: any[]): any;
export declare function ɵɵboundaryUpdate(...args: any[]): any;
export declare function ɵɵclassMap(classes: any): void;
export declare function ɵɵclassProp(className: string, value: boolean | undefined | null): any;
export declare function ɵɵcomponentInstance(): any;
export declare function ɵɵconditional(matchingIndex: number, contextValue?: any): void;
export declare function ɵɵconditionalBranchCreate(index: number, templateFn: any, decls: number, vars: number, tagName?: string | null, attrsIndex?: number | null, localRefsIndex?: number | null, localRefExtractor?: any): any;
export declare function ɵɵconditionalCreate(index: number, templateFn: any, decls: number, vars: number, tagName?: string | null, attrsIndex?: number | null, localRefsIndex?: number | null, localRefExtractor?: any): any;
export declare function ɵɵcontentQuery(directiveIndex: number, predicate: any, flags: number, read?: any): typeof ɵɵcontentQuery;
export declare function ɵɵcontentQuerySignal(directiveIndex: number, target: any, predicate: any, flags: number, read?: any): any;
export declare function ɵɵcontrol(): void;
export declare function ɵɵcontrolCreate(): void;
export declare function ɵɵdeclareLet(index: number): any;
export declare function ɵɵdefer(index: number, primaryIndex: number, dependencyResolverFn?: any, loadingIndex?: number | null, placeholderIndex?: number | null, errorIndex?: number | null, loadingMinimumTime?: any, loadingAfterTime?: any, placeholderMinimumTime?: any, flags?: number): void;
export declare function ɵɵdeferEnableTimerScheduling(after?: any, minimum?: any): any;
export declare function ɵɵdeferHydrateNever(): void;
export declare function ɵɵdeferHydrateOnHover(triggerIndex?: any, walkUpTimes?: any): void;
export declare function ɵɵdeferHydrateOnIdle(timeout?: any): void;
export declare function ɵɵdeferHydrateOnImmediate(): void;
export declare function ɵɵdeferHydrateOnInteraction(triggerIndex?: any, walkUpTimes?: any): void;
export declare function ɵɵdeferHydrateOnTimer(delay: number): void;
export declare function ɵɵdeferHydrateOnViewport(triggerIndexOrOptions?: any, walkUpTimes?: any, options?: any): void;
export declare function ɵɵdeferHydrateWhen(doHydrate: unknown): void;
export declare function ɵɵdeferOnHover(triggerIndex?: any, walkUpTimes?: any): void;
export declare function ɵɵdeferOnIdle(timeout?: any): void;
export declare function ɵɵdeferOnImmediate(): void;
export declare function ɵɵdeferOnInteraction(triggerIndex?: any, walkUpTimes?: any): void;
export declare function ɵɵdeferOnTimer(delay: number): void;
export declare function ɵɵdeferOnViewport(triggerIndexOrOptions?: any, walkUpTimes?: any, options?: any): void;
export declare function ɵɵdeferPrefetchOnHover(triggerIndex?: any, walkUpTimes?: any): void;
export declare function ɵɵdeferPrefetchOnIdle(timeout?: any): void;
export declare function ɵɵdeferPrefetchOnImmediate(): void;
export declare function ɵɵdeferPrefetchOnInteraction(triggerIndex?: any, walkUpTimes?: any): void;
export declare function ɵɵdeferPrefetchOnTimer(delay: number): void;
export declare function ɵɵdeferPrefetchOnViewport(triggerIndexOrOptions?: any, walkUpTimes?: any, options?: any): void;
export declare function ɵɵdeferPrefetchWhen(doPrefetch: unknown): void;
export declare function ɵɵdeferWhen(doLoad: unknown): void;
export declare function ɵɵdefineService(def: any): any;
export declare function ɵɵdisableBindings(): void;
export declare function ɵɵdomElement(index: number, name: string, attrsIndex?: number | null, localRefsIndex?: number | null): any;
export declare function ɵɵdomElementContainer(index: number, attrsIndex?: number | null, localRefsIndex?: number | null): any;
export declare function ɵɵdomElementContainerEnd(): any;
export declare function ɵɵdomElementContainerStart(index: number, attrsIndex?: number | null, localRefsIndex?: number | null): any;
export declare function ɵɵdomElementEnd(): any;
export declare function ɵɵdomElementStart(index: number, name: string, attrsIndex?: number | null, localRefsIndex?: number | null): any;
export declare function ɵɵdomListener(eventName: string, listenerFn: any, eventTargetResolver?: any): any;
export declare function ɵɵdomProperty(propName: string, value: any, sanitizer?: any): any;
export declare function ɵɵdomTemplate(index: number, templateFn: any, decls: number, vars: number, tagName?: string | null, attrsIndex?: number | null, localRefsIndex?: number | null, localRefExtractor?: any): any;
export declare function ɵɵelement(index: number, name: string, attrsIndex?: number | null, localRefsIndex?: number | null): any;
export declare function ɵɵelementContainer(index: number, attrsIndex?: number | null, localRefsIndex?: number | null): any;
export declare function ɵɵelementContainerEnd(): any;
export declare function ɵɵelementContainerStart(index: number, attrsIndex?: number | null, localRefsIndex?: number | null): any;
export declare function ɵɵelementEnd(): any;
export declare function ɵɵelementStart(index: number, name: string, attrsIndex?: number | null, localRefsIndex?: number | null): any;
export declare function ɵɵenableBindings(): void;
export declare function ɵɵenableIncrementalHydrationRuntime(): any;
export declare function ɵɵforeignComponent(...args: any[]): any;
export declare function ɵɵforeignContent(...args: any[]): any;
export declare function ɵɵforeignContentFn(...args: any[]): any;
export declare function ɵɵgetBoundary(...args: any[]): any;
export declare function ɵɵgetComponentDepsFactory(type: any, rawImports?: any[]): () => any[];
export declare function ɵɵgetCurrentView(): any;
export declare function ɵɵgetReplaceMetadataURL(id: string, timestamp: string, base: string): string;
export declare function ɵɵi18n(index: number, messageIndex: number, subTemplateIndex?: number): void;
export declare function ɵɵi18nApply(index: number): void;
export declare function ɵɵi18nAttributes(index: number, valuesIndex: any): void;
export declare function ɵɵi18nEnd(): void;
export declare function ɵɵi18nExp<T>(value: T): any;
export declare function ɵɵi18nPostprocess(message: any, replacements?: Record<string, any>): string;
export declare function ɵɵi18nStart(index: number, messageIndex: number, subTemplateIndex?: number): void;
export declare function ɵɵinterpolate(v0: any): string;
export declare function ɵɵinterpolate1(prefix: string, v0: any, suffix?: string): string;
export declare function ɵɵinterpolate2(prefix: string, v0: any, i0: string, v1: any, suffix?: string): string;
export declare function ɵɵinterpolate3(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, suffix?: string): string;
export declare function ɵɵinterpolate4(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, suffix?: string): string;
export declare function ɵɵinterpolate5(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, i3: string, v4: any, suffix?: string): string;
export declare function ɵɵinterpolate6(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, i3: string, v4: any, i4: string, v5: any, suffix?: string): string;
export declare function ɵɵinterpolate7(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, i3: string, v4: any, i4: string, v5: any, i5: string, v6: any, suffix?: string): string;
export declare function ɵɵinterpolate8(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, i3: string, v4: any, i4: string, v5: any, i5: string, v6: any, i6: string, v7: any, suffix?: string): string;
export declare function ɵɵinterpolateV(values: any[]): string;
export declare function ɵɵinvalid(...args: any[]): any;
export declare function ɵɵlistener(eventName: string, listenerFn: any, useCaptureOrTargetResolver?: any, eventTargetResolver?: any): any;
export declare function ɵɵloadQuery<T>(): QueryList<T>;
export declare function ɵɵnamespaceHTML(): any;
export declare function ɵɵnamespaceMathML(): any;
export declare function ɵɵnamespaceSVG(): any;
export declare function ɵɵnextContext<T = any>(level?: number): T;
export declare function ɵɵngDeclareClassMetadata(decl: any): void;
export declare function ɵɵngDeclareClassMetadataAsync(decl: any): void;
export declare function ɵɵngDeclareComponent(decl: any): any;
export declare function ɵɵngDeclareDirective(decl: any): any;
export declare function ɵɵngDeclareFactory(decl: any): any;
export declare function ɵɵngDeclareInjectable(decl: any): any;
export declare function ɵɵngDeclareInjector(decl: any): any;
export declare function ɵɵngDeclareNgModule(decl: any): any;
export declare function ɵɵngDeclarePipe(decl: any): any;
export declare function ɵɵngDeclareService(decl: any): any;
export declare function ɵɵpipe(index: number, pipeName: string): any;
export declare function ɵɵpipeBind1(index: number, slotOffset: number, v1: any): any;
export declare function ɵɵpipeBind2(index: number, slotOffset: number, v1: any, v2: any): any;
export declare function ɵɵpipeBind3(index: number, slotOffset: number, v1: any, v2: any, v3: any): any;
export declare function ɵɵpipeBind4(index: number, slotOffset: number, v1: any, v2: any, v3: any, v4: any): any;
export declare function ɵɵpipeBindV(index: number, slotOffset: number, values: any[]): any;
export declare function ɵɵprojection(nodeIndex: number, selectorIndex?: number, attrs?: any, fallbackTemplateFn?: any, fallbackDecls?: number, fallbackVars?: number): void;
export declare function ɵɵprojectionDef(projectionSlots?: any): void;
export declare function ɵɵproperty<T>(propName: string, value: T, sanitizer?: any): any;
export declare function ɵɵpureFunction0<R>(slotOffset: number, pureFn: () => R, thisArg?: any): R;
export declare function ɵɵpureFunction1(slotOffset: number, pureFn: any, exp1: any, thisArg?: any): any;
export declare function ɵɵpureFunction2(slotOffset: number, pureFn: any, exp1: any, exp2: any, thisArg?: any): any;
export declare function ɵɵpureFunction3(slotOffset: number, pureFn: any, exp1: any, exp2: any, exp3: any, thisArg?: any): any;
export declare function ɵɵpureFunction4(slotOffset: number, pureFn: any, exp1: any, exp2: any, exp3: any, exp4: any, thisArg?: any): any;
export declare function ɵɵpureFunction5(slotOffset: number, pureFn: any, exp1: any, exp2: any, exp3: any, exp4: any, exp5: any, thisArg?: any): any;
export declare function ɵɵpureFunction6(slotOffset: number, pureFn: any, exp1: any, exp2: any, exp3: any, exp4: any, exp5: any, exp6: any, thisArg?: any): any;
export declare function ɵɵpureFunction7(slotOffset: number, pureFn: any, exp1: any, exp2: any, exp3: any, exp4: any, exp5: any, exp6: any, exp7: any, thisArg?: any): any;
export declare function ɵɵpureFunction8(slotOffset: number, pureFn: any, exp1: any, exp2: any, exp3: any, exp4: any, exp5: any, exp6: any, exp7: any, exp8: any, thisArg?: any): any;
export declare function ɵɵpureFunctionV(slotOffset: number, pureFn: any, exps: any[], thisArg?: any): any;
export declare function ɵɵqueryAdvance( step?: number): void;
export declare function ɵɵqueryRefresh(queryList: QueryList<any>): boolean;
export declare function ɵɵreadContextLet<T>(index: number): T;
export declare function ɵɵreference<T = any>(index: number): T;
export declare function ɵɵregisterNgModuleType(ngModuleType: any, ngModuleId: string): void;
export declare function ɵɵrepeater(collection: any): void;
export declare function ɵɵrepeaterCreate(index: number, templateFn: any, decls: number, vars: number, tagName: string | null, attrsIndex: number | null, trackByFn: any, trackByUsesComponentInstance?: boolean, emptyTemplateFn?: any, emptyDecls?: number, emptyVars?: number, emptyTagName?: string | null, emptyAttrsIndex?: number | null): void;
export declare function ɵɵrepeaterTrackByIdentity<T>(index: number, value: T): T;
export declare function ɵɵrepeaterTrackByIndex(index: number): number;
export declare function ɵɵreplaceMetadata(type: any, callback: any, namespaces: any[], locals: any[], importMeta?: any, id?: string): void;
export declare function ɵɵresetView<T>(value?: T): T;
export declare function ɵɵresolveBody(element: any): any;
export declare function ɵɵresolveDocument(element: any): any;
export declare function ɵɵresolveWindow(element: any): any;
export declare function ɵɵrestoreView<T = any>(viewToRestore: any): T;
export declare function ɵɵsanitizeHtml(defaultDoc: any): string;
export declare function ɵɵsanitizeResourceUrl(unsafeResourceUrl: any): string;
export declare function ɵɵsanitizeScript(unsafeScript: any): string;
export declare function ɵɵsanitizeStyle(value: any): string;
export declare function ɵɵsanitizeUrl(url: any): string;
export declare function ɵɵsanitizeUrlOrResourceUrl(url: any, tag: string, prop: string): any;
export declare function ɵɵstoreLet<T>(value: T): T;
export declare function ɵɵstyleMap(styles: any): void;
export declare function ɵɵstyleProp(prop: string, value: any, suffix?: string | null): any;
export declare function ɵɵsyntheticHostListener(eventName: string, listenerFn: any, useCaptureOrTargetResolver?: any, eventTargetResolver?: any): any;
export declare function ɵɵsyntheticHostProperty<T>(propName: string, value: T, sanitizer?: any): any;
export declare function ɵɵtemplate(index: number, templateFn: any, decls: number, vars: number, tagName?: string | null, attrsIndex?: number | null, localRefsIndex?: number | null, localRefExtractor?: any): any;
export declare function ɵɵtemplateRefExtractor(tNode: any, lView: any): any;
export declare function ɵɵtext(index: number, value?: string): void;
export declare function ɵɵtextInterpolate(v0: any): any;
export declare function ɵɵtextInterpolate1(prefix: string, v0: any, suffix?: string): any;
export declare function ɵɵtextInterpolate2(prefix: string, v0: any, i0: string, v1: any, suffix?: string): any;
export declare function ɵɵtextInterpolate3(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, suffix?: string): any;
export declare function ɵɵtextInterpolate4(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, suffix?: string): any;
export declare function ɵɵtextInterpolate5(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, i3: string, v4: any, suffix?: string): any;
export declare function ɵɵtextInterpolate6(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, i3: string, v4: any, i4: string, v5: any, suffix?: string): any;
export declare function ɵɵtextInterpolate7(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, i3: string, v4: any, i4: string, v5: any, i5: string, v6: any, suffix?: string): any;
export declare function ɵɵtextInterpolate8(prefix: string, v0: any, i0: string, v1: any, i1: string, v2: any, i2: string, v3: any, i3: string, v4: any, i4: string, v5: any, i5: string, v6: any, i6: string, v7: any, suffix?: string): any;
export declare function ɵɵtextInterpolateV(values: any[]): any;
export declare function ɵɵtrustConstantHtml(html: TemplateStringsArray | string): any;
export declare function ɵɵtrustConstantResourceUrl(url: TemplateStringsArray | string): any;
export declare function ɵɵtwoWayBindingSet<T>(target: any, value: T): boolean;
export declare function ɵɵtwoWayListener(eventName: string, listenerFn: any, useCapture?: boolean): any;
export declare function ɵɵtwoWayProperty<T>(propName: string, value: T, sanitizer?: any): any;
export declare function ɵɵvalidateAttribute(value: any, tagName: string, attrName: string): any;
export declare function ɵɵviewQuery(predicate: any, flags: number, read?: any): typeof ɵɵviewQuery;
export declare function ɵɵviewQuerySignal(target: any, predicate: any, flags: number, read?: any): any;
"#;

/// Lightweight `@angular/common` `.d.ts` stub matching `packages/compiler-cli/src/ngtsc/testing/fake_common/index.ts`.
pub const FAKE_ANGULAR_COMMON_DTS: &str = r#"
import * as i0 from '@angular/core';

export interface NgForOfContext<T, U extends i0.NgIterable<T> = i0.NgIterable<T>> {
    $implicit: T;
    ngForOf: U;
    index: number;
    count: number;
    first: boolean;
    last: boolean;
    even: boolean;
    odd: boolean;
}

export interface NgIfContext<T = unknown> {
    $implicit: T;
    ngIf: T;
}

export declare class NgIf<T = unknown> {
    ngIf: T;
    ngIfThen: i0.TemplateRef<NgIfContext<T>> | null;
    ngIfElse: i0.TemplateRef<NgIfContext<T>> | null;
    static ɵdir: i0.ɵɵDirectiveDeclaration<NgIf<any>, '[ngIf]', never, {
        'ngIf': { 'alias': 'ngIf'; 'required': false };
        'ngIfThen': { 'alias': 'ngIfThen'; 'required': false };
        'ngIfElse': { 'alias': 'ngIfElse'; 'required': false };
    }, {}, never, never, true, never, false>;
    static ngTemplateGuard_ngIf: 'binding';
    static ngTemplateContextGuard<T>(dir: NgIf<T>, ctx: any): ctx is NgIfContext<Exclude<T, false | 0 | '' | null | undefined>>;
}

export declare class NgForOf<T, U extends i0.NgIterable<T> = i0.NgIterable<T>> {
    ngForOf: U & i0.NgIterable<T> | undefined | null;
    ngForTrackBy: i0.TrackByFunction<T>;
    ngForTemplate: i0.TemplateRef<NgForOfContext<T, U>>;
    static ɵdir: i0.ɵɵDirectiveDeclaration<NgForOf<any, any>, '[ngFor][ngForOf]', never, {
        'ngForOf': { 'alias': 'ngForOf'; 'required': false };
        'ngForTrackBy': { 'alias': 'ngForTrackBy'; 'required': false };
        'ngForTemplate': { 'alias': 'ngForTemplate'; 'required': false };
    }, {}, never, never, true, never, false>;
    static ngTemplateContextGuard<T, U extends i0.NgIterable<T>>(dir: NgForOf<T, U>, ctx: any): ctx is NgForOfContext<T, U>;
}

export declare class NgSwitch {
    ngSwitch: any;
    static ɵdir: i0.ɵɵDirectiveDeclaration<NgSwitch, '[ngSwitch]', never, { 'ngSwitch': { 'alias': 'ngSwitch'; 'required': false } }, {}, never, never, true, never, false>;
}
export declare class NgSwitchCase {
    ngSwitchCase: any;
    static ɵdir: i0.ɵɵDirectiveDeclaration<NgSwitchCase, '[ngSwitchCase]', never, { 'ngSwitchCase': { 'alias': 'ngSwitchCase'; 'required': false } }, {}, never, never, true, never, false>;
}
export declare class NgSwitchDefault {
    static ɵdir: i0.ɵɵDirectiveDeclaration<NgSwitchDefault, '[ngSwitchDefault]', never, {}, {}, never, never, true, never, false>;
}
export declare class NgTemplateOutlet<C = Object> {
    ngTemplateOutlet: i0.TemplateRef<C> | null;
    ngTemplateOutletContext: C | null;
    ngTemplateOutletInjector: i0.Injector | null;
    static ɵdir: i0.ɵɵDirectiveDeclaration<NgTemplateOutlet<any>, '[ngTemplateOutlet]', never, {
        'ngTemplateOutlet': { 'alias': 'ngTemplateOutlet'; 'required': false };
        'ngTemplateOutletContext': { 'alias': 'ngTemplateOutletContext'; 'required': false };
        'ngTemplateOutletInjector': { 'alias': 'ngTemplateOutletInjector'; 'required': false };
    }, {}, never, never, true, never, false>;
    static ngTemplateContextGuard<T>(dir: NgTemplateOutlet<T>, ctx: any): ctx is T;
}
export declare class NgClass {
    klass: string;
    ngClass: any;
    static ɵdir: i0.ɵɵDirectiveDeclaration<NgClass, '[ngClass]', never, { 'klass': { 'alias': 'class'; 'required': false }; 'ngClass': { 'alias': 'ngClass'; 'required': false } }, {}, never, never, true, never, false>;
}
export declare class NgStyle {
    ngStyle: { [klass: string]: any } | null | undefined;
    static ɵdir: i0.ɵɵDirectiveDeclaration<NgStyle, '[ngStyle]', never, { 'ngStyle': { 'alias': 'ngStyle'; 'required': false } }, {}, never, never, true, never, false>;
}

export declare class DatePipe implements i0.PipeTransform {
    transform(value: Date | string | number, format?: string, timezone?: string, locale?: string): string | null;
    transform(value: null | undefined, format?: string, timezone?: string, locale?: string): null;
    transform(value: Date | string | number | null | undefined, format?: string, timezone?: string, locale?: string): string | null;
    static ɵpipe: i0.ɵɵPipeDeclaration<DatePipe, 'date', true>;
}
export declare class UpperCasePipe implements i0.PipeTransform {
    transform(value: string): string;
    transform(value: null | undefined): null;
    transform(value: string | null | undefined): string | null;
    static ɵpipe: i0.ɵɵPipeDeclaration<UpperCasePipe, 'uppercase', true>;
}
export declare class LowerCasePipe implements i0.PipeTransform {
    transform(value: string): string;
    transform(value: null | undefined): null;
    transform(value: string | null | undefined): string | null;
    static ɵpipe: i0.ɵɵPipeDeclaration<LowerCasePipe, 'lowercase', true>;
}
export declare class JsonPipe implements i0.PipeTransform {
    transform(value: any): string;
    static ɵpipe: i0.ɵɵPipeDeclaration<JsonPipe, 'json', true>;
}
export declare class AsyncPipe implements i0.PipeTransform {
    transform<T>(obj: PromiseLike<T> | { subscribe(cb: (v: T) => any): any }): T | null;
    transform(obj: null | undefined): null;
    transform<T>(obj: PromiseLike<T> | { subscribe(cb: (v: T) => any): any } | null | undefined): T | null;
    static ɵpipe: i0.ɵɵPipeDeclaration<AsyncPipe, 'async', true>;
}
export declare class DecimalPipe implements i0.PipeTransform {
    transform(value: number | string, digitsInfo?: string, locale?: string): string | null;
    transform(value: null | undefined, digitsInfo?: string, locale?: string): null;
    transform(value: number | string | null | undefined, digitsInfo?: string, locale?: string): string | null;
    static ɵpipe: i0.ɵɵPipeDeclaration<DecimalPipe, 'number', true>;
}
export declare class PercentPipe implements i0.PipeTransform {
    transform(value: number | string | null | undefined, digitsInfo?: string, locale?: string): string | null;
    static ɵpipe: i0.ɵɵPipeDeclaration<PercentPipe, 'percent', true>;
}
export declare class CurrencyPipe implements i0.PipeTransform {
    transform(value: number | string | null | undefined, currencyCode?: string, display?: string | boolean, digitsInfo?: string, locale?: string): string | null;
    static ɵpipe: i0.ɵɵPipeDeclaration<CurrencyPipe, 'currency', true>;
}
export declare class SlicePipe implements i0.PipeTransform {
    transform<T>(value: ReadonlyArray<T>, start: number, end?: number): Array<T>;
    transform(value: string, start: number, end?: number): string;
    transform(value: null | undefined, start: number, end?: number): null;
    static ɵpipe: i0.ɵɵPipeDeclaration<SlicePipe, 'slice', true>;
}

export declare class CommonModule {
    static ɵmod: i0.ɵɵNgModuleDeclaration<CommonModule, never, [
        typeof NgClass,
        typeof NgForOf,
        typeof NgIf,
        typeof NgStyle,
        typeof NgSwitch,
        typeof NgSwitchCase,
        typeof NgSwitchDefault,
        typeof NgTemplateOutlet,
        typeof AsyncPipe,
        typeof CurrencyPipe,
        typeof DatePipe,
        typeof DecimalPipe,
        typeof JsonPipe,
        typeof LowerCasePipe,
        typeof PercentPipe,
        typeof SlicePipe,
        typeof UpperCasePipe,
    ], [
        typeof NgClass,
        typeof NgForOf,
        typeof NgIf,
        typeof NgStyle,
        typeof NgSwitch,
        typeof NgSwitchCase,
        typeof NgSwitchDefault,
        typeof NgTemplateOutlet,
        typeof AsyncPipe,
        typeof CurrencyPipe,
        typeof DatePipe,
        typeof DecimalPipe,
        typeof JsonPipe,
        typeof LowerCasePipe,
        typeof PercentPipe,
        typeof SlicePipe,
        typeof UpperCasePipe,
    ]>;
    static ɵinj: i0.ɵɵInjectorDeclaration<CommonModule>;
}
export { DOCUMENT } from '@angular/core';
"#;

pub const FAKE_RXJS_DTS: &str = r#"
export interface Unsubscribable {
    unsubscribe(): void;
}
export interface Subscribable<T> {
    subscribe(next?: (value: T) => void): Unsubscribable;
}
export declare class Subscription implements Unsubscribable {
    unsubscribe(): void;
}
export declare class Observable<T = unknown> implements Subscribable<T> {
    subscribe(next?: (value: T) => void, error?: (err: any) => void, complete?: () => void): Subscription;
    pipe(...operations: any[]): Observable<any>;
}
export declare class Subject<T = unknown> extends Observable<T> {
    next(value: T): void;
    error(err: any): void;
    complete(): void;
}
export declare class BehaviorSubject<T> extends Subject<T> {
    constructor(value: T);
    getValue(): T;
}
export declare function of<T>(...args: T[]): Observable<T>;
export declare function from<T>(input: Iterable<T> | PromiseLike<T>): Observable<T>;
"#;

pub const FAKE_TSLIB_DTS: &str = r#"
export declare function __decorate(decorators: any[], target: any, key?: string | symbol, desc?: any): any;
export declare function __param(paramIndex: number, decorator: any): any;
export declare function __metadata(metadataKey: any, metadataValue: any): any;
export declare function __assign(t: any, ...sources: any[]): any;
export declare function __rest(s: any, e: string[]): any;
export declare function __awaiter(thisArg: any, _arguments: any, P: any, generator: any): any;
export declare function __read(o: any, n?: number): any[];
export declare function __spreadArray(to: any[], from: any[], pack?: boolean): any[];
"#;

/// Seeds standard lightweight `.d.ts` stubs into `fs` at `root_prefix` (typically `"/"` or `basePath`).
pub fn seed_standard_test_files(fs: &Arc<dyn FileSystem>, root_prefix: &str) {
    let write = |rel_path: &str, content: &str| {
        let abs = fs.resolve(&[root_prefix, rel_path]);
        let parent = AbsoluteFsPath::new_unchecked(fs.dirname_str(abs.as_str()));
        let _ = fs.ensure_dir(&parent);
        let _ = fs.write_file(&abs, content.as_bytes(), false);
    };

    write("__minimal_lib__.d.ts", MINIMAL_GLOBAL_DTS);
    write("node_modules/@angular/core/index.d.ts", FAKE_ANGULAR_CORE_DTS);
    write(
        "node_modules/@angular/core/package.json",
        r#"{"name": "@angular/core", "version": "0.0.0-PLACEHOLDER", "typings": "./index.d.ts"}"#,
    );
    write(
        "node_modules/@angular/core/rxjs-interop/index.d.ts",
        r#"
        import {Observable} from 'rxjs';
        import {Signal, OutputRef} from '@angular/core';
        export declare function toSignal<T>(source: Observable<T>, options?: any): Signal<T | undefined>;
        export declare function toObservable<T>(source: Signal<T>, options?: any): Observable<T>;
        export declare function outputFromObservable<T>(observable: Observable<T>, opts?: { alias?: string }): OutputRef<T>;
        export declare function outputToObservable<T>(ref: OutputRef<T>): Observable<T>;
        "#,
    );
    write("node_modules/@angular/common/index.d.ts", FAKE_ANGULAR_COMMON_DTS);
    write(
        "node_modules/@angular/common/package.json",
        r#"{"name": "@angular/common", "version": "0.0.0-PLACEHOLDER", "typings": "./index.d.ts"}"#,
    );
    write("node_modules/rxjs/index.d.ts", FAKE_RXJS_DTS);
    write(
        "node_modules/rxjs/package.json",
        r#"{"name": "rxjs", "version": "7.8.0", "typings": "./index.d.ts"}"#,
    );
    write("node_modules/tslib/index.d.ts", FAKE_TSLIB_DTS);
    write(
        "node_modules/tslib/package.json",
        r#"{"name": "tslib", "version": "2.6.0", "typings": "./index.d.ts"}"#,
    );
}

#[derive(Default)]
struct MultiCompileCache {
    source_files: FxHashMap<String, P<SourceFile>>,
    written_files: BTreeSet<String>,
}

struct MultiCompileTsrsHost {
    inner: Arc<dyn CompilerHost>,
    cache: Arc<Mutex<MultiCompileCache>>,
}

impl CompilerHost for MultiCompileTsrsHost {
    fn fs(&self) -> &dyn tsrs_vfs::FS {
        self.inner.fs()
    }

    fn default_library_path(&self) -> &str {
        self.inner.default_library_path()
    }

    fn get_current_directory(&self) -> &str {
        self.inner.get_current_directory()
    }

    fn trace(&self, msg: &'static tsrs_diagnostics::Message, args: &[&dyn std::fmt::Display]) {
        self.inner.trace(msg, args);
    }

    fn get_source_file(&self, opts: SourceFileParseOptions) -> Option<P<SourceFile>> {
        let is_shim = opts.file_name.ends_with(".ngtypecheck.ts");
        if !is_shim
            && let Some(&cached) = self
                .cache
                .lock()
                .unwrap()
                .source_files
                .get(&opts.file_name)
            && cached.canonical_source_file().is_none()
        {
            return Some(cached);
        }
        let sf = self.inner.get_source_file(opts)?;
        if !is_shim && sf.canonical_source_file().is_none() {
            self.cache
                .lock()
                .unwrap()
                .source_files
                .insert(sf.file_name().to_owned(), sf);
        }
        Some(sf)
    }

    fn get_content_mapped_source_files(
        &self,
        parse_options: SourceFileParseOptions,
        mapper: &tsrs_contentmapper::Mapper,
    ) -> Result<tsrs_contentmapper::SourceFiles, tsrs_contentmapper::Error> {
        self.inner
            .get_content_mapped_source_files(parse_options, mapper)
    }

    fn content_mapper_project(&self) -> Option<Arc<dyn tsrs_contentmapper::Project>> {
        self.inner.content_mapper_project()
    }

    fn get_resolved_project_reference(
        &self,
        file_name: &str,
        path: tsrs_core::tspath::Path,
    ) -> Option<P<tsrs_tsoptions::ParsedCommandLine>> {
        self.inner.get_resolved_project_reference(file_name, path)
    }
}

/// 1:1 Rust counterpart to `NgtscTestEnvironment` in `packages/compiler-cli/test/ngtsc/env.ts`.
pub struct NgtscTestEnvironment {
    pub fs: Arc<dyn FileSystem>,
    pub base_path: AbsoluteFsPath,
    pub out_dir: AbsoluteFsPath,
    command_line_args: Vec<String>,
    multi_compile_cache: Option<Arc<Mutex<MultiCompileCache>>>,
    changed_resources: Option<FxHashSet<String>>,
    legacy_cli_host: bool,
    prior_state: Option<PriorCompilationState>,
    last_program: Option<&'static Program>,
    last_reuse_program: Option<&'static Program>,
    use_file_name_to_module_name_host: bool,
}

impl NgtscTestEnvironment {
    /// Initializes a clean POSIX virtual file system with standard Angular/TS stubs and default
    /// `tsconfig-base.json` + `tsconfig.json` (`noLib: true`, `singleThreaded: true`).
    pub fn setup() -> Self {
        let fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
        Self::setup_with_fs(fs)
    }

    /// Initializes an [`NgtscTestEnvironment`] over an existing [`FileSystem`] (e.g. inside
    /// `run_in_each_file_system`).
    pub fn setup_with_fs(fs: Arc<dyn FileSystem>) -> Self {
        set_file_system(Arc::clone(&fs));
        let base_path = fs.resolve(&["/"]);
        let out_dir = fs.resolve(&["/built"]);
        fs.chdir(&base_path);

        seed_standard_test_files(&fs, base_path.as_str());

        let mut env = Self {
            fs,
            command_line_args: vec!["-p".to_owned(), base_path.as_str().to_owned()],
            base_path,
            out_dir,
            multi_compile_cache: None,
            changed_resources: None,
            legacy_cli_host: false,
            prior_state: None,
            last_program: None,
            last_reuse_program: None,
            use_file_name_to_module_name_host: false,
        };

        let base_tsconfig = json!({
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
                "paths": {
                    "root/*": ["./*"]
                },
                "declaration": true,
                "target": "es2015",
                "newLine": "lf",
                "module": "es2015",
                "moduleResolution": "bundler",
                "noLib": true
            },
            "exclude": [
                "built",
                "node_modules"
            ]
        });
        env.write(
            "tsconfig-base.json",
            &serde_json::to_string_pretty(&base_tsconfig).unwrap(),
        );
        env.tsconfig_default();
        env
    }

    /// Writes default `tsconfig.json` extending `./tsconfig-base.json`.
    pub fn tsconfig_default(&mut self) {
        self.tsconfig(json!({}), None, None);
    }

    /// Convenience helper setting `angularCompilerOptions` + `compilerOptions` + optional `files`.
    pub fn tsconfig_with_ts_options(
        &mut self,
        extra_ng_opts: JsonValue,
        compiler_options: JsonValue,
        files: &[&str],
    ) {
        self.tsconfig(
            extra_ng_opts,
            Some(compiler_options),
            (!files.is_empty()).then_some(files),
        );
    }

    /// Writes `tsconfig.json` with `angularCompilerOptions`, optional `compilerOptions`, and
    /// optional `files` list, mirroring `env.tsconfig(extraOpts, compilerOptions, files)`.
    pub fn tsconfig(
        &mut self,
        extra_ng_opts: JsonValue,
        compiler_options: Option<JsonValue>,
        files: Option<&[&str]>,
    ) {
        let mut root = JsonMap::new();
        root.insert(
            "extends".to_owned(),
            JsonValue::String("./tsconfig-base.json".to_owned()),
        );
        root.insert("angularCompilerOptions".to_owned(), extra_ng_opts.clone());

        if let Some(f) = files {
            root.insert(
                "files".to_owned(),
                JsonValue::Array(f.iter().map(|s| JsonValue::String((*s).to_owned())).collect()),
            );
        }

        if let Some(mut co) = compiler_options {
            if let Some(obj) = co.as_object_mut() {
                obj.insert("noLib".to_owned(), JsonValue::Bool(true));
            }
            root.insert("compilerOptions".to_owned(), co);
        }

        let use_host = extra_ng_opts
            .get("_useHostForImportGeneration")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false)
            || extra_ng_opts
                .get("_useHostForImportAndAliasGeneration")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);
        self.use_file_name_to_module_name_host = use_host;

        self.write(
            "tsconfig.json",
            &serde_json::to_string_pretty(&JsonValue::Object(root)).unwrap(),
        );
    }

    /// Writes `content` to `file_name` (resolved against `base_path`), invalidating cached ASTs and
    /// recording changed resources when `enable_multiple_compilations` is active.
    pub fn write(&mut self, file_name: &str, content: &str) {
        let abs = self.fs.resolve(&[self.base_path.as_str(), file_name]);
        if let Some(cache) = &self.multi_compile_cache {
            cache
                .lock()
                .unwrap()
                .source_files
                .remove(abs.as_str());
            if !std::path::Path::new(file_name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
                && let Some(res_set) = &mut self.changed_resources
            {
                res_set.insert(abs.as_str().to_owned());
            }
        }
        let parent = AbsoluteFsPath::new_unchecked(self.fs.dirname_str(abs.as_str()));
        let _ = self.fs.ensure_dir(&parent);
        let _ = self.fs.write_file(&abs, content.as_bytes(), false);
    }

    /// Removes `file_name` from the virtual FS and invalidates any cached `SourceFile`.
    pub fn remove(&mut self, file_name: &str) {
        let abs = self.fs.resolve(&[self.base_path.as_str(), file_name]);
        if let Some(cache) = &self.multi_compile_cache {
            cache
                .lock()
                .unwrap()
                .source_files
                .remove(abs.as_str());
        }
        let _ = self.fs.remove_file(&abs);
    }

    /// Enables incremental multi-compilation tracking (`MultiCompileHostExt`).
    pub fn enable_multiple_compilations(&mut self) {
        self.multi_compile_cache = Some(Arc::new(Mutex::new(MultiCompileCache::default())));
        self.changed_resources = Some(FxHashSet::default());
        self.legacy_cli_host = false;
    }

    /// Simulates a legacy CLI `CompilerHost` without `getModifiedResourceFiles` (`changedResources = null`).
    pub fn simulate_legacy_cli_compiler_host(&mut self) {
        self.changed_resources = None;
        self.legacy_cli_host = true;
    }

    /// Marks `file_name` as modified without changing its contents (`env.invalidateCachedFile`).
    pub fn invalidate_cached_file(&mut self, file_name: &str) {
        let abs = self.fs.resolve(&[self.base_path.as_str(), file_name]);
        let cache = self
            .multi_compile_cache
            .as_ref()
            .expect("Not caching files - call enable_multiple_compilations()");
        cache
            .lock()
            .unwrap()
            .source_files
            .remove(abs.as_str());
        if !std::path::Path::new(file_name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
            && let Some(res_set) = &mut self.changed_resources
        {
            res_set.insert(abs.as_str().to_owned());
        }
    }

    /// Clears written-file and changed-resource tracking (`env.flushWrittenFileTracking`).
    pub fn flush_written_file_tracking(&mut self) {
        let cache = self
            .multi_compile_cache
            .as_ref()
            .expect("Not tracking written files - call enable_multiple_compilations()");
        cache.lock().unwrap().written_files.clear();
        if let Some(res_set) = &mut self.changed_resources {
            res_set.clear();
        }
    }

    /// Returns paths (relative to `out_dir`, starting with `'/'`, e.g. `"/test.js"`) written since
    /// the last `flush_written_file_tracking()`, matching `env.getFilesWrittenSinceLastFlush()`.
    pub fn get_files_written_since_last_flush(&self) -> BTreeSet<String> {
        let cache = self
            .multi_compile_cache
            .as_ref()
            .expect("Not tracking written files - call enable_multiple_compilations()");
        let out_prefix = self.out_dir.as_str().trim_end_matches('/');
        let mut result = BTreeSet::new();
        for raw_file in &cache.lock().unwrap().written_files {
            if out_prefix.is_empty() {
                let with_slash = if raw_file.starts_with('/') {
                    raw_file.clone()
                } else {
                    format!("/{raw_file}")
                };
                result.insert(with_slash);
            } else if let Some(stripped) = raw_file.strip_prefix(out_prefix) {
                let with_slash = if stripped.starts_with('/') {
                    stripped.to_owned()
                } else {
                    format!("/{stripped}")
                };
                result.insert(with_slash);
            }
        }
        result
    }

    /// Appends extra CLI arguments (e.g. `["--noEmit"]`).
    pub fn add_command_line_args(&mut self, args: &[&str]) {
        for &a in args {
            self.command_line_args.push(a.to_owned());
        }
    }

    fn build_host_for_config(&self, config: &ParsedConfiguration) -> NgCompilerHost {
        let mut ng_opts = config.ng_options.clone();
        let mut ts_opts = (*ng_opts.ts_options).clone();
        ts_opts.no_lib = Tristate::True;
        ts_opts.single_threaded = Tristate::True;
        ng_opts.ts_options = P::new(ts_opts);

        let mod_res = if self.legacy_cli_host {
            None
        } else {
            self.changed_resources.clone()
        };

        let mut root_names = config.root_names.clone();
        let minimal_lib_abs = self
            .fs
            .resolve(&[self.base_path.as_str(), "__minimal_lib__.d.ts"])
            .into_string();
        if !root_names.contains(&minimal_lib_abs) {
            root_names.insert(0, minimal_lib_abs);
        }

        let mut host = NgCompilerHost::wrap_with_resources(
            Arc::clone(&self.fs),
            root_names,
            &ng_opts,
            mod_res,
            None,
        );

        if let Some(cache) = &self.multi_compile_cache {
            let tsrs_host = Arc::new(MultiCompileTsrsHost {
                inner: host.delegate().tsrs_host(),
                cache: Arc::clone(cache),
            });
            let cache_for_write = Arc::clone(cache);
            let write_obs: Arc<WriteFileCallbackFn> = Arc::new(move |file_name: &str, _data: &str| {
                cache_for_write
                    .lock()
                    .unwrap()
                    .written_files
                    .insert(file_name.to_owned());
            });
            host = host
                .with_custom_tsrs_host(tsrs_host)
                .with_write_file_observer(Some(write_obs));
        }

        if self.use_file_name_to_module_name_host {
            let fs_clone = Arc::clone(&self.fs);
            let fn_mod: Arc<FileNameToModuleNameFn> =
                Arc::new(move |imported_path: &str, _containing_path: &str| {
                    let resolved = fs_clone.resolve(&[imported_path]);
                    let pwd = fs_clone.pwd();
                    let rel =
                        relative_from(fs_clone.relative_str(pwd.as_str(), resolved.as_str()).as_str());
                    let rooted = fs_clone.join_str("root", &[rel.as_str()]);
                    let without_dts = rooted
                        .strip_suffix(".d.ts")
                        .or_else(|| rooted.strip_suffix(".ts"))
                        .unwrap_or(&rooted);
                    without_dts.to_owned()
                });
            host = host.with_file_name_to_module_name(Some(fn_mod));
        }

        // Also seed `into_tsrs_vfs` touch avoidance
        let _ = into_tsrs_vfs;
        host
    }

    /// Runs compilation to completion and asserts zero errors (`exitCode == 0`).
    pub fn drive_main(&mut self) {
        self.drive_main_internal(None);
    }

    /// Runs compilation with custom `beforeTs`/`afterTs` AST transformers and asserts zero errors.
    pub fn drive_main_with_transformers(&mut self, custom_transformers: NgCustomTransformers) {
        self.drive_main_internal(Some(custom_transformers));
    }

    fn drive_main_internal(&mut self, custom_transformers: Option<NgCustomTransformers>) {
        set_file_system(Arc::clone(&self.fs));
        let is_multi = self.multi_compile_cache.is_some();
        let mod_res = if self.legacy_cli_host {
            None
        } else {
            self.changed_resources.clone()
        };

        let mut local_prior = if is_multi {
            self.prior_state.take()
        } else {
            None
        };
        let args = self.command_line_args.clone();
        let builder = |cfg: &ParsedConfiguration| self.build_host_for_config(cfg);

        let mut reuse_prog = None;
        let (exit_code, diags) = ngrs_ngtsc::cli::main_diagnostics_for_test_with_reuse_program(
            &args,
            Some(&builder),
            custom_transformers,
            if is_multi {
                Some(&mut local_prior)
            } else {
                None
            },
            mod_res,
            &mut reuse_prog,
        );

        if let Some(ref p) = local_prior {
            self.last_program = Some(p.program);
        }
        if let Some(rp) = reuse_prog {
            self.last_reuse_program = Some(rp);
        } else if let Some(ref p) = local_prior {
            self.last_reuse_program = Some(p.program);
        }
        if is_multi {
            self.prior_state = local_prior;
        }

        let errors: Vec<String> = diags
            .iter()
            .filter(|d| d.category == NgDiagnosticCategory::Error)
            .map(NgDiagnostic::flatten_message)
            .collect();
        assert!(
            errors.is_empty() && exit_code == 0,
            "Expected drive_main() to succeed with exit_code=0, got exit_code={exit_code}, errors={errors:#?}"
        );
    }

    /// Runs compilation and returns all diagnostics (`env.driveDiagnostics()`).
    pub fn drive_diagnostics(&mut self) -> Vec<NgDiagnostic> {
        self.drive_diagnostics_internal(None)
    }

    /// Runs compilation, asserts `exit_code == expected_exit_code`, and returns all diagnostics.
    pub fn drive_diagnostics_with_exit_code(&mut self, expected_exit_code: i32) -> Vec<NgDiagnostic> {
        self.drive_diagnostics_internal(Some(expected_exit_code))
    }

    fn drive_diagnostics_internal(&mut self, expected_exit_code: Option<i32>) -> Vec<NgDiagnostic> {
        set_file_system(Arc::clone(&self.fs));
        let is_multi = self.multi_compile_cache.is_some();
        let mod_res = if self.legacy_cli_host {
            None
        } else {
            self.changed_resources.clone()
        };

        let mut local_prior = if is_multi {
            self.prior_state.take()
        } else {
            None
        };
        let args = self.command_line_args.clone();
        let builder = |cfg: &ParsedConfiguration| self.build_host_for_config(cfg);

        let mut reuse_prog = None;
        let (exit_code, diags) = ngrs_ngtsc::cli::main_diagnostics_for_test_with_reuse_program(
            &args,
            Some(&builder),
            None,
            if is_multi {
                Some(&mut local_prior)
            } else {
                None
            },
            mod_res,
            &mut reuse_prog,
        );

        if let Some(ref p) = local_prior {
            self.last_program = Some(p.program);
        }
        if let Some(rp) = reuse_prog {
            self.last_reuse_program = Some(rp);
        } else if let Some(ref p) = local_prior {
            self.last_reuse_program = Some(p.program);
        }
        if is_multi {
            self.prior_state = local_prior;
        }

        if let Some(expected) = expected_exit_code {
            assert_eq!(
                exit_code, expected,
                "Expected program to exit with code {expected}, but it actually exited with code {exit_code}. Diagnostics: {diags:#?}"
            );
        }
        diags
    }

    /// Drives `xi18n` extraction via `main_xi18n`, mirroring `env.driveXi18n`.
    pub fn drive_xi18n(&mut self, format: &str, output_file_name: &str, locale: Option<&str>) {
        set_file_system(Arc::clone(&self.fs));
        let mut args = vec![
            "-p".to_owned(),
            self.base_path.as_str().to_owned(),
            format!("--i18nFormat={format}"),
            format!("--outFile={output_file_name}"),
        ];
        if let Some(loc) = locale {
            args.push(format!("--locale={loc}"));
        }
        let mut stderr = Vec::new();
        let exit_code = main_xi18n(&args, &mut stderr);
        let stderr_str = String::from_utf8_lossy(&stderr);
        assert!(
            stderr_str.is_empty() && exit_code == 0,
            "Expected drive_xi18n to succeed, exit_code={exit_code}, stderr={stderr_str}"
        );
    }

    /// Compiles and returns the HMR update module for `class_name` in `file_name` (`env.driveHmr`).
    pub fn drive_hmr(&mut self, file_name: &str, class_name: &str) -> Option<String> {
        let mut compiler = self.compile_to_ng_compiler();
        let abs = self.fs.resolve(&[self.base_path.as_str(), file_name]);
        let sf = compiler
            .program()
            .get_source_file(abs.as_str())
            .unwrap_or_else(|| panic!("Cannot find source file {abs}"));
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return compiler.emit_hmr_update_module(&cls);
            }
        }
        panic!("Cannot find class with name \"{class_name}\" in \"{file_name}\"");
    }

    /// Runs component indexing on the current project (`env.driveIndexer`).
    pub fn drive_indexer(&mut self) -> FxHashMap<DeclarationNode, IndexedComponent<DeclarationNode>> {
        let mut compiler = self.compile_to_ng_compiler();
        compiler.get_indexed_components()
    }

    fn compile_to_ng_compiler(&mut self) -> NgCompiler {
        set_file_system(Arc::clone(&self.fs));
        let parsed = ngrs_ngtsc::cli::read_ngc_command_line_and_configuration(&self.command_line_args);
        assert!(
            parsed.config.errors.is_empty(),
            "Unexpected config errors: {:#?}",
            parsed.config.errors
        );
        let host = self.build_host_for_config(&parsed.config);
        let opts = PerformCompilationOptions::from_config(&parsed.config)
            .with_fs(Arc::clone(&self.fs))
            .with_host(host);
        let res = perform_compilation(opts);
        res.compiler.expect("Expected NgCompiler instance")
    }

    /// Asserts that `file_name` exists under `out_dir`.
    pub fn assert_exists(&self, file_name: &str) {
        let abs = self.fs.resolve(&[self.out_dir.as_str(), file_name]);
        assert!(
            self.fs.exists(&abs),
            "Expected {file_name} to be emitted (resolved: {abs}, outDir: {})",
            self.out_dir
        );
    }

    /// Asserts that `file_name` does NOT exist under `out_dir`.
    pub fn assert_does_not_exist(&self, file_name: &str) {
        let abs = self.fs.resolve(&[self.out_dir.as_str(), file_name]);
        assert!(
            !self.fs.exists(&abs),
            "Did not expect {file_name} to be emitted (resolved: {abs}, outDir: {})",
            self.out_dir
        );
    }

    /// Reads the contents of `file_name` from `out_dir` (asserting it exists).
    pub fn get_contents(&self, file_name: &str) -> String {
        self.get_raw_contents(file_name)
    }

    /// Reads the exact raw contents of `file_name` from `out_dir`.
    pub fn get_raw_contents(&self, file_name: &str) -> String {
        self.assert_exists(file_name);
        let abs = self.fs.resolve(&[self.out_dir.as_str(), file_name]);
        self.fs
            .read_file(&abs)
            .unwrap_or_else(|e| panic!("Failed to read {abs}: {e}"))
    }

    /// Returns the most recently created `tsrs_compiler::Program`.
    pub fn get_ts_program(&self) -> &'static Program {
        self.last_program
            .expect("No ts.Program has been created yet.")
    }

    /// Returns the most recent reusable `tsrs_compiler::Program` (including type-check shims/inlines).
    pub fn get_reuse_ts_program(&self) -> &'static Program {
        self.last_reuse_program
            .or(self.last_program)
            .expect("No reuse ts.Program has been created yet.")
    }
}

/// Collapses runs of whitespace into a single space and trims ends, matching `trim(...)` in
/// `ngtsc_spec.ts`!
pub fn trim(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_ws = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out.trim().to_owned()
}

/// Extracts the exact source substring highlighted by `diag` (`getDiagnosticSourceCode(diag)` in `ngtsc_spec.ts`).
pub fn get_diagnostic_source_code(diag: &NgDiagnostic) -> String {
    let sf = diag.file.expect("Expected diagnostic to have a SourceFile");
    let start = diag.start.unwrap_or(0) as usize;
    let len = diag.length.unwrap_or(0) as usize;
    let text = sf.text();
    text[start..start.saturating_add(len).min(text.len())].to_owned()
}

// ============================================================================
// Zero-Dependency Regex Engine for Conformance Assertions & Compliance Harness
// ============================================================================

#[derive(Debug, Clone)]
enum ReNode {
    Seq(Vec<ReNode>),
    Alt(Vec<ReNode>),
    Group { inner: Box<ReNode>, index: Option<usize> },
    Backref(usize),
    Repeat {
        inner: Box<ReNode>,
        min: usize,
        max: Option<usize>,
        greedy: bool,
    },
    AnchorStart,
    AnchorEnd,
    WordBoundary,
    AnyNotNewline,
    Char(char),
    Class { ranges: Vec<ClassAtom>, negated: bool },
}

#[derive(Debug, Clone)]
enum ClassAtom {
    Single(char),
    Range(char, char),
    Digit,
    Word,
    Space,
    NotSpace,
}

impl ClassAtom {
    fn matches(&self, ch: char) -> bool {
        match self {
            Self::Single(c) => ch == *c,
            Self::Range(a, b) => ch >= *a && ch <= *b,
            Self::Digit => ch.is_ascii_digit(),
            Self::Word => ch.is_ascii_alphanumeric() || ch == '_',
            Self::Space => ch.is_whitespace(),
            Self::NotSpace => !ch.is_whitespace(),
        }
    }
}

/// Self-contained regular expression matcher supporting ECMAScript/Rust regex syntax used across
/// Angular's `ngtsc_spec.ts` and `compliance` test helpers without external crates.
#[derive(Debug, Clone)]
pub struct Regex {
    root: ReNode,
    num_groups: usize,
    multiline: bool,
}

#[derive(Debug, Clone)]
pub struct Captures<'a> {
    text: &'a str,
    spans: Vec<Option<(usize, usize)>>,
}

impl<'a> Captures<'a> {
    pub fn get(&self, idx: usize) -> Option<&'a str> {
        let (s, e) = self.spans.get(idx).copied().flatten()?;
        Some(&self.text[s..e])
    }

    pub fn full_span(&self) -> (usize, usize) {
        self.spans[0].expect("group 0 always set")
    }
}

impl Regex {
    pub fn new(pattern: &str) -> Result<Self, String> {
        Self::new_with_flags(pattern, false)
    }

    pub fn new_multiline(pattern: &str) -> Result<Self, String> {
        Self::new_with_flags(pattern, true)
    }

    pub fn new_with_flags(pattern: &str, multiline: bool) -> Result<Self, String> {
        let chars: Vec<char> = pattern.chars().collect();
        let mut parser = ReParser {
            chars: &chars,
            pos: 0,
            next_group: 1,
        };
        let root = parser.parse_alt()?;
        if parser.pos != chars.len() {
            return Err(format!("Unexpected trailing regex syntax at {}: {pattern}", parser.pos));
        }
        Ok(Self {
            root,
            num_groups: parser.next_group,
            multiline,
        })
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.find_from(text, 0, false).is_some()
    }

    pub fn find(&self, text: &str) -> Option<(usize, usize)> {
        self.find_from(text, 0, false).map(|c| c.full_span())
    }

    pub fn captures_from<'a>(
        &self,
        text: &'a str,
        start_byte: usize,
        sticky: bool,
    ) -> Option<Captures<'a>> {
        self.find_from(text, start_byte, sticky)
    }

    pub fn replace_all<'a>(&self, text: &'a str, replacement: &str) -> std::borrow::Cow<'a, str> {
        let mut out = String::new();
        let mut last = 0;
        let mut pos = 0;
        let mut any = false;
        while pos <= text.len() {
            let Some(caps) = self.find_from(text, pos, false) else {
                break;
            };
            let (s, e) = caps.full_span();
            any = true;
            out.push_str(&text[last..s]);
            append_replacement(&mut out, replacement, &caps);
            last = e;
            if e == s {
                if let Some(ch) = text[e..].chars().next() {
                    pos = e + ch.len_utf8();
                } else {
                    break;
                }
            } else {
                pos = e;
            }
        }
        if !any {
            std::borrow::Cow::Borrowed(text)
        } else {
            out.push_str(&text[last..]);
            std::borrow::Cow::Owned(out)
        }
    }

    fn find_from<'a>(
        &self,
        text: &'a str,
        start_byte: usize,
        sticky: bool,
    ) -> Option<Captures<'a>> {
        if start_byte > text.len() {
            return None;
        }
        let mut try_positions = Vec::new();
        if sticky {
            try_positions.push(start_byte);
        } else {
            try_positions.push(start_byte);
            for (off, _) in text[start_byte..].char_indices().skip(1) {
                try_positions.push(start_byte + off);
            }
            if start_byte < text.len() {
                try_positions.push(text.len());
            }
        }

        for start in try_positions {
            let mut groups = vec![None; self.num_groups];
            if let Some((end, final_groups)) = self.eval_node(&self.root, text, start, &groups) {
                groups = final_groups;
                groups[0] = Some((start, end));
                return Some(Captures {
                    text,
                    spans: groups,
                });
            }
        }
        None
    }

    fn eval_node(
        &self,
        node: &ReNode,
        text: &str,
        pos: usize,
        groups: &[Option<(usize, usize)>],
    ) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
        self.eval_cont(node, &[], text, pos, groups)
    }

    fn eval_seq(
        &self,
        seq: &[ReNode],
        rest: &[&ReNode],
        text: &str,
        pos: usize,
        groups: &[Option<(usize, usize)>],
    ) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
        if let Some((first, tail)) = seq.split_first() {
            let mut combined: Vec<&ReNode> = tail.iter().collect();
            combined.extend_from_slice(rest);
            self.eval_cont(first, &combined, text, pos, groups)
        } else if let Some((&next, next_rest)) = rest.split_first() {
            self.eval_cont(next, next_rest, text, pos, groups)
        } else {
            Some((pos, groups.to_vec()))
        }
    }

    fn eval_cont(
        &self,
        node: &ReNode,
        rest: &[&ReNode],
        text: &str,
        pos: usize,
        groups: &[Option<(usize, usize)>],
    ) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
        match node {
            ReNode::Seq(items) => self.eval_seq(items, rest, text, pos, groups),
            ReNode::Alt(branches) => {
                for branch in branches {
                    if let Some(res) = self.eval_cont(branch, rest, text, pos, groups) {
                        return Some(res);
                    }
                }
                None
            }
            ReNode::Group { inner, index: None } => self.eval_cont(inner, rest, text, pos, groups),
            ReNode::Group {
                inner,
                index: Some(idx),
            } => {
                // Capture group: match `inner`, record `(pos, mid)` into `groups[idx]`, then match `rest`.
                // Note: to support backtracking inside `inner` against `rest`, insert a marker continuation!
                self.eval_group_with_rest(inner, *idx, pos, rest, text, pos, groups)
            }
            ReNode::Backref(idx) => {
                let (s, e) = groups.get(*idx).copied().flatten()?;
                let captured = &text[s..e];
                if text[pos..].starts_with(captured) {
                    self.eval_seq(&[], rest, text, pos + captured.len(), groups)
                } else {
                    None
                }
            }
            ReNode::AnchorStart => {
                let ok = pos == 0
                    || (self.multiline && pos > 0 && text.as_bytes()[pos - 1] == b'\n');
                if ok {
                    self.eval_seq(&[], rest, text, pos, groups)
                } else {
                    None
                }
            }
            ReNode::AnchorEnd => {
                let ok = pos == text.len()
                    || (self.multiline && pos < text.len() && text.as_bytes()[pos] == b'\n');
                if ok {
                    self.eval_seq(&[], rest, text, pos, groups)
                } else {
                    None
                }
            }
            ReNode::WordBoundary => {
                let prev_word = text[..pos]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
                let next_word = text[pos..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
                if prev_word != next_word {
                    self.eval_seq(&[], rest, text, pos, groups)
                } else {
                    None
                }
            }
            ReNode::AnyNotNewline => {
                let ch = text[pos..].chars().next()?;
                if ch == '\n' || ch == '\r' {
                    None
                } else {
                    self.eval_seq(&[], rest, text, pos + ch.len_utf8(), groups)
                }
            }
            ReNode::Char(expected) => {
                let ch = text[pos..].chars().next()?;
                if ch == *expected {
                    self.eval_seq(&[], rest, text, pos + ch.len_utf8(), groups)
                } else {
                    None
                }
            }
            ReNode::Class { ranges, negated } => {
                let ch = text[pos..].chars().next()?;
                let any_hit = ranges.iter().any(|a| a.matches(ch));
                if any_hit != *negated {
                    self.eval_seq(&[], rest, text, pos + ch.len_utf8(), groups)
                } else {
                    None
                }
            }
            ReNode::Repeat {
                inner,
                min,
                max,
                greedy,
            } => self.eval_repeat(inner, *min, *max, *greedy, 0, rest, text, pos, groups),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_group_with_rest(
        &self,
        inner: &ReNode,
        idx: usize,
        group_start: usize,
        rest: &[&ReNode],
        text: &str,
        pos: usize,
        groups: &[Option<(usize, usize)>],
    ) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
        // Collect candidate end positions of `inner` (most preferred first).
        let mut candidates = Vec::new();
        self.collect_matches(inner, &[], text, pos, groups, &mut candidates);
        for (mid, mut mid_groups) in candidates {
            if idx < mid_groups.len() {
                mid_groups[idx] = Some((group_start, mid));
            }
            if let Some(res) = self.eval_seq(&[], rest, text, mid, &mid_groups) {
                return Some(res);
            }
        }
        None
    }

    fn collect_matches(
        &self,
        node: &ReNode,
        rest: &[&ReNode],
        text: &str,
        pos: usize,
        groups: &[Option<(usize, usize)>],
        out: &mut Vec<(usize, Vec<Option<(usize, usize)>>)>,
    ) {
        match node {
            ReNode::Seq(items) => {
                if let Some((first, tail)) = items.split_first() {
                    let mut combined: Vec<&ReNode> = tail.iter().collect();
                    combined.extend_from_slice(rest);
                    self.collect_matches(first, &combined, text, pos, groups, out);
                } else if let Some((&next, next_rest)) = rest.split_first() {
                    self.collect_matches(next, next_rest, text, pos, groups, out);
                } else {
                    out.push((pos, groups.to_vec()));
                }
            }
            ReNode::Alt(branches) => {
                for b in branches {
                    self.collect_matches(b, rest, text, pos, groups, out);
                }
            }
            ReNode::Repeat {
                inner,
                min,
                max,
                greedy,
            } => {
                self.collect_repeat(inner, *min, *max, *greedy, 0, rest, text, pos, groups, out);
            }
            _ => {
                if let Some((mid, mid_groups)) = self.eval_cont(node, &[], text, pos, groups) {
                    if let Some((&next, next_rest)) = rest.split_first() {
                        self.collect_matches(next, next_rest, text, mid, &mid_groups, out);
                    } else {
                        out.push((mid, mid_groups));
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_repeat(
        &self,
        inner: &ReNode,
        min: usize,
        max: Option<usize>,
        greedy: bool,
        count: usize,
        rest: &[&ReNode],
        text: &str,
        pos: usize,
        groups: &[Option<(usize, usize)>],
        out: &mut Vec<(usize, Vec<Option<(usize, usize)>>)>,
    ) {
        let can_stop = count >= min;
        let can_more = max.is_none_or(|m| count < m);
        if !greedy && can_stop {
            if let Some((&next, next_rest)) = rest.split_first() {
                self.collect_matches(next, next_rest, text, pos, groups, out);
            } else {
                out.push((pos, groups.to_vec()));
            }
        }
        if can_more {
            let mut step_matches = Vec::new();
            self.collect_matches(inner, &[], text, pos, groups, &mut step_matches);
            for (next_pos, next_groups) in step_matches {
                if next_pos == pos && count >= min {
                    continue;
                }
                self.collect_repeat(
                    inner,
                    min,
                    max,
                    greedy,
                    count + 1,
                    rest,
                    text,
                    next_pos,
                    &next_groups,
                    out,
                );
            }
        }
        if greedy && can_stop {
            if let Some((&next, next_rest)) = rest.split_first() {
                self.collect_matches(next, next_rest, text, pos, groups, out);
            } else {
                out.push((pos, groups.to_vec()));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_repeat(
        &self,
        inner: &ReNode,
        min: usize,
        max: Option<usize>,
        greedy: bool,
        count: usize,
        rest: &[&ReNode],
        text: &str,
        pos: usize,
        groups: &[Option<(usize, usize)>],
    ) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
        let can_stop = count >= min;
        let can_more = max.is_none_or(|m| count < m);

        if !greedy
            && can_stop
            && let Some(res) = self.eval_seq(&[], rest, text, pos, groups)
        {
            return Some(res);
        }

        if can_more {
            let mut step_matches = Vec::new();
            self.collect_matches(inner, &[], text, pos, groups, &mut step_matches);
            for (next_pos, next_groups) in step_matches {
                if next_pos == pos && count >= min {
                    continue;
                }
                if let Some(res) = self.eval_repeat(
                    inner,
                    min,
                    max,
                    greedy,
                    count + 1,
                    rest,
                    text,
                    next_pos,
                    &next_groups,
                ) {
                    return Some(res);
                }
            }
        }

        if greedy && can_stop {
            return self.eval_seq(&[], rest, text, pos, groups);
        }

        None
    }
}

fn append_replacement(out: &mut String, replacement: &str, caps: &Captures<'_>) {
    let bytes = replacement.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let mut num = 0usize;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                num = num * 10 + usize::from(bytes[i] - b'0');
                i += 1;
            }
            if let Some(val) = caps.get(num) {
                out.push_str(val);
            }
        } else {
            let ch = replacement[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
}

struct ReParser<'a> {
    chars: &'a [char],
    pos: usize,
    next_group: usize,
}

impl ReParser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next_char(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn parse_alt(&mut self) -> Result<ReNode, String> {
        let mut branches = vec![self.parse_seq()?];
        while self.peek() == Some('|') {
            self.pos += 1;
            branches.push(self.parse_seq()?);
        }
        if branches.len() == 1 {
            Ok(branches.pop().unwrap())
        } else {
            Ok(ReNode::Alt(branches))
        }
    }

    fn parse_seq(&mut self) -> Result<ReNode, String> {
        let mut items = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            let atom = self.parse_atom()?;
            items.push(self.parse_quantifier(atom));
        }
        if items.len() == 1 {
            Ok(items.pop().unwrap())
        } else {
            Ok(ReNode::Seq(items))
        }
    }

    fn parse_atom(&mut self) -> Result<ReNode, String> {
        let ch = self.next_char().ok_or_else(|| "Unexpected end of regex".to_owned())?;
        match ch {
            '^' => Ok(ReNode::AnchorStart),
            '$' => Ok(ReNode::AnchorEnd),
            '.' => Ok(ReNode::AnyNotNewline),
            '(' => {
                let index = if self.peek() == Some('?')
                    && self.chars.get(self.pos + 1) == Some(&':')
                {
                    self.pos += 2;
                    None
                } else {
                    let g = self.next_group;
                    self.next_group += 1;
                    Some(g)
                };
                let inner = self.parse_alt()?;
                if self.next_char() != Some(')') {
                    return Err("Unclosed '(' in regex".to_owned());
                }
                Ok(ReNode::Group {
                    inner: Box::new(inner),
                    index,
                })
            }
            '[' => self.parse_class(),
            '\\' => self.parse_escape(),
            other => Ok(ReNode::Char(other)),
        }
    }

    fn parse_escape(&mut self) -> Result<ReNode, String> {
        let esc = self.next_char().ok_or_else(|| "Trailing '\\' in regex".to_owned())?;
        match esc {
            'd' => Ok(ReNode::Class {
                ranges: vec![ClassAtom::Digit],
                negated: false,
            }),
            'D' => Ok(ReNode::Class {
                ranges: vec![ClassAtom::Digit],
                negated: true,
            }),
            'w' => Ok(ReNode::Class {
                ranges: vec![ClassAtom::Word],
                negated: false,
            }),
            'W' => Ok(ReNode::Class {
                ranges: vec![ClassAtom::Word],
                negated: true,
            }),
            's' => Ok(ReNode::Class {
                ranges: vec![ClassAtom::Space],
                negated: false,
            }),
            'S' => Ok(ReNode::Class {
                ranges: vec![ClassAtom::Space],
                negated: true,
            }),
            'b' => Ok(ReNode::WordBoundary),
            'n' => Ok(ReNode::Char('\n')),
            'r' => Ok(ReNode::Char('\r')),
            't' => Ok(ReNode::Char('\t')),
            '1'..='9' => {
                let mut idx = (esc as usize) - ('0' as usize);
                while let Some(d) = self.peek().filter(char::is_ascii_digit) {
                    let next = idx * 10 + (d as usize - '0' as usize);
                    if next < self.next_group {
                        idx = next;
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                Ok(ReNode::Backref(idx))
            }
            'u' => {
                let mut hex = String::new();
                for _ in 0..4 {
                    if let Some(h) = self.next_char() {
                        hex.push(h);
                    }
                }
                let code = u32::from_str_radix(&hex, 16).map_err(|e| e.to_string())?;
                Ok(ReNode::Char(char::from_u32(code).unwrap_or('\u{FFFD}')))
            }
            other => Ok(ReNode::Char(other)),
        }
    }

    fn parse_class(&mut self) -> Result<ReNode, String> {
        let negated = if self.peek() == Some('^') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut ranges = Vec::new();
        let mut first = true;
        while let Some(ch) = self.peek() {
            if ch == ']' && !first {
                self.pos += 1;
                return Ok(ReNode::Class { ranges, negated });
            }
            first = false;
            self.pos += 1;
            let atom = if ch == '\\' {
                let esc = self.next_char().ok_or_else(|| "Unclosed '['".to_owned())?;
                match esc {
                    'd' => ClassAtom::Digit,
                    'w' => ClassAtom::Word,
                    's' => ClassAtom::Space,
                    'S' => ClassAtom::NotSpace,
                    'n' => ClassAtom::Single('\n'),
                    'r' => ClassAtom::Single('\r'),
                    't' => ClassAtom::Single('\t'),
                    other => ClassAtom::Single(other),
                }
            } else {
                ClassAtom::Single(ch)
            };
            if let ClassAtom::Single(start_ch) = atom
                && self.peek() == Some('-')
                && self.chars.get(self.pos + 1).is_some_and(|&c| c != ']')
            {
                self.pos += 1; // '-'
                let end_raw = self.next_char().unwrap();
                let end_ch = if end_raw == '\\' {
                    match self.next_char().ok_or_else(|| "Bad range".to_owned())? {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        o => o,
                    }
                } else {
                    end_raw
                };
                ranges.push(ClassAtom::Range(start_ch, end_ch));
            } else {
                ranges.push(atom);
            }
        }
        Err("Unclosed '[' in regex".to_owned())
    }

    fn parse_quantifier(&mut self, inner: ReNode) -> ReNode {
        let (min, max) = match self.peek() {
            Some('*') => {
                self.pos += 1;
                (0, None)
            }
            Some('+') => {
                self.pos += 1;
                (1, None)
            }
            Some('?') => {
                self.pos += 1;
                (0, Some(1))
            }
            Some('{') => {
                let saved = self.pos;
                self.pos += 1;
                let mut m_str = String::new();
                while let Some(d) = self.peek().filter(char::is_ascii_digit) {
                    m_str.push(d);
                    self.pos += 1;
                }
                if m_str.is_empty() {
                    self.pos = saved;
                    return inner;
                }
                let min_v: usize = m_str.parse().unwrap();
                let max_v = if self.peek() == Some(',') {
                    self.pos += 1;
                    let mut n_str = String::new();
                    while let Some(d) = self.peek().filter(char::is_ascii_digit) {
                        n_str.push(d);
                        self.pos += 1;
                    }
                    if n_str.is_empty() {
                        None
                    } else {
                        Some(n_str.parse::<usize>().unwrap())
                    }
                } else {
                    Some(min_v)
                };
                if self.peek() != Some('}') {
                    self.pos = saved;
                    return inner;
                }
                self.pos += 1;
                (min_v, max_v)
            }
            _ => return inner,
        };
        let greedy = if self.peek() == Some('?') {
            self.pos += 1;
            false
        } else {
            true
        };
        ReNode::Repeat {
            inner: Box::new(inner),
            min,
            max,
            greedy,
        }
    }
}
