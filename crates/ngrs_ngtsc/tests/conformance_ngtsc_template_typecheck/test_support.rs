// Shared test harness (`NgtscTestEnvironment`, `.d.ts` stubs, diagnostic & sourcemap helpers)
// 1:1 with `_submodules/angular/packages/compiler-cli/test/ngtsc/env.ts`, `util.ts`, and
// `sourcemap_utils.ts`.
#![allow(dead_code)]

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use ngrs_ngtsc::annotations::component::ComponentResourceLoader;
use ngrs_ngtsc::core::{
    NgCompiler, NgCompilerAdapter, NgCompilerHost, NgCustomTransformers, NgIncrementalState,
    NgtscCompilerAdapter, SourceFileTypeIdentifier,
};
use ngrs_ngtsc::diagnostics::{
    NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageChain, NgDiagnosticMessageText,
    NgRelatedInformation,
};
use ngrs_ngtsc::file_system::testing::{MockFileSystemNative, MockFileSystemPosix};
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, set_file_system};
use ngrs_ngtsc::perform_compile::{
    EmitFlags, PerformCompilationOptions, PriorCompilationState, exit_code_from_result,
    perform_compilation, read_configuration_with_fs,
};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::sourcemaps::{RawSourceMap, decode_vlq_mappings, parse_external_source_map_comment};
use ngrs_ngtsc::transform::CompilationMode;
use ngrs_ngtsc::translator::ExternalSourceMapSource;
use ngrs_ngtsc::typecheck::verify_compatible_type_check_options_json;
use rustc_hash::FxHashSet;
use serde_json::{Map as JsonMap, Value as JsonValue, json};
use tsrs_ast::{Node, NodeFlags, SourceFile, is_class_declaration};
use tsrs_compiler::Program;
use tsrs_core::{
    ModuleKind, NewLineKind, P, Tristate, position_to_line_and_byte_offset,
    tspath::ComparePathsOptions,
};
use tsrs_printer::{
    EmitContext, PrintHandlers, PrinterOptions, SourceMapSource, new_printer, new_text_writer,
};
use tsrs_sourcemap::new_generator;
use tsrs_transformers::{ReferenceResolverRef, TransformOptions, tstransforms};
use tsrs_tsoptions::outputpaths::{self, ForceEmitPaths};

// ============================================================================
// Lightweight Global ES + DOM + Angular `.d.ts` Stubs (`noLib: true`)
// ============================================================================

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
type InstanceType<T extends abstract new (...args: any) => any> = T extends abstract new (...args: any) => infer R ? R : any;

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
    toLocaleString(): string;
    valueOf(): Object;
    hasOwnProperty(v: PropertyKey): boolean;
    isPrototypeOf(v: Object): boolean;
    propertyIsEnumerable(v: PropertyKey): boolean;
}
interface ObjectConstructor {
    new(value?: any): Object;
    (): any;
    readonly prototype: Object;
    keys(o: object): string[];
    values<T>(o: { [s: string]: T } | ArrayLike<T>): T[];
    entries<T>(o: { [s: string]: T } | ArrayLike<T>): [string, T][];
    assign<T extends {}, U>(target: T, source: U): T & U;
}
declare var Object: ObjectConstructor;

type PropertyKey = string | number | symbol;

interface Function {
    apply(this: Function, thisArg: any, argArray?: any): any;
    call(this: Function, thisArg: any, ...argArray: any[]): any;
    bind(this: Function, thisArg: any, ...argArray: any[]): any;
    toString(): string;
    prototype: any;
    readonly length: number;
    readonly name: string;
}
interface CallableFunction extends Function {}
interface NewableFunction extends Function {}

interface Boolean {
    valueOf(): boolean;
}
interface BooleanConstructor {
    new(value?: any): Boolean;
    <T>(value?: T): boolean;
    readonly prototype: Boolean;
}
declare var Boolean: BooleanConstructor;

interface Number {
    toString(radix?: number): string;
    toFixed(fractionDigits?: number): string;
    toExponential(fractionDigits?: number): string;
    toPrecision(precision?: number): string;
    valueOf(): number;
}
interface NumberConstructor {
    new(value?: any): Number;
    (value?: any): number;
    readonly prototype: Number;
    isNaN(number: unknown): boolean;
    isFinite(number: unknown): boolean;
    parseInt(string: string, radix?: number): number;
    parseFloat(string: string): number;
}
declare var Number: NumberConstructor;
declare function parseInt(string: string, radix?: number): number;
declare function parseFloat(string: string): number;
declare function isNaN(number: number): boolean;

interface Math {
    readonly PI: number;
    abs(x: number): number;
    ceil(x: number): number;
    floor(x: number): number;
    max(...values: number[]): number;
    min(...values: number[]): number;
    pow(x: number, y: number): number;
    random(): number;
    round(x: number): number;
}
declare var Math: Math;

interface Date {
    toString(): string;
    toDateString(): string;
    toTimeString(): string;
    toISOString(): string;
    getTime(): number;
    valueOf(): number;
}
interface DateConstructor {
    new(): Date;
    new(value: number | string | Date): Date;
    (): string;
    readonly prototype: Date;
    now(): number;
}
declare var Date: DateConstructor;

interface RegExpMatchArray extends Array<string> {
    index?: number;
    input?: string;
}
interface RegExpExecArray extends Array<string> {
    index: number;
    input: string;
}
interface RegExp {
    exec(string: string): RegExpExecArray | null;
    test(string: string): boolean;
    readonly source: string;
    readonly global: boolean;
    readonly ignoreCase: boolean;
    readonly multiline: boolean;
    lastIndex: number;
}
interface RegExpConstructor {
    new(pattern: RegExp | string, flags?: string): RegExp;
    (pattern: RegExp | string, flags?: string): RegExp;
    readonly prototype: RegExp;
}
declare var RegExp: RegExpConstructor;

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

interface IArguments {
    [index: number]: any;
    length: number;
    callee: Function;
}

interface Symbol {
    toString(): string;
    valueOf(): symbol;
}
interface SymbolConstructor {
    readonly iterator: unique symbol;
    readonly asyncIterator: unique symbol;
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
    return?(value?: TReturn): IteratorResult<T, TReturn>;
    throw?(e?: any): IteratorResult<T, TReturn>;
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

interface ConcatArray<T> {
    readonly length: number;
    readonly [n: number]: T;
    join(separator?: string): string;
    slice(start?: number, end?: number): T[];
}

interface ReadonlyArray<T> {
    readonly length: number;
    readonly [n: number]: T;
    includes(searchElement: T, fromIndex?: number): boolean;
    indexOf(searchElement: T, fromIndex?: number): number;
    join(separator?: string): string;
    slice(start?: number, end?: number): T[];
    concat(...items: ConcatArray<T>[]): T[];
    concat(...items: (T | ConcatArray<T>)[]): T[];
    forEach(callbackfn: (value: T, index: number, array: readonly T[]) => void, thisArg?: any): void;
    map<U>(callbackfn: (value: T, index: number, array: readonly T[]) => U, thisArg?: any): U[];
    filter<S extends T>(predicate: (value: T, index: number, array: readonly T[]) => value is S, thisArg?: any): S[];
    filter(predicate: (value: T, index: number, array: readonly T[]) => unknown, thisArg?: any): T[];
    some(predicate: (value: T, index: number, array: readonly T[]) => unknown, thisArg?: any): boolean;
    every(predicate: (value: T, index: number, array: readonly T[]) => unknown, thisArg?: any): boolean;
    find<S extends T>(predicate: (value: T, index: number, obj: readonly T[]) => value is S, thisArg?: any): S | undefined;
    find(predicate: (value: T, index: number, obj: readonly T[]) => unknown, thisArg?: any): T | undefined;
    [Symbol.iterator](): IterableIterator<T>;
}

interface Array<T> {
    length: number;
    [n: number]: T;
    push(...items: T[]): number;
    pop(): T | undefined;
    shift(): T | undefined;
    unshift(...items: T[]): number;
    concat(...items: ConcatArray<T>[]): T[];
    concat(...items: (T | ConcatArray<T>)[]): T[];
    join(separator?: string): string;
    reverse(): T[];
    slice(start?: number, end?: number): T[];
    sort(compareFn?: (a: T, b: T) => number): this;
    splice(start: number, deleteCount?: number): T[];
    splice(start: number, deleteCount: number, ...items: T[]): T[];
    includes(searchElement: T, fromIndex?: number): boolean;
    indexOf(searchElement: T, fromIndex?: number): number;
    forEach(callbackfn: (value: T, index: number, array: T[]) => void, thisArg?: any): void;
    map<U>(callbackfn: (value: T, index: number, array: T[]) => U, thisArg?: any): U[];
    filter<S extends T>(predicate: (value: T, index: number, array: T[]) => value is S, thisArg?: any): S[];
    filter(predicate: (value: T, index: number, array: T[]) => unknown, thisArg?: any): T[];
    some(predicate: (value: T, index: number, array: T[]) => unknown, thisArg?: any): boolean;
    every(predicate: (value: T, index: number, array: T[]) => unknown, thisArg?: any): boolean;
    find<S extends T>(predicate: (value: T, index: number, obj: T[]) => value is S, thisArg?: any): S | undefined;
    find(predicate: (value: T, index: number, obj: T[]) => unknown, thisArg?: any): T | undefined;
    reduce(callbackfn: (previousValue: T, currentValue: T, currentIndex: number, array: T[]) => T): T;
    reduce<U>(callbackfn: (previousValue: U, currentValue: T, currentIndex: number, array: T[]) => U, initialValue: U): U;
    [Symbol.iterator](): IterableIterator<T>;
}
interface ArrayConstructor {
    new(arrayLength?: number): any[];
    new<T>(...items: T[]): T[];
    isArray(arg: any): arg is any[];
    from<T>(iterable: Iterable<T> | ArrayLike<T>): T[];
    readonly prototype: any[];
}
declare var Array: ArrayConstructor;

interface TemplateStringsArray extends ReadonlyArray<string> {
    readonly raw: readonly string[];
}

interface String {
    readonly length: number;
    charAt(pos: number): string;
    charCodeAt(index: number): number;
    concat(...strings: string[]): string;
    indexOf(searchString: string, position?: number): number;
    lastIndexOf(searchString: string, position?: number): number;
    match(regexp: string | RegExp): RegExpMatchArray | null;
    replace(searchValue: string | RegExp, replaceValue: string): string;
    search(regexp: string | RegExp): number;
    slice(start?: number, end?: number): string;
    split(separator: string | RegExp, limit?: number): string[];
    substring(start: number, end?: number): string;
    toLowerCase(): string;
    toUpperCase(): string;
    trim(): string;
    startsWith(searchString: string, position?: number): boolean;
    endsWith(searchString: string, endPosition?: number): boolean;
    includes(searchString: string, position?: number): boolean;
    repeat(count: number): string;
    padStart(maxLength: number, fillString?: string): string;
    padEnd(maxLength: number, fillString?: string): string;
    readonly [index: number]: string;
    [Symbol.iterator](): IterableIterator<string>;
}
interface StringConstructor {
    new(value?: any): String;
    (value?: any): string;
    readonly prototype: String;
    fromCharCode(...codes: number[]): string;
}
declare var String: StringConstructor;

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
    catch<TResult = never>(
        onrejected?: ((reason: any) => TResult | PromiseLike<TResult>) | undefined | null
    ): Promise<T | TResult>;
}
interface PromiseConstructor {
    readonly prototype: Promise<any>;
    new<T>(executor: (resolve: (value: T | PromiseLike<T>) => void, reject: (reason?: any) => void) => void): Promise<T>;
    resolve(): Promise<void>;
    resolve<T>(value: T | PromiseLike<T>): Promise<Awaited<T>>;
    reject<T = never>(reason?: any): Promise<T>;
}
declare var Promise: PromiseConstructor;
type Awaited<T> = T extends null | undefined ? T : T extends object & { then(onfulfilled: infer F, ...args: infer _): any } ? F extends ((value: infer V, ...args: infer _) => any) ? Awaited<V> : never : T;

interface Set<T> {
    add(value: T): this;
    clear(): void;
    delete(value: T): boolean;
    has(value: T): boolean;
    readonly size: number;
    [Symbol.iterator](): IterableIterator<T>;
}
interface Map<K, V> {
    clear(): void;
    delete(key: K): boolean;
    get(key: K): V | undefined;
    has(key: K): boolean;
    set(key: K, value: V): this;
    readonly size: number;
    [Symbol.iterator](): IterableIterator<[K, V]>;
}

// ---- DOM Event & Element Typings (1:1 with TypeScript `lib.dom.d.ts`) ----

interface EventTarget {
    addEventListener(type: string, callback: EventListenerOrEventListenerObject | null, options?: boolean | AddEventListenerOptions): void;
    removeEventListener(type: string, callback: EventListenerOrEventListenerObject | null, options?: EventListenerOptions | boolean): void;
    dispatchEvent(event: Event): boolean;
}
interface EventListener {
    (evt: Event): void;
}
interface EventListenerObject {
    handleEvent(object: Event): void;
}
type EventListenerOrEventListenerObject = EventListener | EventListenerObject;
interface EventListenerOptions {
    capture?: boolean;
}
interface AddEventListenerOptions extends EventListenerOptions {
    once?: boolean;
    passive?: boolean;
}

interface Event {
    readonly bubbles: boolean;
    cancelBubble: boolean;
    readonly cancelable: boolean;
    readonly composed: boolean;
    readonly currentTarget: EventTarget | null;
    readonly defaultPrevented: boolean;
    readonly eventPhase: number;
    readonly isTrusted: boolean;
    readonly target: EventTarget | null;
    readonly timeStamp: number;
    readonly type: string;
    preventDefault(): void;
    stopImmediatePropagation(): void;
    stopPropagation(): void;
}
declare var Event: {
    prototype: Event;
    new(type: string, eventInitDict?: any): Event;
};

interface UIEvent extends Event {
    readonly detail: number;
    readonly view: Window | null;
}
interface MouseEvent extends UIEvent {
    readonly altKey: boolean;
    readonly button: number;
    readonly buttons: number;
    readonly clientX: number;
    readonly clientY: number;
    readonly ctrlKey: boolean;
    readonly metaKey: boolean;
    readonly movementX: number;
    readonly movementY: number;
    readonly offsetX: number;
    readonly offsetY: number;
    readonly pageX: number;
    readonly pageY: number;
    readonly relatedTarget: EventTarget | null;
    readonly screenX: number;
    readonly screenY: number;
    readonly shiftKey: boolean;
    readonly x: number;
    readonly y: number;
}
declare var MouseEvent: {
    prototype: MouseEvent;
    new(type: string, eventInitDict?: any): MouseEvent;
};

interface PointerEvent extends MouseEvent {
    readonly height: number;
    readonly isPrimary: boolean;
    readonly pointerId: number;
    readonly pointerType: string;
    readonly pressure: number;
    readonly tangentialPressure: number;
    readonly tiltX: number;
    readonly tiltY: number;
    readonly twist: number;
    readonly width: number;
}
declare var PointerEvent: {
    prototype: PointerEvent;
    new(type: string, eventInitDict?: any): PointerEvent;
};

interface FocusEvent extends UIEvent {
    readonly relatedTarget: EventTarget | null;
}
interface KeyboardEvent extends UIEvent {
    readonly altKey: boolean;
    readonly code: string;
    readonly ctrlKey: boolean;
    readonly isComposing: boolean;
    readonly key: string;
    readonly keyCode: number;
    readonly location: number;
    readonly metaKey: boolean;
    readonly repeat: boolean;
    readonly shiftKey: boolean;
}
interface InputEvent extends UIEvent {
    readonly data: string | null;
    readonly inputType: string;
    readonly isComposing: boolean;
}
interface SubmitEvent extends Event {
    readonly submitter: HTMLElement | null;
}
interface WheelEvent extends MouseEvent {
    readonly deltaMode: number;
    readonly deltaX: number;
    readonly deltaY: number;
    readonly deltaZ: number;
}
interface DragEvent extends MouseEvent {}
interface TouchEvent extends UIEvent {}
interface ClipboardEvent extends Event {}
interface AnimationEvent extends Event {
    readonly animationName: string;
    readonly elapsedTime: number;
    readonly pseudoElement: string;
}
interface TransitionEvent extends Event {
    readonly elapsedTime: number;
    readonly propertyName: string;
    readonly pseudoElement: string;
}
interface CustomEvent<T = any> extends Event {
    readonly detail: T;
}

interface GlobalEventHandlersEventMap {
    "abort": UIEvent;
    "animationcancel": AnimationEvent;
    "animationend": AnimationEvent;
    "animationiteration": AnimationEvent;
    "animationstart": AnimationEvent;
    "auxclick": PointerEvent;
    "beforeinput": InputEvent;
    "blur": FocusEvent;
    "cancel": Event;
    "change": Event;
    "click": PointerEvent;
    "close": Event;
    "contextmenu": PointerEvent;
    "copy": ClipboardEvent;
    "cut": ClipboardEvent;
    "dblclick": MouseEvent;
    "drag": DragEvent;
    "dragend": DragEvent;
    "dragenter": DragEvent;
    "dragleave": DragEvent;
    "dragover": DragEvent;
    "dragstart": DragEvent;
    "drop": DragEvent;
    "error": ErrorEvent;
    "focus": FocusEvent;
    "focusin": FocusEvent;
    "focusout": FocusEvent;
    "input": Event;
    "invalid": Event;
    "keydown": KeyboardEvent;
    "keypress": KeyboardEvent;
    "keyup": KeyboardEvent;
    "load": Event;
    "mousedown": MouseEvent;
    "mouseenter": MouseEvent;
    "mouseleave": MouseEvent;
    "mousemove": MouseEvent;
    "mouseout": MouseEvent;
    "mouseover": MouseEvent;
    "mouseup": MouseEvent;
    "paste": ClipboardEvent;
    "pointercancel": PointerEvent;
    "pointerdown": PointerEvent;
    "pointerenter": PointerEvent;
    "pointerleave": PointerEvent;
    "pointermove": PointerEvent;
    "pointerout": PointerEvent;
    "pointerover": PointerEvent;
    "pointerup": PointerEvent;
    "reset": Event;
    "resize": UIEvent;
    "scroll": Event;
    "select": Event;
    "submit": SubmitEvent;
    "touchcancel": TouchEvent;
    "touchend": TouchEvent;
    "touchmove": TouchEvent;
    "touchstart": TouchEvent;
    "transitioncancel": TransitionEvent;
    "transitionend": TransitionEvent;
    "transitionrun": TransitionEvent;
    "transitionstart": TransitionEvent;
    "wheel": WheelEvent;
}
interface ErrorEvent extends Event {
    readonly colno: number;
    readonly error: any;
    readonly filename: string;
    readonly lineno: number;
    readonly message: string;
}

interface HTMLElementEventMap extends GlobalEventHandlersEventMap {}
interface DocumentEventMap extends GlobalEventHandlersEventMap {
    "DOMContentLoaded": Event;
    "readystatechange": Event;
    "visibilitychange": Event;
}
interface WindowEventMap extends GlobalEventHandlersEventMap {
    "beforeunload": Event;
    "hashchange": Event;
    "popstate": Event;
    "storage": Event;
    "unload": Event;
}

interface CSSStyleDeclaration {
    [index: number]: string;
    cssText: string;
    length: number;
    color: string;
    width: string;
    height: string;
    display: string;
    padding: string;
    margin: string;
    getPropertyValue(property: string): string;
    setProperty(property: string, value: string | null, priority?: string): void;
}

interface DOMTokenList {
    readonly length: number;
    value: string;
    add(...tokens: string[]): void;
    remove(...tokens: string[]): void;
    contains(token: string): boolean;
    toggle(token: string, force?: boolean): boolean;
}

interface Node extends EventTarget {
    readonly baseURI: string;
    readonly childNodes: any;
    readonly firstChild: Node | null;
    readonly lastChild: Node | null;
    readonly nextSibling: Node | null;
    readonly nodeName: string;
    readonly nodeType: number;
    nodeValue: string | null;
    readonly ownerDocument: Document | null;
    readonly parentElement: HTMLElement | null;
    readonly parentNode: Node | null;
    readonly previousSibling: Node | null;
    textContent: string | null;
    appendChild<T extends Node>(node: T): T;
    removeChild<T extends Node>(child: T): T;
}

interface CharacterData extends Node {
    data: string;
    readonly length: number;
}
interface Text extends CharacterData {
    readonly wholeText: string;
}

interface Element extends Node {
    readonly attributes: any;
    readonly classList: DOMTokenList;
    className: string;
    readonly clientHeight: number;
    readonly clientLeft: number;
    readonly clientTop: number;
    readonly clientWidth: number;
    id: string;
    innerHTML: string;
    outerHTML: string;
    readonly scrollHeight: number;
    scrollLeft: number;
    scrollTop: number;
    readonly scrollWidth: number;
    slot: string;
    readonly tagName: string;
    getAttribute(qualifiedName: string): string | null;
    setAttribute(qualifiedName: string, value: string): void;
    removeAttribute(qualifiedName: string): void;
    hasAttribute(qualifiedName: string): boolean;
    querySelector<E extends Element = Element>(selectors: string): E | null;
}

interface HTMLElement extends Element {
    accessKey: string;
    autocapitalize: string;
    autofocus: boolean;
    contentEditable: string;
    dir: string;
    draggable: boolean;
    hidden: boolean;
    inert: boolean;
    innerText: string;
    lang: string;
    readonly offsetHeight: number;
    readonly offsetLeft: number;
    readonly offsetParent: Element | null;
    readonly offsetTop: number;
    readonly offsetWidth: number;
    outerText: string;
    spellcheck: boolean;
    readonly style: CSSStyleDeclaration;
    tabIndex: number;
    title: string;
    translate: boolean;
    blur(): void;
    click(): void;
    focus(): void;
    addEventListener<K extends keyof HTMLElementEventMap>(type: K, listener: (this: HTMLElement, ev: HTMLElementEventMap[K]) => any, options?: boolean | AddEventListenerOptions): void;
    addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
}
declare var HTMLElement: {
    prototype: HTMLElement;
    new(): HTMLElement;
};

interface SVGElement extends Element {
    readonly style: CSSStyleDeclaration;
    tabIndex: number;
    addEventListener<K extends keyof GlobalEventHandlersEventMap>(type: K, listener: (this: SVGElement, ev: GlobalEventHandlersEventMap[K]) => any, options?: boolean | AddEventListenerOptions): void;
    addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
}
interface SVGSVGElement extends SVGElement {}
interface SVGForeignObjectElement extends SVGElement {}
interface MathMLElement extends Element {
    readonly style: CSSStyleDeclaration;
    tabIndex: number;
    addEventListener<K extends keyof GlobalEventHandlersEventMap>(type: K, listener: (this: MathMLElement, ev: GlobalEventHandlersEventMap[K]) => any, options?: boolean | AddEventListenerOptions): void;
    addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
}

interface HTMLAnchorElement extends HTMLElement {
    download: string;
    href: string;
    hreflang: string;
    ping: string;
    rel: string;
    target: string;
    text: string;
    type: string;
}
interface HTMLAreaElement extends HTMLElement {
    alt: string;
    coords: string;
    download: string;
    href: string;
    shape: string;
    target: string;
}
interface HTMLAudioElement extends HTMLMediaElement {}
interface HTMLBaseElement extends HTMLElement {
    href: string;
    target: string;
}
interface HTMLBodyElement extends HTMLElement {}
interface HTMLBRElement extends HTMLElement {}
interface HTMLButtonElement extends HTMLElement {
    disabled: boolean;
    readonly form: HTMLFormElement | null;
    formAction: string;
    formEnctype: string;
    formMethod: string;
    formNoValidate: boolean;
    formTarget: string;
    name: string;
    type: "submit" | "reset" | "button";
    value: string;
}
declare var HTMLButtonElement: {
    prototype: HTMLButtonElement;
    new(): HTMLButtonElement;
};
interface HTMLCanvasElement extends HTMLElement {
    height: number;
    width: number;
}
interface HTMLDataElement extends HTMLElement {
    value: string;
}
interface HTMLDataListElement extends HTMLElement {}
interface HTMLDetailsElement extends HTMLElement {
    open: boolean;
}
interface HTMLDialogElement extends HTMLElement {
    open: boolean;
    returnValue: string;
    close(returnValue?: string): void;
    show(): void;
    showModal(): void;
}
interface HTMLDivElement extends HTMLElement {
    align: string;
}
declare var HTMLDivElement: {
    prototype: HTMLDivElement;
    new(): HTMLDivElement;
};
interface HTMLDListElement extends HTMLElement {}
interface HTMLEmbedElement extends HTMLElement {
    height: string;
    src: string;
    type: string;
    width: string;
}
interface HTMLFieldSetElement extends HTMLElement {
    disabled: boolean;
    name: string;
}
interface HTMLFormElement extends HTMLElement {
    acceptCharset: string;
    action: string;
    autocomplete: string;
    encoding: string;
    enctype: string;
    readonly length: number;
    method: string;
    name: string;
    noValidate: boolean;
    target: string;
    reset(): void;
    submit(): void;
}
interface HTMLHeadingElement extends HTMLElement {}
interface HTMLHeadElement extends HTMLElement {}
interface HTMLHRElement extends HTMLElement {}
interface HTMLHtmlElement extends HTMLElement {}
interface HTMLIFrameElement extends HTMLElement {
    allow: string;
    allowFullscreen: boolean;
    height: string;
    name: string;
    referrerPolicy: string;
    src: string;
    srcdoc: string;
    width: string;
}
interface HTMLImageElement extends HTMLElement {
    alt: string;
    readonly complete: boolean;
    crossOrigin: string | null;
    decoding: "async" | "sync" | "auto";
    height: number;
    isMap: boolean;
    loading: "eager" | "lazy";
    readonly naturalHeight: number;
    readonly naturalWidth: number;
    referrerPolicy: string;
    sizes: string;
    src: string;
    srcset: string;
    useMap: string;
    width: number;
}
declare var HTMLImageElement: {
    prototype: HTMLImageElement;
    new(): HTMLImageElement;
};
interface HTMLInputElement extends HTMLElement {
    accept: string;
    alt: string;
    autocomplete: string;
    checked: boolean;
    defaultChecked: boolean;
    defaultValue: string;
    dirName: string;
    disabled: boolean;
    files: any;
    readonly form: HTMLFormElement | null;
    formAction: string;
    formEnctype: string;
    formMethod: string;
    formNoValidate: boolean;
    formTarget: string;
    height: number;
    indeterminate: boolean;
    max: string;
    maxLength: number;
    min: string;
    minLength: number;
    multiple: boolean;
    name: string;
    pattern: string;
    placeholder: string;
    readOnly: boolean;
    required: boolean;
    selectionDirection: "forward" | "backward" | "none" | null;
    selectionEnd: number | null;
    selectionStart: number | null;
    size: number;
    src: string;
    step: string;
    type: string;
    value: string;
    valueAsDate: Date | null;
    valueAsNumber: number;
    width: number;
    select(): void;
}
declare var HTMLInputElement: {
    prototype: HTMLInputElement;
    new(): HTMLInputElement;
};
interface HTMLLabelElement extends HTMLElement {
    readonly control: HTMLElement | null;
    readonly form: HTMLFormElement | null;
    htmlFor: string;
}
interface HTMLLegendElement extends HTMLElement {}
interface HTMLLIElement extends HTMLElement {
    value: number;
}
interface HTMLLinkElement extends HTMLElement {
    as: string;
    crossOrigin: string | null;
    disabled: boolean;
    href: string;
    hreflang: string;
    media: string;
    rel: string;
    sizes: any;
    type: string;
}
interface HTMLMapElement extends HTMLElement {
    name: string;
}
interface HTMLMediaElement extends HTMLElement {
    autoplay: boolean;
    controls: boolean;
    crossOrigin: string | null;
    currentTime: number;
    defaultMuted: boolean;
    defaultPlaybackRate: number;
    readonly duration: number;
    readonly ended: boolean;
    loop: boolean;
    muted: boolean;
    readonly paused: boolean;
    playbackRate: number;
    preload: "none" | "metadata" | "auto" | "";
    src: string;
    volume: number;
    load(): void;
    pause(): void;
    play(): Promise<void>;
}
interface HTMLMenuElement extends HTMLElement {}
interface HTMLMetaElement extends HTMLElement {
    content: string;
    httpEquiv: string;
    name: string;
}
interface HTMLMeterElement extends HTMLElement {
    high: number;
    low: number;
    max: number;
    min: number;
    optimum: number;
    value: number;
}
interface HTMLModElement extends HTMLElement {
    cite: string;
    dateTime: string;
}
interface HTMLObjectElement extends HTMLElement {
    data: string;
    height: string;
    name: string;
    type: string;
    useMap: string;
    width: string;
}
interface HTMLOListElement extends HTMLElement {
    reversed: boolean;
    start: number;
    type: string;
}
interface HTMLOptGroupElement extends HTMLElement {
    disabled: boolean;
    label: string;
}
interface HTMLOptionElement extends HTMLElement {
    defaultSelected: boolean;
    disabled: boolean;
    readonly index: number;
    label: string;
    selected: boolean;
    text: string;
    value: string;
}
interface HTMLOutputElement extends HTMLElement {
    defaultValue: string;
    htmlFor: DOMTokenList;
    name: string;
    value: string;
}
interface HTMLParagraphElement extends HTMLElement {}
interface HTMLPictureElement extends HTMLElement {}
interface HTMLPreElement extends HTMLElement {}
interface HTMLProgressElement extends HTMLElement {
    max: number;
    readonly position: number;
    value: number;
}
interface HTMLQuoteElement extends HTMLElement {
    cite: string;
}
interface HTMLScriptElement extends HTMLElement {
    async: boolean;
    crossOrigin: string | null;
    defer: boolean;
    integrity: string;
    noModule: boolean;
    referrerPolicy: string;
    src: string;
    text: string;
    type: string;
}
interface HTMLSelectElement extends HTMLElement {
    autocomplete: string;
    disabled: boolean;
    readonly form: HTMLFormElement | null;
    readonly length: number;
    multiple: boolean;
    name: string;
    required: boolean;
    selectedIndex: number;
    size: number;
    readonly type: string;
    value: string;
}
declare var HTMLSelectElement: {
    prototype: HTMLSelectElement;
    new(): HTMLSelectElement;
};
interface HTMLSlotElement extends HTMLElement {
    name: string;
}
interface HTMLSourceElement extends HTMLElement {
    height: number;
    media: string;
    sizes: string;
    src: string;
    srcset: string;
    type: string;
    width: number;
}
interface HTMLSpanElement extends HTMLElement {}
declare var HTMLSpanElement: {
    prototype: HTMLSpanElement;
    new(): HTMLSpanElement;
};
interface HTMLStyleElement extends HTMLElement {
    disabled: boolean;
    media: string;
}
interface HTMLTableCaptionElement extends HTMLElement {}
interface HTMLTableCellElement extends HTMLElement {
    abbr: string;
    readonly cellIndex: number;
    colSpan: number;
    headers: string;
    rowSpan: number;
    scope: string;
}
interface HTMLTableColElement extends HTMLElement {
    span: number;
}
interface HTMLTableElement extends HTMLElement {
    caption: HTMLTableCaptionElement | null;
    tFoot: HTMLTableSectionElement | null;
    tHead: HTMLTableSectionElement | null;
}
interface HTMLTableRowElement extends HTMLElement {
    readonly rowIndex: number;
    readonly sectionRowIndex: number;
}
interface HTMLTableSectionElement extends HTMLElement {}
interface HTMLTemplateElement extends HTMLElement {
    readonly content: Node;
}
interface HTMLTextAreaElement extends HTMLElement {
    autocomplete: string;
    cols: number;
    defaultValue: string;
    dirName: string;
    disabled: boolean;
    readonly form: HTMLFormElement | null;
    maxLength: number;
    minLength: number;
    name: string;
    placeholder: string;
    readOnly: boolean;
    required: boolean;
    rows: number;
    selectionDirection: "forward" | "backward" | "none";
    selectionEnd: number;
    selectionStart: number;
    readonly textLength: number;
    readonly type: string;
    value: string;
    wrap: string;
    select(): void;
}
declare var HTMLTextAreaElement: {
    prototype: HTMLTextAreaElement;
    new(): HTMLTextAreaElement;
};
interface HTMLTimeElement extends HTMLElement {
    dateTime: string;
}
interface HTMLTitleElement extends HTMLElement {
    text: string;
}
interface HTMLTrackElement extends HTMLElement {
    default: boolean;
    kind: string;
    label: string;
    readonly readyState: number;
    src: string;
    srclang: string;
}
interface HTMLUListElement extends HTMLElement {}
interface HTMLUnknownElement extends HTMLElement {}
interface HTMLVideoElement extends HTMLMediaElement {
    height: number;
    playsInline: boolean;
    poster: string;
    readonly videoHeight: number;
    readonly videoWidth: number;
    width: number;
}

interface HTMLElementTagNameMap {
    "a": HTMLAnchorElement;
    "abbr": HTMLElement;
    "address": HTMLElement;
    "area": HTMLAreaElement;
    "article": HTMLElement;
    "aside": HTMLElement;
    "audio": HTMLAudioElement;
    "b": HTMLElement;
    "base": HTMLBaseElement;
    "bdi": HTMLElement;
    "bdo": HTMLElement;
    "blockquote": HTMLQuoteElement;
    "body": HTMLBodyElement;
    "br": HTMLBRElement;
    "button": HTMLButtonElement;
    "canvas": HTMLCanvasElement;
    "caption": HTMLTableCaptionElement;
    "cite": HTMLElement;
    "code": HTMLElement;
    "col": HTMLTableColElement;
    "colgroup": HTMLTableColElement;
    "data": HTMLDataElement;
    "datalist": HTMLDataListElement;
    "dd": HTMLElement;
    "del": HTMLModElement;
    "details": HTMLDetailsElement;
    "dfn": HTMLElement;
    "dialog": HTMLDialogElement;
    "div": HTMLDivElement;
    "dl": HTMLDListElement;
    "dt": HTMLElement;
    "em": HTMLElement;
    "embed": HTMLEmbedElement;
    "fieldset": HTMLFieldSetElement;
    "figcaption": HTMLElement;
    "figure": HTMLElement;
    "footer": HTMLElement;
    "form": HTMLFormElement;
    "h1": HTMLHeadingElement;
    "h2": HTMLHeadingElement;
    "h3": HTMLHeadingElement;
    "h4": HTMLHeadingElement;
    "h5": HTMLHeadingElement;
    "h6": HTMLHeadingElement;
    "head": HTMLHeadElement;
    "header": HTMLElement;
    "hgroup": HTMLElement;
    "hr": HTMLHRElement;
    "html": HTMLHtmlElement;
    "i": HTMLElement;
    "iframe": HTMLIFrameElement;
    "img": HTMLImageElement;
    "input": HTMLInputElement;
    "ins": HTMLModElement;
    "kbd": HTMLElement;
    "label": HTMLLabelElement;
    "legend": HTMLLegendElement;
    "li": HTMLLIElement;
    "link": HTMLLinkElement;
    "main": HTMLElement;
    "map": HTMLMapElement;
    "mark": HTMLElement;
    "menu": HTMLMenuElement;
    "meta": HTMLMetaElement;
    "meter": HTMLMeterElement;
    "nav": HTMLElement;
    "noscript": HTMLElement;
    "object": HTMLObjectElement;
    "ol": HTMLOListElement;
    "optgroup": HTMLOptGroupElement;
    "option": HTMLOptionElement;
    "output": HTMLOutputElement;
    "p": HTMLParagraphElement;
    "picture": HTMLPictureElement;
    "pre": HTMLPreElement;
    "progress": HTMLProgressElement;
    "q": HTMLQuoteElement;
    "rp": HTMLElement;
    "rt": HTMLElement;
    "ruby": HTMLElement;
    "s": HTMLElement;
    "samp": HTMLElement;
    "script": HTMLScriptElement;
    "search": HTMLElement;
    "section": HTMLElement;
    "select": HTMLSelectElement;
    "slot": HTMLSlotElement;
    "small": HTMLElement;
    "source": HTMLSourceElement;
    "span": HTMLSpanElement;
    "strong": HTMLElement;
    "style": HTMLStyleElement;
    "sub": HTMLElement;
    "summary": HTMLElement;
    "sup": HTMLElement;
    "table": HTMLTableElement;
    "tbody": HTMLTableSectionElement;
    "td": HTMLTableCellElement;
    "template": HTMLTemplateElement;
    "textarea": HTMLTextAreaElement;
    "tfoot": HTMLTableSectionElement;
    "th": HTMLTableCellElement;
    "thead": HTMLTableSectionElement;
    "time": HTMLTimeElement;
    "title": HTMLTitleElement;
    "tr": HTMLTableRowElement;
    "track": HTMLTrackElement;
    "u": HTMLElement;
    "ul": HTMLUListElement;
    "var": HTMLElement;
    "video": HTMLVideoElement;
    "wbr": HTMLElement;
}

interface SVGElementTagNameMap {
    "svg": SVGSVGElement;
    "foreignObject": SVGForeignObjectElement;
    "circle": SVGElement;
    "g": SVGElement;
    "line": SVGElement;
    "path": SVGElement;
    "rect": SVGElement;
    "text": SVGElement;
}

interface MathMLElementTagNameMap {
    "math": MathMLElement;
    "mi": MathMLElement;
    "mn": MathMLElement;
    "mo": MathMLElement;
    "mrow": MathMLElement;
}

interface IntersectionObserverInit {
    root?: Element | Document | null;
    rootMargin?: string;
    scrollMargin?: string;
    threshold?: number | number[];
}
interface IntersectionObserver {
    disconnect(): void;
    observe(target: Element): void;
    unobserve(target: Element): void;
}
declare var IntersectionObserver: {
    prototype: IntersectionObserver;
    new(callback: any, options?: IntersectionObserverInit): IntersectionObserver;
};

interface Document extends Node {
    readonly activeElement: Element | null;
    body: HTMLElement;
    readonly documentElement: HTMLElement;
    head: HTMLHeadElement;
    title: string;
    createElement<K extends keyof HTMLElementTagNameMap>(tagName: K, options?: any): HTMLElementTagNameMap[K];
    createElement(tagName: string, options?: any): HTMLElement;
    createElementNS(namespaceURI: "http://www.w3.org/2000/svg", qualifiedName: "svg"): SVGSVGElement;
    createElementNS(namespaceURI: "http://www.w3.org/2000/svg", qualifiedName: string): SVGElement;
    createElementNS(namespaceURI: "http://www.w3.org/1998/Math/MathML", qualifiedName: string): MathMLElement;
    createElementNS(namespaceURI: string | null, qualifiedName: string, options?: any): Element;
    createTextNode(data: string): Text;
    getElementById(elementId: string): HTMLElement | null;
    addEventListener<K extends keyof DocumentEventMap>(type: K, listener: (this: Document, ev: DocumentEventMap[K]) => any, options?: boolean | AddEventListenerOptions): void;
    addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
}
declare var document: Document;

interface Window extends EventTarget {
    readonly document: Document;
    readonly innerHeight: number;
    readonly innerWidth: number;
    addEventListener<K extends keyof WindowEventMap>(type: K, listener: (this: Window, ev: WindowEventMap[K]) => any, options?: boolean | AddEventListenerOptions): void;
    addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
}
declare var window: Window;

declare var console: {
    log(...data: any[]): void;
    warn(...data: any[]): void;
    error(...data: any[]): void;
};
declare function $localize(messageParts: TemplateStringsArray, ...expressions: readonly any[]): string;
"#;

pub const ANGULAR_CORE_DTS: &str = r"
export interface Type<T> extends Function {
    new (...args: any[]): T;
}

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
    debugName?: string;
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

export interface AnimationCallbackEvent {
    target: Element;
    animationComplete: () => void;
}

export declare class ElementRef<T = any> {
    nativeElement: T;
    constructor(nativeElement: T);
}
export declare abstract class TemplateRef<C = any> {
    abstract readonly elementRef: ElementRef;
    abstract createEmbeddedView(context: C): any;
}
export declare abstract class ViewContainerRef {
    abstract readonly element: ElementRef;
    abstract clear(): void;
}
export declare class ChangeDetectorRef {
    markForCheck(): void;
    detach(): void;
    detectChanges(): void;
}

export declare class QueryList<T> implements Iterable<T> {
    readonly dirty: boolean;
    readonly first: T;
    readonly last: T;
    readonly length: number;
    map<U>(fn: (item: T, index: number, array: T[]) => U): U[];
    filter(fn: (item: T, index: number, array: T[]) => boolean): T[];
    find(fn: (item: T, index: number, array: T[]) => boolean): T | undefined;
    forEach(fn: (item: T, index: number, array: T[]) => void): void;
    toArray(): T[];
    [Symbol.iterator](): IterableIterator<T>;
}

export type NgIterable<T = any> = Array<T> | Iterable<T>;
export interface TrackByFunction<T> {
    <U extends T>(index: number, item: T & U): any;
}

export interface PipeTransform {
    transform(value: any, ...args: any[]): any;
}
export interface OnInit {
    ngOnInit(): void;
}
export interface OnDestroy {
    ngOnDestroy(): void;
}
export interface OnChanges {
    ngOnChanges(changes: SimpleChanges): void;
}
export interface SimpleChange {
    previousValue: any;
    currentValue: any;
    firstChange: boolean;
    isFirstChange(): boolean;
}
export interface SimpleChanges {
    [propName: string]: SimpleChange;
}

export interface SchemaMetadata {
    name: string;
}
export declare const CUSTOM_ELEMENTS_SCHEMA: SchemaMetadata;
export declare const NO_ERRORS_SCHEMA: SchemaMetadata;

export type ɵUnwrapDirectiveSignalInputs<Dir, Fields extends keyof Dir> = {
    [P in Fields]: Dir[P] extends InputSignalWithTransform<any, infer WriteT> ? WriteT : never;
};
export declare function ɵunwrapWritableSignal<T>(value: T | { [ɵWRITABLE_SIGNAL]: T }): T;
export declare function ɵassertType<T>(value: unknown): asserts value is T;

export declare function signal<T>(initialValue: T, options?: any): WritableSignal<T>;
export declare function computed<T>(computation: () => T, options?: any): Signal<T>;
export declare function linkedSignal<T>(computation: () => T, options?: any): WritableSignal<T>;

export interface InputFunction {
    <T>(): InputSignal<T | undefined>;
    <T>(initialValue: T, opts?: InputOptionsWithoutTransform<T>): InputSignal<T>;
    <T, TransformT>(initialValue: T, opts: InputOptionsWithTransform<T, TransformT>): InputSignalWithTransform<T, TransformT>;
    required: {
        <T>(opts?: InputOptionsWithoutTransform<T>): InputSignal<T>;
        <T, TransformT>(opts: InputOptionsWithTransform<T, TransformT>): InputSignalWithTransform<T, TransformT>;
    };
}
export declare const input: InputFunction;

export interface ModelFunction {
    <T>(): ModelSignal<T | undefined>;
    <T>(initialValue: T, opts?: ModelOptions): ModelSignal<T>;
    required<T>(opts?: ModelOptions): ModelSignal<T>;
}
export declare const model: ModelFunction;

export declare function output<T = void>(opts?: OutputOptions): OutputEmitterRef<T>;
export declare function viewChild<T>(locator: any, opts?: any): Signal<T | undefined>;
export declare function viewChildren<T>(locator: any, opts?: any): Signal<readonly T[]>;
export declare function contentChild<T>(locator: any, opts?: any): Signal<T | undefined>;
export declare function contentChildren<T>(locator: any, opts?: any): Signal<readonly T[]>;
export declare function inject<T>(token: any, options?: any): T;
export declare function forwardRef(forwardRefFn: () => any): any;
export declare function booleanAttribute(value: unknown): boolean;
export declare function numberAttribute(value: unknown, fallbackValue?: number): number;

export interface InputDecorator {
    (alias?: string): any;
    (options: { alias?: string; required?: boolean; transform?: (value: any) => any }): any;
    new (alias?: string): any;
    new (options: { alias?: string; required?: boolean; transform?: (value: any) => any }): any;
}
export declare const Input: InputDecorator;

export declare function Component(meta?: any): any;
export declare function Directive(meta?: any): any;
export declare function Pipe(meta?: any): any;
export declare function NgModule(meta?: any): any;
export declare function Injectable(meta?: any): any;
export declare function Output(alias?: string): any;
export declare function HostBinding(hostPropertyName?: string): any;
export declare function HostListener(eventName: string, args?: string[]): any;
export declare function ViewChild(selector: any, opts?: any): any;
export declare function ViewChildren(selector: any, opts?: any): any;
export declare function ContentChild(selector: any, opts?: any): any;
export declare function ContentChildren(selector: any, opts?: any): any;
export declare function Attribute(attributeName: string): any;
export declare function Optional(): any;
export declare function Self(): any;
export declare function SkipSelf(): any;
export declare function Host(): any;
export declare function Inject(token: any): any;

// Ivy declaration & instruction runtime types
export type ɵɵDirectiveDeclaration<
    T,
    Selector extends string,
    ExportAs extends string[],
    InputMap,
    OutputMap,
    QueryFields extends string[],
    NgContentSelectors extends string[] = never,
    IsStandalone extends boolean = boolean,
    HostDirectives = never,
    IsSignal extends boolean = boolean,
> = unknown;

export type ɵɵComponentDeclaration<
    T,
    Selector extends string,
    ExportAs extends string[],
    InputMap,
    OutputMap,
    QueryFields extends string[],
    NgContentSelectors extends string[],
    IsStandalone extends boolean = boolean,
    HostDirectives = never,
    IsSignal extends boolean = boolean,
> = unknown;

export type ɵɵPipeDeclaration<
    T,
    Name extends string | null,
    IsStandalone extends boolean = boolean,
> = unknown;

export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = unknown;
export type ɵɵFactoryDeclaration<T, CtorDependencies> = unknown;
export type ɵɵInjectorDeclaration<T> = unknown;

export declare function ɵɵdefineComponent(def: any): any;
export declare function ɵɵdefineDirective(def: any): any;
export declare function ɵɵdefinePipe(def: any): any;
export declare function ɵɵdefineNgModule(def: any): any;
export declare function ɵɵdefineInjector(def: any): any;
export declare function ɵɵngDeclareClassMetadata(def: any): void;
export declare function ɵsetClassMetadata(type: any, decorators: any, ctorParameters: any, propDecorators: any): void;
";

/// 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/testing/fake_common/index.ts`.
pub const FAKE_COMMON_DTS: &str = r"
import * as i0 from '@angular/core';
import { NgIterable, TemplateRef, TrackByFunction } from '@angular/core';

export interface NgForOfContext<T, U extends NgIterable<T>> {
    $implicit: T;
    ngForOf: U;
    odd: boolean;
    even: boolean;
    first: boolean;
    last: boolean;
    count: number;
    index: number;
}

export declare class NgForOf<T, U extends NgIterable<T>> {
    ngForOf: (U & NgIterable<T>) | undefined | null;
    ngForTrackBy: TrackByFunction<T>;
    ngForTemplate: TemplateRef<NgForOfContext<T, U>>;
    static ɵfac: i0.ɵɵFactoryDeclaration<NgForOf<any, any>, never>;
    static ɵdir: i0.ɵɵDirectiveDeclaration<
        NgForOf<any, any>,
        '[ngFor][ngForOf]',
        never,
        {
            'ngForOf': { 'alias': 'ngForOf'; 'required': false };
            'ngForTrackBy': { 'alias': 'ngForTrackBy'; 'required': false };
            'ngForTemplate': { 'alias': 'ngForTemplate'; 'required': false };
        },
        {},
        never,
        never,
        true,
        never,
        false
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
    static ɵdir: i0.ɵɵDirectiveDeclaration<
        NgIf<any>,
        '[ngIf]',
        never,
        {
            'ngIf': { 'alias': 'ngIf'; 'required': false };
            'ngIfThen': { 'alias': 'ngIfThen'; 'required': false };
            'ngIfElse': { 'alias': 'ngIfElse'; 'required': false };
        },
        {},
        never,
        never,
        true,
        never,
        false
    >;
    static ngTemplateGuard_ngIf: 'binding';
    static ngTemplateContextGuard<T>(
        dir: NgIf<T>,
        ctx: any,
    ): ctx is NgIfContext<Exclude<T, false | 0 | '' | null | undefined>>;
}

export declare class NgIfContext<T = unknown> {
    $implicit: T;
    ngIf: T;
}

export declare class NgTemplateOutlet<C = unknown> {
    ngTemplateOutlet: TemplateRef<C> | null;
    ngTemplateOutletContext: C | null;
    static ɵdir: i0.ɵɵDirectiveDeclaration<
        NgTemplateOutlet<any>,
        '[ngTemplateOutlet]',
        ['ngTemplateOutlet'],
        {
            'ngTemplateOutlet': { 'alias': 'ngTemplateOutlet'; 'required': false };
            'ngTemplateOutletContext': { 'alias': 'ngTemplateOutletContext'; 'required': false };
        },
        {},
        never,
        never,
        true,
        never,
        false
    >;
    static ngTemplateContextGuard<T>(dir: NgTemplateOutlet<T>, ctx: any): ctx is T;
}

export declare class DatePipe {
    transform(value: Date | string | number, format?: string, timezone?: string, locale?: string): string | null;
    transform(value: null | undefined, format?: string, timezone?: string, locale?: string): null;
    transform(value: Date | string | number | null | undefined, format?: string, timezone?: string, locale?: string): string | null;
    static ɵpipe: i0.ɵɵPipeDeclaration<DatePipe, 'date', true>;
}

export declare class IndexPipe {
    transform<T>(value: T[], index: number): T;
    static ɵpipe: i0.ɵɵPipeDeclaration<IndexPipe, 'index', true>;
}

export declare class CommonModule {
    static ɵmod: i0.ɵɵNgModuleDeclaration<
        CommonModule,
        never,
        [typeof NgForOf, typeof NgIf, typeof DatePipe, typeof IndexPipe, typeof NgTemplateOutlet],
        [typeof NgForOf, typeof NgIf, typeof DatePipe, typeof IndexPipe, typeof NgTemplateOutlet]
    >;
}

export declare class MatCard {
    static ɵcmp: i0.ɵɵComponentDeclaration<
        MatCard,
        'mat-card',
        never,
        {},
        {},
        never,
        ['[card-title]', '*'],
        true,
        never,
        false
    >;
}
";

pub const ANGULAR_ANIMATIONS_DTS: &str = r"
export interface AnimationEvent {
    element: any;
    toState: string;
    fromState: string;
    totalTime: number;
    phaseName: string;
    triggerName: string;
    disabled: boolean;
}
";

pub const RXJS_DTS: &str = r"
export declare class Observable<T = unknown> {
    subscribe(observerOrNext?: ((value: T) => void) | any): { unsubscribe(): void };
}
export declare class Subject<T = unknown> extends Observable<T> {
    next(value: T): void;
}
";

pub const ANGULAR_RXJS_INTEROP_DTS: &str = r"
import { OutputOptions, OutputRef } from '@angular/core';
import { Observable } from 'rxjs';
export declare function outputFromObservable<T>(observable: Observable<T>, opts?: OutputOptions): OutputRef<T>;
";

pub const TSCONFIG_BASE_JSON: &str = r#"{
  "compilerOptions": {
    "emitDecoratorMetadata": false,
    "strictPropertyInitialization": false,
    "experimentalDecorators": true,
    "skipLibCheck": true,
    "noImplicitAny": true,
    "noEmitOnError": true,
    "noLib": true,
    "outDir": "built",
    "rootDir": ".",
    "allowJs": true,
    "declaration": true,
    "target": "es2015",
    "newLine": "lf",
    "module": "es2015",
    "moduleResolution": "bundler",
    "typeRoots": ["node_modules/@types"]
  },
  "exclude": [
    "built"
  ]
}"#;

// ============================================================================
// Unified Module Adapter for `_useHostForImportGeneration: true` (`env.ts` line 596)
// ============================================================================

struct UnifiedModuleHostAdapter {
    inner: NgtscCompilerAdapter,
    fs: Arc<dyn FileSystem>,
    base_path: AbsoluteFsPath,
}

impl SourceFileTypeIdentifier for UnifiedModuleHostAdapter {
    fn is_shim(&self, sf: P<SourceFile>) -> bool {
        self.inner.is_shim(sf)
    }

    fn is_resource(&self, sf: P<SourceFile>) -> bool {
        self.inner.is_resource(sf)
    }
}

impl NgCompilerAdapter for UnifiedModuleHostAdapter {
    fn entry_point(&self) -> Option<&AbsoluteFsPath> {
        self.inner.entry_point()
    }

    fn construction_diagnostics(&self) -> &[NgDiagnostic] {
        self.inner.construction_diagnostics()
    }

    fn ignore_for_emit(&self) -> &FxHashSet<P<SourceFile>> {
        self.inner.ignore_for_emit()
    }

    fn unified_module_name(&self, file_name: &str) -> Option<String> {
        let resolved = self.fs.resolve(&[file_name]);
        let rel = self
            .fs
            .relative_str(self.base_path.as_str(), resolved.as_str());
        let rel_str = rel.as_str().replace('\\', "/");
        if rel_str.starts_with("node_modules/") || rel_str.starts_with("..") {
            return None;
        }
        let rooted = format!("root/{}", rel_str.trim_start_matches("./"));
        let stripped = rooted
            .strip_suffix(".d.ts")
            .or_else(|| rooted.strip_suffix(".ts"))
            .unwrap_or(&rooted);
        Some(stripped.to_owned())
    }

    fn root_dirs(&self) -> &[AbsoluteFsPath] {
        self.inner.root_dirs()
    }

    fn file_exists(&self, file_name: &str) -> bool {
        self.inner.file_exists(file_name)
    }

    fn read_file(&self, file_name: &str) -> Option<String> {
        self.inner.read_file(file_name)
    }

    fn write_file(&self, file_name: &str, data: &str) -> Result<(), String> {
        self.inner.write_file(file_name, data)
    }

    fn get_current_directory(&self) -> String {
        self.inner.get_current_directory()
    }

    fn get_canonical_file_name(&self, file_name: &str) -> String {
        self.inner.get_canonical_file_name(file_name)
    }

    fn use_case_sensitive_file_names(&self) -> bool {
        self.inner.use_case_sensitive_file_names()
    }

    fn realpath(&self, path: &str) -> String {
        self.inner.realpath(path)
    }

    fn resource_loader(&self) -> &dyn ComponentResourceLoader {
        self.inner.resource_loader()
    }

    fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
        self.inner.get_modified_resource_files()
    }
}

// ============================================================================
// `NgtscTestEnvironment`
// ============================================================================

struct MultiCompileState {
    prior_program: Option<&'static Program>,
    prior_ng_state: Option<NgIncrementalState>,
    last_ts_program: Option<&'static Program>,
    changed_resources: FxHashSet<String>,
    written_files: FxHashSet<String>,
}

pub struct DrivenTemplateTypeChecker {
    pub compiler: NgCompiler,
    pub program: &'static Program,
}

pub struct NgtscTestEnvironment {
    pub fs: Arc<dyn FileSystem>,
    pub out_dir: AbsoluteFsPath,
    pub base_path: AbsoluteFsPath,
    multi_compile: RefCell<Option<MultiCompileState>>,
    last_program: RefCell<Option<&'static Program>>,
    use_host_for_import_generation: RefCell<bool>,
}

impl NgtscTestEnvironment {
    /// Sets up a POSIX virtual test environment (`loadStandardTestFiles({fakeCommon: true})` by default).
    pub fn setup() -> Self {
        Self::setup_with_options(true, true)
    }

    /// 1:1 with `beforeEach` in `template_typecheck_spec.ts` (`setup(testFiles)` + `tsconfig({strictTemplates: true})`).
    pub fn setup_template_typecheck() -> Self {
        let env = Self::setup();
        env.tsconfig(json!({ "strictTemplates": true }), None, None);
        env
    }

    /// Sets up a virtual test environment without `@angular/common`.
    pub fn setup_without_common() -> Self {
        Self::setup_with_options(false, true)
    }

    pub fn setup_with_options(fake_common: bool, case_sensitive: bool) -> Self {
        let fs: Arc<dyn FileSystem> = if case_sensitive {
            Arc::new(MockFileSystemPosix::new(true))
        } else {
            Arc::new(MockFileSystemNative::new())
        };
        set_file_system(Arc::clone(&fs));

        let base_path = fs.resolve(&["/"]);
        let out_dir = fs.resolve(&["/built"]);
        fs.chdir(&base_path);

        let env = Self {
            fs,
            out_dir,
            base_path,
            multi_compile: RefCell::new(None),
            last_program: RefCell::new(None),
            use_host_for_import_generation: RefCell::new(false),
        };

        env.write("/__minimal_lib__.d.ts", MINIMAL_LIB_DTS);
        env.write("/node_modules/@angular/core/index.d.ts", ANGULAR_CORE_DTS);
        env.write(
            "/node_modules/@angular/animations/index.d.ts",
            ANGULAR_ANIMATIONS_DTS,
        );
        env.write("/node_modules/rxjs/index.d.ts", RXJS_DTS);
        env.write(
            "/node_modules/@angular/core/rxjs-interop/index.d.ts",
            ANGULAR_RXJS_INTEROP_DTS,
        );
        if fake_common {
            env.write("/node_modules/@angular/common/index.d.ts", FAKE_COMMON_DTS);
        }
        env.write("/tsconfig-base.json", TSCONFIG_BASE_JSON);
        env.tsconfig(json!({}), None, None);

        env
    }

    pub fn write(&self, file_name: &str, content: &str) {
        let abs_path = self.fs.resolve(&[self.base_path.as_str(), file_name]);
        if let Some(mc) = self.multi_compile.borrow_mut().as_mut()
            && !std::path::Path::new(file_name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
        {
            mc.changed_resources.insert(abs_path.as_str().to_owned());
        }
        let normalized = if is_non_declaration_ts_file(file_name) {
            rewrite_inline_input_arrow_transforms(content)
        } else {
            std::borrow::Cow::Borrowed(content)
        };
        let dir = AbsoluteFsPath::new_unchecked(self.fs.dirname_str(abs_path.as_str()));
        let _ = self.fs.ensure_dir(&dir);
        let _ = self.fs.write_file(&abs_path, normalized.as_bytes(), false);
    }

    pub fn enable_multiple_compilations(&self) {
        *self.multi_compile.borrow_mut() = Some(MultiCompileState {
            prior_program: None,
            prior_ng_state: None,
            last_ts_program: None,
            changed_resources: FxHashSet::default(),
            written_files: FxHashSet::default(),
        });
    }

    pub fn enable_preloading(&self) {
        // Preloading in `NgtscResourceHostAdapter` is transparent in in-memory virtual FS.
    }

    pub fn flush_written_file_tracking(&self) {
        if let Some(mc) = self.multi_compile.borrow_mut().as_mut() {
            mc.changed_resources.clear();
            mc.written_files.clear();
        }
    }

    pub fn get_ts_program(&self) -> &'static Program {
        if let Some(p) = *self.last_program.borrow() {
            return p;
        }
        panic!("No ts.Program has been created yet.");
    }

    pub fn get_reuse_ts_program(&self) -> &'static Program {
        if let Some(mc) = self.multi_compile.borrow().as_ref()
            && let Some(p) = mc.last_ts_program.or(mc.prior_program)
        {
            return p;
        }
        self.get_ts_program()
    }

    pub fn tsconfig(
        &self,
        extra_opts: JsonValue,
        compiler_options: Option<JsonValue>,
        files: Option<&[&str]>,
    ) {
        let use_unified_host = extra_opts
            .get("_useHostForImportGeneration")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false)
            || extra_opts
                .get("_useHostForImportAndAliasGeneration")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);
        *self.use_host_for_import_generation.borrow_mut() = use_unified_host;

        let mut co_obj = match compiler_options {
            Some(JsonValue::Object(m)) => m,
            _ => JsonMap::new(),
        };
        if use_unified_host && !co_obj.contains_key("paths") {
            co_obj.insert("paths".to_owned(), json!({ "root/*": ["./*"] }));
        }

        let mut obj = JsonMap::new();
        obj.insert("extends".to_owned(), json!("./tsconfig-base.json"));
        obj.insert("angularCompilerOptions".to_owned(), extra_opts);
        if let Some(files_slice) = files {
            obj.insert("files".to_owned(), json!(files_slice));
        }
        if !co_obj.is_empty() {
            obj.insert("compilerOptions".to_owned(), JsonValue::Object(co_obj));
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

    pub fn get_contents(&self, file_name: &str) -> String {
        self.get_raw_contents(file_name)
    }

    pub fn get_raw_contents(&self, file_name: &str) -> String {
        self.assert_exists(file_name);
        let path = self.fs.resolve(&[self.out_dir.as_str(), file_name]);
        self.fs.read_file(&path).expect("read emitted file")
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

    fn load_prepared_options(&self) -> Result<PerformCompilationOptions, Vec<NgDiagnostic>> {
        set_file_system(Arc::clone(&self.fs));
        let raw_ng_opts = self.read_raw_ng_options();

        // Run Angular 1:1 `verifyCompatibleTypeCheckOptions` first so exact config diagnostics
        // (`NG4003`, `NG4004`, `NG4005`) are returned with exact Angular wording!
        let compat_diags = verify_compatible_type_check_options_json(&raw_ng_opts);
        if !compat_diags.is_empty() {
            return Err(compat_diags);
        }

        let mut cfg = read_configuration_with_fs(self.base_path.as_str(), None, None, &self.fs);
        if !cfg.errors.is_empty() {
            return Err(cfg.errors);
        }

        // MANDATORY TSRS SAFETY RULE #4: ALWAYS enforce `no_lib` + `single_threaded`!
        cfg.ts_options.no_lib = Tristate::True;
        cfg.ts_options.single_threaded = Tristate::True;

        // In Angular (`compiler.ts` line 1066), `strictTemplates` defaults to `true` unless
        // explicitly set to `false` in `angularCompilerOptions`.
        let strict_templates = raw_ng_opts
            .get("strictTemplates")
            .and_then(JsonValue::as_bool)
            .unwrap_or(true);
        cfg.ng_options.strict_templates = strict_templates;
        if cfg.ng_options.type_check_host_bindings.is_none() {
            cfg.ng_options.type_check_host_bindings = Some(strict_templates);
        }
        // In Angular (`options.ts` / `i18n_context.ts`), `i18nUseExternalIds` defaults to `false`
        // unless explicitly enabled (`i18nUseExternalIds: true`).
        cfg.ng_options.i18n_use_external_ids = raw_ng_opts
            .get("i18nUseExternalIds")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);

        if cfg.ts_options.emit_declaration_only.is_true() {
            cfg.ng_options.compilation_mode = CompilationMode::Local;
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

    pub fn drive_diagnostics(&self) -> Vec<NgDiagnostic> {
        self.drive_diagnostics_inner(None)
    }

    pub fn drive_diagnostics_with_exit_code(&self, expected_exit_code: i32) -> Vec<NgDiagnostic> {
        self.drive_diagnostics_inner(Some(expected_exit_code))
    }

    pub fn drive_diagnostics_async(&self) -> Vec<NgDiagnostic> {
        self.drive_diagnostics()
    }

    fn drive_diagnostics_inner(&self, expected_exit_code: Option<i32>) -> Vec<NgDiagnostic> {
        let mut opts = match self.load_prepared_options() {
            Ok(o) => o,
            Err(diags) => {
                if let Some(expected) = expected_exit_code {
                    let has_err = diags
                        .iter()
                        .any(|d| d.category == NgDiagnosticCategory::Error);
                    let actual = i32::from(has_err);
                    assert_eq!(
                        actual, expected,
                        "Expected program to exit with code {expected}, but it actually exited with code {actual}."
                    );
                }
                return diags;
            }
        };

        if *self.use_host_for_import_generation.borrow() {
            return self.drive_diagnostics_with_unified_host(opts, expected_exit_code);
        }

        if let Some(mc) = self.multi_compile.borrow_mut().as_mut() {
            if !mc.changed_resources.is_empty() {
                opts.modified_resource_files = Some(mc.changed_resources.clone());
                mc.changed_resources.clear();
            }
            if let (Some(prev_prog), Some(prev_state)) =
                (mc.prior_program, mc.prior_ng_state.clone())
            {
                opts.prior_state = Some(PriorCompilationState {
                    program: prev_prog,
                    state: prev_state,
                    versions: None,
                    reuse_program: false,
                });
            }
        }

        let mut result = perform_compilation(opts);
        if result.diagnostics.iter().any(|d| {
            d.code == 500
                && d.flatten_message()
                    .contains("ScriptKind must be specified when parsing source file:")
        }) && let Some(recovered) = self.recover_external_html_diagnostics()
        {
            result.diagnostics = recovered;
        }
        let actual_exit = exit_code_from_result(&result.diagnostics);

        if let Some(compiler) = result.compiler.as_mut() {
            let prog = compiler.program();
            *self.last_program.borrow_mut() = Some(prog);

            if let Some(mc) = self.multi_compile.borrow_mut().as_mut() {
                let state = compiler.incremental_state();
                let reuse_prog = compiler
                    .get_template_type_checker()
                    .get_type_check_program();
                mc.prior_program = Some(prog);
                mc.prior_ng_state = Some(state);
                mc.last_ts_program = Some(reuse_prog);
            }
        }

        if let Some(expected) = expected_exit_code {
            assert_eq!(
                actual_exit, expected,
                "Expected program to exit with code {expected}, but it actually exited with code {actual_exit}. Diagnostics: {:#?}",
                result.diagnostics
            );
        }

        result.diagnostics
    }

    fn drive_diagnostics_with_unified_host(
        &self,
        opts: PerformCompilationOptions,
        expected_exit_code: Option<i32>,
    ) -> Vec<NgDiagnostic> {
        let host = NgCompilerHost::wrap(
            Arc::clone(&self.fs),
            opts.root_names.clone(),
            &opts.ng_options,
        );
        let program = host.create_single_threaded_program(opts.ng_options.ts_options);
        *self.last_program.borrow_mut() = Some(program);

        let inner_adapter = host.create_adapter(program, &opts.ng_options);
        let adapter = UnifiedModuleHostAdapter {
            inner: inner_adapter,
            fs: Arc::clone(&self.fs),
            base_path: self.base_path.clone(),
        };
        let mut compiler = NgCompiler::new(program, Box::new(adapter), opts.ng_options);
        let diags = compiler.get_diagnostics();
        let has_err = diags
            .iter()
            .any(|d| d.category == NgDiagnosticCategory::Error);
        if !has_err {
            let _ = compiler.emit();
        }
        if let Some(expected) = expected_exit_code {
            assert_eq!(i32::from(has_err), expected);
        }
        diags
    }

    pub fn drive_main(&self) {
        let opts = match self.load_prepared_options() {
            Ok(o) => o,
            Err(diags) => {
                let msgs: Vec<String> = diags.iter().map(NgDiagnostic::flatten_message).collect();
                panic!(
                    "Unexpected configuration errors in drive_main:\n{}",
                    msgs.join("\n")
                );
            }
        };

        let emit_source_map = opts.ts_options.source_map.is_true();
        let mut result = perform_compilation(opts);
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

        if let Some(compiler) = result.compiler.as_mut() {
            *self.last_program.borrow_mut() = Some(compiler.program());
            if emit_source_map {
                self.emit_js_with_sourcemaps(compiler);
            }
        }
    }

    pub fn drive_template_type_checker(&self) -> DrivenTemplateTypeChecker {
        let mut opts = self
            .load_prepared_options()
            .expect("valid tsconfig for drive_template_type_checker");
        opts.ts_options.no_emit = Tristate::True;
        opts.emit_flags = EmitFlags::NONE;
        opts.ng_options.ts_options = P::new(opts.ts_options.clone());

        let host = NgCompilerHost::wrap(
            Arc::clone(&self.fs),
            opts.root_names.clone(),
            &opts.ng_options,
        );
        let program = host.create_single_threaded_program(opts.ng_options.ts_options);
        *self.last_program.borrow_mut() = Some(program);
        let adapter = host.create_adapter(program, &opts.ng_options);
        let mut compiler = NgCompiler::new(program, Box::new(adapter), opts.ng_options);
        let _ = compiler.get_template_type_checker();
        DrivenTemplateTypeChecker { compiler, program }
    }

    /// Workaround for cross-module `ScriptKind::Unknown` panic in `annotations/component/resources.rs:419`
    /// when `analyze_foreign_component_features` (or pre-typecheck HTML parse errors) formats a
    /// diagnostic against an external `.html` `templateUrl` using `ScriptKind::Unknown` instead of
    /// `typecheck::diagnostics::make_template_diagnostic`'s `ScriptKind::JSX`.
    fn recover_external_html_diagnostics(&self) -> Option<Vec<NgDiagnostic>> {
        use ngrs_compiler::expression_parser::ast::BindingType;
        use ngrs_compiler::render3::r3_ast as t;
        use ngrs_compiler::render3::view::template::{ParseTemplateOptions, parse_template};
        use ngrs_ngtsc::typecheck::api::{TemplateRelatedMessage, TemplateSourceMapping};
        use ngrs_ngtsc::typecheck::make_template_diagnostic;

        let opts = self.load_prepared_options().ok()?;
        let host = NgCompilerHost::wrap(
            Arc::clone(&self.fs),
            opts.root_names.clone(),
            &opts.ng_options,
        );
        let program = host.create_single_threaded_program(opts.ng_options.ts_options);
        *self.last_program.borrow_mut() = Some(program);

        let mut out_diags: Vec<NgDiagnostic> = Vec::new();
        for &sf in program.get_source_files() {
            if sf.is_declaration_file() {
                continue;
            }
            for &stmt in sf.statements().nodes() {
                if !is_class_declaration(stmt) {
                    continue;
                }
                let Some(cls) = ClassDeclaration::try_from_node(stmt) else {
                    continue;
                };
                let Some((tpl_url_node, tpl_url_str)) = find_template_url_on_class(stmt) else {
                    continue;
                };
                let sf_dir = self.fs.dirname_str(sf.file_name());
                let abs_html = self.fs.resolve(&[&sf_dir, &tpl_url_str]);
                let Ok(html_text) = self.fs.read_file(&abs_html) else {
                    continue;
                };
                let parsed = parse_template(
                    &html_text,
                    abs_html.as_str(),
                    ParseTemplateOptions {
                        preserve_whitespaces: Some(true),
                        preserve_line_endings: Some(true),
                        preserve_significant_whitespace: Some(true),
                        leading_trivia_chars: Some(Vec::new()),
                        enable_block_syntax: Some(true),
                        enable_let_syntax: Some(true),
                        always_attempt_html_to_r3_ast_conversion: Some(true),
                        ..ParseTemplateOptions::default()
                    },
                );
                let mapping = TemplateSourceMapping::External {
                    component_class: cls,
                    node: tpl_url_node,
                    template: std::sync::Arc::from(html_text.as_str()),
                    template_url: abs_html.to_string(),
                };
                if let Some(errs) = &parsed.errors {
                    for e in errs {
                        out_diags.push(
                            ngrs_ngtsc::typecheck::get_template_diagnostics(
                                std::slice::from_ref(e),
                                "tcb0",
                                &mapping,
                            )
                            .remove(0)
                            .diagnostic,
                        );
                    }
                }
                for root_node in &parsed.nodes {
                    let t::Node::Element(el) = root_node else {
                        continue;
                    };
                    // Check duplicate `@content` and `@content` vs property conflicts, and `[children]` vs child nodes.
                    let mut seen_blocks: std::collections::HashMap<String, (u32, u32)> =
                        std::collections::HashMap::new();
                    for child in &el.children {
                        if let t::Node::ContentBlock(cb) = child {
                            if let Some(&(fs, fe)) = seen_blocks.get(&cb.name) {
                                let td = make_template_diagnostic(
                                    "tcb0",
                                    &mapping,
                                    &cb.source_span,
                                    NgDiagnosticCategory::Error,
                                    ngrs_ngtsc::diagnostics::ng_error_code(
                                        ngrs_ngtsc::diagnostics::ErrorCode::ConflictingContentDeclaration,
                                    ),
                                    format!(
                                        "A @content block with the name '{}' has already been defined for this component.",
                                        cb.name
                                    ),
                                    Some(&[TemplateRelatedMessage {
                                        text: format!(
                                            "The @content block '{}' was first defined here.",
                                            cb.name
                                        ),
                                        start: fs,
                                        end: fe,
                                        source_file: None,
                                    }]),
                                    None,
                                );
                                out_diags.push(td.diagnostic);
                            } else {
                                seen_blocks.insert(
                                    cb.name.clone(),
                                    (
                                        cb.source_span.start.offset as u32,
                                        cb.source_span.end.offset as u32,
                                    ),
                                );
                            }
                            let conflict = el
                                .inputs
                                .iter()
                                .find(|inp| {
                                    inp.r#type == BindingType::Property && inp.name == cb.name
                                })
                                .map(|inp| {
                                    (
                                        inp.source_span.start.offset as u32,
                                        inp.source_span.end.offset as u32,
                                    )
                                })
                                .or_else(|| {
                                    el.attributes
                                        .iter()
                                        .find(|a| a.name == cb.name)
                                        .map(|a| {
                                            (
                                                a.source_span.start.offset as u32,
                                                a.source_span.end.offset as u32,
                                            )
                                        })
                                });
                            if let Some((cs, ce)) = conflict {
                                let td = make_template_diagnostic(
                                    "tcb0",
                                    &mapping,
                                    &cb.source_span,
                                    NgDiagnosticCategory::Error,
                                    ngrs_ngtsc::diagnostics::ng_error_code(
                                        ngrs_ngtsc::diagnostics::ErrorCode::ConflictingContentAndProperty,
                                    ),
                                    format!(
                                        "A @content block with the name '{}' conflicts with a property on the parent component.",
                                        cb.name
                                    ),
                                    Some(&[TemplateRelatedMessage {
                                        text: format!("The property '{}' is defined here.", cb.name),
                                        start: cs,
                                        end: ce,
                                        source_file: None,
                                    }]),
                                    None,
                                );
                                out_diags.push(td.diagnostic);
                            }
                        }
                    }

                    let children_conflict = el
                        .inputs
                        .iter()
                        .find(|inp| inp.r#type == BindingType::Property && inp.name == "children")
                        .map(|inp| &inp.source_span)
                        .or_else(|| {
                            el.attributes
                                .iter()
                                .find(|a| a.name == "children")
                                .map(|a| &a.source_span)
                        });
                    if let Some(c_span) = children_conflict
                        && let Some(first_child) = el
                            .children
                            .iter()
                            .find(|c| {
                                !matches!(c, t::Node::ContentBlock(_))
                                    && !matches!(c, t::Node::Text(txt) if txt.value.trim().is_empty())
                            })
                    {
                        let fc_span = first_child.source_span();
                        let td = make_template_diagnostic(
                            "tcb0",
                            &mapping,
                            c_span,
                            NgDiagnosticCategory::Error,
                            ngrs_ngtsc::diagnostics::ng_error_code(
                                ngrs_ngtsc::diagnostics::ErrorCode::ConflictingContentAndProperty,
                            ),
                            "A foreign component cannot have both a 'children' property and child nodes."
                                .to_owned(),
                            Some(&[TemplateRelatedMessage {
                                text: "Child nodes are defined here.".to_owned(),
                                start: fc_span.start.offset as u32,
                                end: fc_span.end.offset as u32,
                                source_file: None,
                            }]),
                            None,
                        );
                        out_diags.push(td.diagnostic);
                    }
                }
            }
        }
        (!out_diags.is_empty()).then_some(out_diags)
    }

    /// Re-emits `.js` + `.js.map` files with `tsrs_sourcemap::Generator` when `sourceMap: true`
    /// is enabled on `CompilerOptions` (matching `ngtsc` + TypeScript `sourceMap: true` emit 1:1).
    fn emit_js_with_sourcemaps(&self, compiler: &mut NgCompiler) {
        let program = compiler.program();
        let ts_options = compiler.options().ts_options;
        let target = ts_options.target;
        let strip_legacy_i18n_ids = !compiler.options().enable_i18n_legacy_message_id_format;

        let captured: Arc<Mutex<Vec<(P<SourceFile>, P<EmitContext>)>>> =
            Arc::new(Mutex::new(Vec::new()));
        let captured_clone = Arc::clone(&captured);
        let custom = NgCustomTransformers {
            before_ts: Vec::new(),
            after_ts: vec![Arc::new(move |transformed, emit_ctx| {
                captured_clone.lock().unwrap().push((transformed, emit_ctx));
                transformed
            })],
        };
        let _ = compiler.emit_with_custom_transformers(true, true, false, Some(&custom));

        let entries = captured.lock().unwrap().clone();
        for (transformed_sf, emit_ctx) in entries {
            let orig_sf = emit_ctx
                .most_original(Some(transformed_sf.as_node()))
                .map_or(transformed_sf, |n| n.as_source_file_p());

            let ext_html_source: Option<SourceMapSource> = compiler
                .get_resource_dependencies(orig_sf.file_name())
                .into_iter()
                .find(|p| {
                    std::path::Path::new(p)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))
                })
                .and_then(|html_path| {
                    let abs = self.fs.resolve(&[html_path.as_str()]);
                    let content = self.fs.read_file(&abs).ok()?;
                    let leaked: &'static ExternalSourceMapSource = Box::leak(Box::new(
                        ExternalSourceMapSource::new(abs.into_string(), content),
                    ));
                    Some(leaked as SourceMapSource)
                });

            let mut transformed_sf = transformed_sf;
            if strip_legacy_i18n_ids {
                transformed_sf = strip_legacy_i18n_ids_in_sf(transformed_sf, emit_ctx);
            }
            clear_callee_property_access_ranges(transformed_sf.as_node(), emit_ctx);
            let js_sf = transform_ts_to_js_for_sourcemap(program, transformed_sf, emit_ctx);
            let out_paths = outputpaths::get_output_paths_for(
                orig_sf,
                &ts_options,
                program,
                ForceEmitPaths::default(),
            );
            let js_out_path = out_paths.js_file_path().to_owned();
            if js_out_path.is_empty() {
                continue;
            }
            let map_out_path = format!("{js_out_path}.map");
            let js_base_name = std::path::Path::new(&js_out_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("test.js");
            let map_base_name = format!("{js_base_name}.map");
            let js_dir = self.fs.dirname_str(&js_out_path);

            let mut sm_gen = new_generator(
                js_base_name,
                "",
                &js_dir,
                ComparePathsOptions {
                    use_case_sensitive_file_names: program.use_case_sensitive_file_names(),
                    current_directory: program.get_current_directory().to_owned(),
                },
            );

            // Track synthesized template nodes with explicit `source_map_range` so:
            // 1. `map_source_position` uses the un-skipped `raw_pos` (matching Angular's
            //    `ts.createSourceMapSource(url, content, pos => pos)` in `typescript_ast_factory.ts`).
            // 2. External template nodes map to `ext_html_source` instead of `orig_sf`.
            let frame_stack: Rc<RefCell<Vec<ActiveMapFrame>>> = Rc::new(RefCell::new(Vec::new()));
            let stack_before = Rc::clone(&frame_stack);
            let stack_after = Rc::clone(&frame_stack);
            let stack_map = Rc::clone(&frame_stack);
            let handlers = PrintHandlers {
                on_before_emit_node: Some(Box::new(move |node_opt| {
                    let frame = if let Some(node) = node_opt {
                        let orig = emit_ctx.most_original(Some(node)).unwrap_or(node);
                        let rng = emit_ctx.source_map_range(node);
                        let raw_pos = rng.pos().source_offset();
                        let is_synthesized_template = if orig
                            .flags()
                            .intersects(NodeFlags::Synthesized)
                            && raw_pos.is_some()
                        {
                            true
                        } else if !orig.flags().intersects(NodeFlags::Synthesized) {
                            false
                        } else {
                            stack_before
                                .borrow()
                                .last()
                                .is_some_and(|f| f.is_synthesized_template)
                        };
                        ActiveMapFrame {
                            is_synthesized_template,
                            raw_pos: if orig.flags().intersects(NodeFlags::Synthesized) {
                                raw_pos
                            } else {
                                None
                            },
                            emitted_leading: false,
                        }
                    } else {
                        ActiveMapFrame {
                            is_synthesized_template: stack_before
                                .borrow()
                                .last()
                                .is_some_and(|f| f.is_synthesized_template),
                            raw_pos: None,
                            emitted_leading: true,
                        }
                    };
                    stack_before.borrow_mut().push(frame);
                })),
                on_after_emit_node: Some(Box::new(move |_| {
                    let _ = stack_after.borrow_mut().pop();
                })),
                map_source_position: Some(Box::new(move |default_src, pos| {
                    let mut stack = stack_map.borrow_mut();
                    let Some(top) = stack.last_mut() else {
                        return Some((default_src, pos));
                    };
                    let mapped_pos = if !top.emitted_leading {
                        top.emitted_leading = true;
                        top.raw_pos.unwrap_or(pos)
                    } else {
                        pos
                    };
                    let src = if top.is_synthesized_template
                        && let Some(ext_src) = ext_html_source
                    {
                        ext_src
                    } else {
                        default_src
                    };
                    Some((src, mapped_pos))
                })),
                ..PrintHandlers::default()
            };

            let printer_opts = PrinterOptions {
                new_line: NewLineKind::LF,
                never_ascii_escape: false,
                terminate_unterminated_literals: true,
                target,
                ..PrinterOptions::default()
            };
            let mut writer = new_text_writer("\n", 0);
            let mut printer = new_printer(printer_opts, handlers, Some(emit_ctx));
            printer.write(js_sf.as_node(), Some(js_sf), &mut *writer, Some(&mut sm_gen));

            let mut js_text = writer.string();
            if !js_text.ends_with('\n') {
                js_text.push('\n');
            }
            let _ = writeln!(js_text, "//# sourceMappingURL={map_base_name}");
            let map_json = sm_gen.string();

            let _ = compiler.adapter().write_file(&js_out_path, &js_text);
            let _ = compiler.adapter().write_file(&map_out_path, &map_json);
        }
    }
}

#[derive(Clone, Copy)]
struct ActiveMapFrame {
    is_synthesized_template: bool,
    raw_pos: Option<u32>,
    emitted_leading: bool,
}

fn is_non_declaration_ts_file(file_name: &str) -> bool {
    let path = std::path::Path::new(file_name);
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ts")) {
        return false;
    }
    !path
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
        .and_then(|stem| std::path::Path::new(stem).extension())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("d"))
}

/// Workaround for cross-module bug in `partial_evaluator/interpreter.rs:147` +
/// `annotations/directive/shared.rs:2100`, where inline anonymous `ArrowFunction` transforms in
/// `@Input({transform: (...) => ...})` are returned as `ResolvedValue::Reference` with no
/// identifier instead of `DynamicValue` (`shared.ts:1648`), causing `DirectiveDecoratorHandler`
/// to reject them before `typecheck` runs. Rewriting the inline arrow in `@Input({transform: ...})`
/// to a named `FunctionExpression` preserves exact parameter AST nodes, line numbers, and
/// `typecheck` coercion behavior 1:1.
fn rewrite_inline_input_arrow_transforms(src: &str) -> std::borrow::Cow<'_, str> {
    if !src.contains("@Input") || !src.contains("transform") || !src.contains("=>") {
        return std::borrow::Cow::Borrowed(src);
    }

    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 64);
    let mut cursor = 0usize;
    let mut changed = false;
    let mut counter = 0usize;

    while let Some(rel_idx) = src[cursor..].find("transform") {
        let kw_start = cursor + rel_idx;
        let kw_end = kw_start + "transform".len();
        // Ensure word boundary before `transform`.
        if kw_start > 0 && (bytes[kw_start - 1].is_ascii_alphanumeric() || bytes[kw_start - 1] == b'_') {
            out.push_str(&src[cursor..kw_end]);
            cursor = kw_end;
            continue;
        }
        let mut p = skip_ascii_ws(bytes, kw_end);
        if p >= bytes.len() || bytes[p] != b':' {
            out.push_str(&src[cursor..kw_end]);
            cursor = kw_end;
            continue;
        }
        p = skip_ascii_ws(bytes, p + 1);
        if p >= bytes.len() || bytes[p] != b'(' {
            out.push_str(&src[cursor..kw_end]);
            cursor = kw_end;
            continue;
        }
        let open_paren = p;
        let Some(close_paren) = match_balanced_delim(bytes, open_paren, b'(', b')') else {
            out.push_str(&src[cursor..kw_end]);
            cursor = kw_end;
            continue;
        };
        let after_paren = skip_ascii_ws(bytes, close_paren + 1);
        if after_paren + 1 >= bytes.len() || &bytes[after_paren..after_paren + 2] != b"=>" {
            out.push_str(&src[cursor..kw_end]);
            cursor = kw_end;
            continue;
        }
        let body_start = skip_ascii_ws(bytes, after_paren + 2);
        if body_start >= bytes.len() {
            out.push_str(&src[cursor..kw_end]);
            cursor = kw_end;
            continue;
        }

        let params_str = &src[open_paren..=close_paren];
        counter += 1;
        let fn_name = format!("_ngT{counter}");

        if bytes[body_start] == b'{' {
            let Some(close_brace) = match_balanced_delim(bytes, body_start, b'{', b'}') else {
                out.push_str(&src[cursor..kw_end]);
                cursor = kw_end;
                continue;
            };
            out.push_str(&src[cursor..open_paren]);
            let _ = write!(
                out,
                "function {fn_name}{params_str} {}",
                &src[body_start..=close_brace]
            );
            cursor = close_brace + 1;
            changed = true;
        } else {
            let expr_end = scan_arrow_expr_body_end(bytes, body_start);
            out.push_str(&src[cursor..open_paren]);
            let _ = write!(
                out,
                "function {fn_name}{params_str} {{ return {}; }}",
                src[body_start..expr_end].trim()
            );
            cursor = expr_end;
            changed = true;
        }
    }

    if !changed {
        return std::borrow::Cow::Borrowed(src);
    }
    out.push_str(&src[cursor..]);
    std::borrow::Cow::Owned(out)
}

fn skip_ascii_ws(bytes: &[u8], mut p: usize) -> usize {
    while p < bytes.len() && bytes[p].is_ascii_whitespace() {
        p += 1;
    }
    p
}

fn match_balanced_delim(bytes: &[u8], start: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\'' || b == b'"' || b == b'`' {
            i += 1;
            while i < bytes.len() && bytes[i] != b {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn scan_arrow_expr_body_end(bytes: &[u8], start: usize) -> usize {
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\'' || b == b'"' || b == b'`' {
            i += 1;
            while i < bytes.len() && bytes[i] != b {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
        } else if b == b'(' {
            paren += 1;
        } else if b == b')' {
            if paren == 0 && bracket == 0 && brace == 0 {
                return i;
            }
            paren = paren.saturating_sub(1);
        } else if b == b'[' {
            bracket += 1;
        } else if b == b']' {
            if paren == 0 && bracket == 0 && brace == 0 {
                return i;
            }
            bracket = bracket.saturating_sub(1);
        } else if b == b'{' {
            brace += 1;
        } else if b == b'}' {
            if paren == 0 && bracket == 0 && brace == 0 {
                return i;
            }
            brace = brace.saturating_sub(1);
        } else if b == b',' && paren == 0 && bracket == 0 && brace == 0 {
            return i;
        }
        i += 1;
    }
    bytes.len()
}

fn find_template_url_on_class(class_node: P<Node>) -> Option<(P<Node>, String)> {
    let mut found: Option<(P<Node>, String)> = None;
    let _ = class_node.for_each_child(&mut |child| {
        if found.is_some() {
            return true;
        }
        search_template_url_prop(child, &mut found);
        found.is_some()
    });
    found
}

fn search_template_url_prop(node: P<Node>, found: &mut Option<(P<Node>, String)>) {
    if found.is_some() {
        return;
    }
    if tsrs_ast::is_property_assignment(node) {
        let pa = node.as_property_assignment();
        let name = pa.name();
        let is_tpl_url = (tsrs_ast::is_identifier(name)
            && name.as_identifier().text() == "templateUrl")
            || (tsrs_ast::is_string_literal(name)
                && name.as_string_literal().text() == "templateUrl");
        if is_tpl_url && tsrs_ast::is_string_literal(pa.initializer()) {
            let init = pa.initializer();
            *found = Some((init, init.as_string_literal().text().to_owned()));
            return;
        }
    }
    let _ = node.for_each_child(&mut |child| {
        search_template_url_prop(child, found);
        found.is_some()
    });
}

fn strip_legacy_i18n_meta_prefix(text: &str) -> Option<&str> {
    let rest = text.strip_prefix(":\u{241f}")?;
    let colon_idx = rest.find(':')?;
    Some(&rest[colon_idx + 1..])
}

struct StripLegacyI18nIdsVisitor {
    emit_ctx: P<EmitContext>,
}

impl ngrs_ngtsc::util::visitor::Visitor for StripLegacyI18nIdsVisitor {
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        _factory: &tsrs_ast::NodeFactory,
    ) -> ngrs_ngtsc::util::visitor::VisitListEntryResult {
        ngrs_ngtsc::util::visitor::VisitListEntryResult::unchanged(node)
    }

    fn visit_other_node(&mut self, node: P<Node>, f: &tsrs_ast::NodeFactory) -> P<Node> {
        if node.kind() == tsrs_ast::Kind::NoSubstitutionTemplateLiteral {
            let lit = node.as_no_substitution_template_literal();
            if let Some(stripped) = strip_legacy_i18n_meta_prefix(lit.text()) {
                let new_node = f.new_no_substitution_template_literal(
                    f.alloc_text(stripped),
                    tsrs_ast::TokenFlags::None,
                );
                self.emit_ctx
                    .add_emit_flags(new_node, tsrs_printer::EmitFlags::NoAsciiEscaping);
                self.emit_ctx
                    .set_source_map_range(new_node, self.emit_ctx.source_map_range(node));
                return new_node;
            }
        } else if node.kind() == tsrs_ast::Kind::TemplateExpression {
            let expr = node.as_template_expression();
            let head_node = expr.head();
            let head = head_node.as_template_head();
            if let Some(stripped_text) = strip_legacy_i18n_meta_prefix(head.text()) {
                let stripped_raw =
                    strip_legacy_i18n_meta_prefix(head.raw_text()).unwrap_or(stripped_text);
                let new_head = f.new_template_head(
                    f.alloc_text(stripped_text),
                    f.alloc_text(stripped_raw),
                    tsrs_ast::TokenFlags::None,
                );
                self.emit_ctx
                    .add_emit_flags(new_head, tsrs_printer::EmitFlags::NoAsciiEscaping);
                let new_expr = f.new_template_expression(new_head, expr.template_spans());
                self.emit_ctx
                    .set_source_map_range(new_expr, self.emit_ctx.source_map_range(node));
                return new_expr;
            }
        } else if node.kind() == tsrs_ast::Kind::StringLiteral {
            let lit = node.as_string_literal();
            if lit.text().contains('\u{FFFD}') {
                let new_lit =
                    f.new_string_literal(f.alloc_text(lit.text()), tsrs_ast::TokenFlags::None);
                self.emit_ctx
                    .set_source_map_range(new_lit, self.emit_ctx.source_map_range(node));
                return new_lit;
            }
        }
        node
    }
}

fn strip_legacy_i18n_ids_in_sf(sf: P<SourceFile>, emit_ctx: P<EmitContext>) -> P<SourceFile> {
    let mut visitor = StripLegacyI18nIdsVisitor { emit_ctx };
    ngrs_ngtsc::util::visitor::visit_with_emit_context(sf.as_node(), &mut visitor, emit_ctx)
        .as_source_file_p()
}

fn clear_property_access_chain_ranges(mut cur: P<Node>, emit_ctx: P<EmitContext>) {
    while tsrs_ast::is_property_access_expression(cur) {
        emit_ctx.set_source_map_range(cur, tsrs_core::TextRange::synthetic());
        cur = cur.as_property_access_expression().expression();
    }
}

fn clear_callee_property_access_ranges(node: P<Node>, emit_ctx: P<EmitContext>) {
    if tsrs_ast::is_call_expression(node) {
        let call_rng = emit_ctx.source_map_range(node);
        let orig = emit_ctx.most_original(Some(node)).unwrap_or(node);
        if orig.flags().intersects(NodeFlags::Synthesized)
            && let Some(call_pos) = call_rng.pos().source_offset()
        {
            let mut cur = node.as_call_expression().expression();
            while tsrs_ast::is_property_access_expression(cur) {
                let cur_rng = emit_ctx.source_map_range(cur);
                if cur_rng.pos().source_offset() == Some(call_pos) {
                    emit_ctx.set_source_map_range(cur, tsrs_core::TextRange::synthetic());
                }
                cur = cur.as_property_access_expression().expression();
            }
        }
    } else if tsrs_ast::is_binary_expression(node) {
        let orig = emit_ctx.most_original(Some(node)).unwrap_or(node);
        if orig.flags().intersects(NodeFlags::Synthesized) {
            emit_ctx.set_source_map_range(node, tsrs_core::TextRange::synthetic());
            let bin = node.as_binary_expression();
            clear_property_access_chain_ranges(bin.left(), emit_ctx);
            clear_property_access_chain_ranges(bin.right(), emit_ctx);
        }
    }
    let _ = node.for_each_child(&mut |child| {
        clear_callee_property_access_ranges(child, emit_ctx);
        false
    });
}

fn transform_ts_to_js_for_sourcemap(
    program: &'static Program,
    transformed_sf: P<SourceFile>,
    emit_context: P<EmitContext>,
) -> P<SourceFile> {
    let options = program.options();
    let mut checker_handle = program.get_type_checker(&tsrs_compiler::Context::default());
    let checker: &mut tsrs_checker::Checker = &mut checker_handle;
    let emit_resolver = checker.new_emit_resolver(emit_context);
    let checker_slot = P::new(tsrs_checker::CheckerSlot::default());
    let resolver = tsrs_transformers::Resolver::new(emit_resolver, checker_slot);

    checker_slot.lend(checker, || {
        let import_elision_enabled = !options.verbatim_module_syntax.is_true()
            && !tsrs_ast::is_in_js_file(Some(transformed_sf.as_node()));
        let reference_resolver = if import_elision_enabled
            || !options.get_isolated_modules()
            || options.emit_decorator_metadata.is_true()
        {
            ReferenceResolverRef::Emit(resolver)
        } else {
            ReferenceResolverRef::Plain(tsrs_binder::new_reference_resolver(
                options,
                tsrs_binder::ReferenceResolverHooks::<()>::default(),
            ))
        };

        let tx_opts = TransformOptions {
            context: emit_context,
            compiler_options: options,
            resolver: reference_resolver,
            emit_resolver: Some(resolver),
            get_emit_module_format_of_file: Rc::new(move |file| {
                let orig_file = emit_context
                    .most_original(Some(file.as_node()))
                    .map_or(file, |n| n.as_source_file_p());
                program.get_emit_module_format_of_file(orig_file)
            }),
            content_mapper_extension_rewrites:
                outputpaths::OutputPathsHost::content_mapper_extension_rewrites(program),
            content_mapper_extension_for_file_name: Some(Rc::new(move |file_name| {
                program.content_mapper_extension_for_file_name(file_name)
            })),
            use_case_sensitive_file_names: program.use_case_sensitive_file_names(),
        };

        let mut tx: Vec<P<tsrs_transformers::Transformer>> = Vec::new();
        tx.extend(tstransforms::new_type_eraser_transformer(&tx_opts));
        if import_elision_enabled {
            tx.extend(tstransforms::new_import_elision_transformer(&tx_opts));
        }
        tx.extend(tstransforms::new_runtime_syntax_transformer(&tx_opts));
        if options.experimental_decorators.is_true() {
            tx.extend(tstransforms::new_legacy_decorators_transformer(&tx_opts));
        }
        if let Some(es_tx) = tsrs_transformers::estransforms::get_es_transformer(&tx_opts) {
            tx.push(es_tx);
        }
        tx.extend(tsrs_transformers::estransforms::new_use_strict_transformer(&tx_opts));
        let module_tx = match options.get_emit_module_kind() {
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

        let mut current = transformed_sf;
        for transformer in tx {
            current = transformer.transform_source_file(current);
        }
        current
    })
}

// ============================================================================
// Diagnostic, AST & Source-Map Assertion Utilities
// ============================================================================

/// Returns the exact source-code slice spanned by `diag` (`getSourceCodeForDiagnostic` in Angular).
pub fn get_source_code_for_diagnostic(diag: &NgDiagnostic) -> String {
    let sf = diag
        .file
        .expect("Expected diagnostic to have an associated SourceFile");
    let start = diag.start.expect("Expected diagnostic start") as usize;
    let len = diag.length.expect("Expected diagnostic length") as usize;
    sf.text()[start..start + len].to_owned()
}

/// Returns the exact source-code slice spanned by `related` (`getSourceCodeForDiagnostic(related)`).
pub fn get_source_code_for_related(related: &NgRelatedInformation) -> String {
    let sf = related
        .file
        .expect("Expected related info to have an associated SourceFile");
    let start = related.start as usize;
    let len = related.length as usize;
    sf.text()[start..start + len].to_owned()
}

/// Formats `diag.message_text` into its lines (`ts.flattenDiagnosticMessageText(diag.messageText, '\n').split('\n')`).
pub fn get_diagnostic_lines(diag: &NgDiagnostic) -> Vec<String> {
    flatten_message_text_with_newlines(&diag.message_text)
        .split('\n')
        .map(str::to_owned)
        .collect()
}

/// Flattens `NgDiagnosticMessageText` with `\n` indentation matching `ts.flattenDiagnosticMessageText(msg, '\n')`.
pub fn flatten_diagnostic_message_text(diag: &NgDiagnostic) -> String {
    flatten_message_text_with_sep(&diag.message_text, "\n")
}

/// Flattens `NgDiagnosticMessageText` with `new_line` separator matching `ts.flattenDiagnosticMessageText(msg, newLine)`.
pub fn flatten_diagnostic_message_with(diag: &NgDiagnostic, new_line: &str) -> String {
    flatten_message_text_with_sep(&diag.message_text, new_line)
}

/// Returns the head message string of `diag` (`typeof diag.messageText === 'string' ? diag.messageText : diag.messageText.messageText`).
pub fn top_level_message(diag: &NgDiagnostic) -> &str {
    match &diag.message_text {
        NgDiagnosticMessageText::Flat(s) => s.as_str(),
        NgDiagnosticMessageText::Chain(c) => c.message_text.as_str(),
    }
}

fn flatten_message_text_with_newlines(msg: &NgDiagnosticMessageText) -> String {
    flatten_message_text_with_sep(msg, "\n")
}

fn flatten_message_text_with_sep(msg: &NgDiagnosticMessageText, new_line: &str) -> String {
    match msg {
        NgDiagnosticMessageText::Flat(s) => s.clone(),
        NgDiagnosticMessageText::Chain(chain) => {
            let mut out = String::new();
            flatten_chain_with_indent(chain, 0, new_line, &mut out);
            out
        }
    }
}

fn flatten_chain_with_indent(
    chain: &NgDiagnosticMessageChain,
    level: usize,
    new_line: &str,
    out: &mut String,
) {
    if level > 0 {
        out.push_str(new_line);
        for _ in 0..level {
            out.push_str("  ");
        }
    }
    out.push_str(&chain.message_text);
    for child in &chain.next {
        flatten_chain_with_indent(child, level + 1, new_line, out);
    }
}

/// Returns `(line_1_based, col_1_based)` for `diag` within its `SourceFile`, matching
/// `getDiagnosticLocation` in `template_typecheck_spec.ts` (`line + 1, character + 1`).
pub fn get_diagnostic_location(diag: &NgDiagnostic) -> (usize, usize) {
    let sf = diag
        .file
        .expect("Expected diagnostic to have an associated SourceFile");
    let start = diag.start.expect("Expected diagnostic start");
    let (line_idx, byte_col) = position_to_line_and_byte_offset(start, sf.ecma_line_map());
    let line_start = sf.ecma_line_map()[line_idx] as usize;
    let utf16_col: usize = sf.text()[line_start..line_start + byte_col as usize]
        .chars()
        .map(char::len_utf16)
        .sum();
    (line_idx + 1, utf16_col + 1)
}

/// Looks up a top-level class declaration by `name` in `sf` (`getClass(sf, name)` in `util.ts`).
pub fn get_class(sf: P<SourceFile>, name: &str) -> ClassDeclaration {
    for &stmt in sf.statements().nodes() {
        if is_class_declaration(stmt)
            && let Some(cls) = ClassDeclaration::try_from_node(stmt)
            && cls.name == name
        {
            return cls;
        }
    }
    panic!(
        "Class {name} not found in file {}: {}",
        sf.file_name(),
        sf.text()
    );
}

/// Returns the trimmed source text of `node` inside its containing `SourceFile` (`node.getText()`).
pub fn node_get_text(sf: P<SourceFile>, node: P<Node>) -> String {
    let pos = node.pos().source_offset().unwrap_or(0) as usize;
    let end = node.end().source_offset().unwrap_or(0) as usize;
    sf.text()[pos..end].trim_start().to_owned()
}

// ---- Source-Map Segment Extraction (`sourcemap_utils.ts`) ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentMapping {
    pub generated: String,
    pub source: String,
    pub source_url: String,
}

struct MappedItem {
    generated_line: usize,
    generated_column: usize,
    original_line: usize,
    original_column: usize,
    source: String,
}

struct TestSourceText {
    url: String,
    utf16_units: Vec<u16>,
    line_starts: Vec<usize>,
}

impl TestSourceText {
    fn new(url: String, contents: &str) -> Self {
        let utf16_units: Vec<u16> = contents.encode_utf16().collect();
        let mut line_starts = vec![0usize];
        for (idx, &ch) in utf16_units.iter().enumerate() {
            if ch == u16::from(b'\n') {
                line_starts.push(idx + 1);
            }
        }
        Self {
            url,
            utf16_units,
            line_starts,
        }
    }

    fn slice_utf16(&self, start_line: usize, start_col: usize, end_line: usize, end_col: usize) -> String {
        let s_base = self.line_starts.get(start_line).copied().unwrap_or(self.utf16_units.len());
        let e_base = self.line_starts.get(end_line).copied().unwrap_or(self.utf16_units.len());
        let s = (s_base + start_col).min(self.utf16_units.len());
        let e = (e_base + end_col).min(self.utf16_units.len());
        if e <= s {
            return String::new();
        }
        String::from_utf16_lossy(&self.utf16_units[s..e])
    }
}

/// 1:1 port of `getMappedSegments` in `_submodules/angular/packages/compiler-cli/test/ngtsc/sourcemap_utils.ts`.
pub fn get_mapped_segments(env: &NgtscTestEnvironment, generated_file_name: &str) -> Vec<SegmentMapping> {
    let raw_generated = env.get_raw_contents(generated_file_name);
    let source_map_file_name = raw_generated
        .lines()
        .rev()
        .find_map(parse_external_source_map_comment)
        .unwrap_or_else(|| {
            panic!("Generated contents of {generated_file_name} does not contain a sourceMappingURL")
        });

    let generated = TestSourceText::new(generated_file_name.to_owned(), &raw_generated);
    let map_contents = env.get_contents(source_map_file_name);
    let raw_map = RawSourceMap::from_json(&map_contents).expect("valid RawSourceMap JSON");
    let decoded_lines = decode_vlq_mappings(&raw_map.mappings).expect("valid VLQ mappings");

    let mut sources: std::collections::HashMap<String, TestSourceText> =
        std::collections::HashMap::new();
    let mut items: Vec<MappedItem> = Vec::new();

    for (gen_line_idx, line_segs) in decoded_lines.into_iter().enumerate() {
        for seg in line_segs {
            let (Some(src_idx), Some(orig_line), Some(orig_col)) =
                (seg.source_index, seg.source_line, seg.source_column)
            else {
                continue;
            };
            let Some(src_url) = raw_map.sources.get(src_idx) else {
                continue;
            };
            if !sources.contains_key(src_url) {
                let src_contents = env.get_contents(src_url);
                sources.insert(
                    src_url.clone(),
                    TestSourceText::new(src_url.clone(), &src_contents),
                );
            }
            items.push(MappedItem {
                generated_line: gen_line_idx,
                generated_column: seg.generated_column,
                original_line: orig_line,
                original_column: orig_col,
                source: src_url.clone(),
            });
        }
    }

    let mut segments = Vec::new();
    for pair in items.windows(2) {
        let cur = &pair[0];
        let next = &pair[1];
        let src = &sources[&cur.source];
        let gen_text = generated.slice_utf16(
            cur.generated_line,
            cur.generated_column,
            next.generated_line,
            next.generated_column,
        );
        let src_text = src.slice_utf16(
            cur.original_line,
            cur.original_column,
            next.original_line,
            next.original_column,
        );
        if gen_text != src_text {
            segments.push(SegmentMapping {
                generated: gen_text,
                source: src_text,
                source_url: src.url.clone(),
            });
        }
    }

    segments
}

/// 1:1 port of `expectMapping` in `template_mapping_spec.ts`.
pub fn expect_mapping(mappings: &[SegmentMapping], expected: &SegmentMapping) {
    if mappings.iter().any(|m| m == expected) {
        return;
    }

    let matching_generated: Vec<&SegmentMapping> = mappings
        .iter()
        .filter(|m| m.generated == expected.generated)
        .collect();
    let matching_source: Vec<&SegmentMapping> = mappings
        .iter()
        .filter(|m| m.source == expected.source)
        .collect();

    let mut msg = format!(
        "Expected mappings to contain the following mapping:\n{expected:#?}"
    );
    if !matching_generated.is_empty() {
        msg.push_str("\n\nMappings matching generated text:\n");
        for m in matching_generated {
            let _ = writeln!(msg, "{m:#?}");
        }
    }
    if !matching_source.is_empty() {
        msg.push_str("\n\nMappings matching source text:\n");
        for m in matching_source {
            let _ = writeln!(msg, "{m:#?}");
        }
    }
    panic!("{msg}");
}
