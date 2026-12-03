// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/testing/index.ts` and `src/test_support.ts`.
#![allow(dead_code)]

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher, SelectorlessMatcher};
use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput, MappedPropertyValue};
use ngrs_compiler::render3::r3_ast;
use ngrs_compiler::render3::view::t2_api::{
    ForeignComponentMeta as T2ForeignComponentMeta, MatchSource, Target, TargetBinder,
};
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
use ngrs_compiler::render3::view::template::{ParseTemplateOptions, parse_template};
use ngrs_compiler::typecheck::api::{TemplateGuardMeta, TemplateGuardType, TypeCheckingConfig};
use ngrs_compiler::typecheck::ops::TcbGenericContextBehavior;
use ngrs_compiler::util::ParseSourceFile;
use ngrs_ngtsc::file_system::testing::{MockOsKind, init_mock_file_system};
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, LogicalFileSystem, NgtscCompilerHost, absolute_from, get_file_system,
};
use ngrs_ngtsc::imports::{
    AbsoluteModuleStrategy, LocalIdentifierStrategy, LogicalProjectStrategy, ModuleResolver,
    OwningModule, Reference, ReferenceEmitter, RelativePathStrategy,
};
use ngrs_ngtsc::incremental::NOOP_INCREMENTAL_BUILD;
use ngrs_ngtsc::metadata::{
    CompoundMetadataReader, DecoratorInputTransform, DirectiveMeta, DtsMetadataReader,
    HostDirectiveMeta, HostDirectivesResolver, InputMapping, LocalMetadataRegistry,
    MetadataRegistry, NgModuleIndexImpl, PipeMeta,
};
use ngrs_ngtsc::perf::NOOP_PERF_RECORDER;
use ngrs_ngtsc::program_driver::{
    FileUpdate, InliningMode, ProgramDriver, TsCreateProgramDriver, UpdateMode,
};
use ngrs_ngtsc::reflection::{ClassDeclaration, TypeScriptReflectionHost};
use ngrs_ngtsc::scope::{
    ComponentScope, ComponentScopeKind, ComponentScopeReader, LocalModuleScope, RemoteScope,
    ScopeData, ScopeDependency, TypeCheckScopeRegistry,
};
use ngrs_ngtsc::shims::{NgFileShimData, with_sf_extension_data_mut};
use ngrs_ngtsc::typecheck::api::{
    HostBindingsContext, OptimizeFor, TemplateContext, TemplateDiagnostic, TemplateSourceMapping,
    TemplateTypeChecker, TypeCheckBlockMetadata, TypeCheckConfig, TypeCheckContext,
};
use ngrs_ngtsc::typecheck::{
    DomSchemaCheckerImpl, OutOfBandDiagnosticRecorderImpl, TemplateSourceManager,
    TemplateTypeCheckerImpl, TypeCheckFile, TypeCheckShimGenerator,
    compute_line_starts_map, get_line_and_character_from_position,
};
use tsrs_ast::{Node, SourceFile, is_function_declaration};
use tsrs_compiler::Program;
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    tspath::ComparePathsOptions,
};
use tsrs_tsoptions::new_parsed_command_line;

pub const TYPESCRIPT_LIB_DTS: &str = r#"
type Partial<T> = { [P in keyof T]?: T[P]; };
type Required<T> = { [P in keyof T]-?: T[P]; };
type Readonly<T> = { readonly [P in keyof T]: T[P]; };
type Pick<T, K extends keyof T> = { [P in K]: T[P]; };
type Record<K extends keyof any, T> = { [P in K]: T; };
type Exclude<T, U> = T extends U ? never : T;
type Extract<T, U> = T extends U ? T : never;
type Omit<T, K extends keyof any> = Pick<T, Exclude<keyof T, K>>;
type NonNullable<T> = T extends null | undefined ? never : T;
type ReturnType<T extends (...args: any) => any> = T extends (...args: any) => infer R ? R : any;

declare interface Object {
    constructor: Function;
    toString(): string;
    valueOf(): Object;
}
declare interface Boolean {
    valueOf(): boolean;
}
declare interface Number {
    toFixed(fractionDigits?: number): string;
    valueOf(): number;
}
declare interface IArguments {}
declare interface RegExp {}
declare interface Symbol {}
declare interface SymbolConstructor {
    readonly iterator: unique symbol;
}
declare var Symbol: SymbolConstructor;

declare interface Function {
    apply(this: Function, thisArg: any, argArray?: any): any;
    call(this: Function, thisArg: any, ...argArray: any[]): any;
    bind(this: Function, thisArg: any, ...argArray: any[]): any;
    prototype: any;
    readonly length: number;
    readonly name: string;
}
declare interface CallableFunction extends Function {}
declare interface NewableFunction extends Function {}

declare interface PromiseLike<T> {
    then<TResult1 = T, TResult2 = never>(
        onfulfilled?: ((value: T) => TResult1 | PromiseLike<TResult1>) | undefined | null,
        onrejected?: ((reason: any) => TResult2 | PromiseLike<TResult2>) | undefined | null
    ): PromiseLike<TResult1 | TResult2>;
}
declare interface Promise<T> {
    then<TResult1 = T, TResult2 = never>(
        onfulfilled?: ((value: T) => TResult1 | PromiseLike<TResult1>) | undefined | null,
        onrejected?: ((reason: any) => TResult2 | PromiseLike<TResult2>) | undefined | null
    ): Promise<TResult1 | TResult2>;
}

declare interface IteratorYieldResult<TYield> {
    done?: false;
    value: TYield;
}
declare interface IteratorReturnResult<TReturn> {
    done: true;
    value: TReturn;
}
type IteratorResult<T, TReturn = any> = IteratorYieldResult<T> | IteratorReturnResult<TReturn>;
declare interface Iterator<T, TReturn = any, TNext = undefined> {
    next(...args: [] | [TNext]): IteratorResult<T, TReturn>;
}
declare interface Iterable<T> {
    [Symbol.iterator](): Iterator<T>;
}
declare interface IterableIterator<T> extends Iterator<T> {
    [Symbol.iterator](): IterableIterator<T>;
}

declare interface Array<T> {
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
declare interface ConcatArray<T> {
    readonly length: number;
    readonly [n: number]: T;
}
declare interface ReadonlyArray<T> {
    readonly [n: number]: T;
    readonly length: number;
    slice(start?: number, end?: number): T[];
    map<U>(callbackfn: (value: T, index: number, array: readonly T[]) => U, thisArg?: any): U[];
    [Symbol.iterator](): IterableIterator<T>;
}
declare interface String {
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

declare interface EventTarget {
    addEventListener(type: string, listener: any, options?: any): void;
}
declare interface Event {
    readonly target: EventTarget | null;
    preventDefault(): void;
    stopPropagation(): void;
}
declare interface UIEvent extends Event {}
declare interface MouseEvent extends UIEvent {
    readonly x: number;
    readonly y: number;
    readonly clientX: number;
    readonly clientY: number;
}
declare interface FocusEvent extends UIEvent {}
declare interface KeyboardEvent extends UIEvent {
    readonly key: string;
}
declare interface InputEvent extends UIEvent {
    readonly data: string | null;
}
declare interface SubmitEvent extends Event {}
declare interface CustomEvent<T = any> extends Event {
    readonly detail: T;
}

declare interface GlobalEventHandlersEventMap {
    "click": MouseEvent;
    "dblclick": MouseEvent;
    "mousedown": MouseEvent;
    "mouseup": MouseEvent;
    "mousemove": MouseEvent;
    "focus": FocusEvent;
    "blur": FocusEvent;
    "keydown": KeyboardEvent;
    "keyup": KeyboardEvent;
    "input": Event;
    "change": Event;
    "submit": SubmitEvent;
}
declare interface HTMLElementEventMap extends GlobalEventHandlersEventMap {}

declare interface Node {
    readonly textContent: string | null;
}
declare interface Element extends Node {
    readonly id: string;
    readonly className: string;
    getAttribute(qualifiedName: string): string | null;
}
declare interface HTMLElement extends Element, EventTarget {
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
declare interface HTMLDivElement extends HTMLElement {
    align: string;
}
declare interface HTMLSpanElement extends HTMLElement {}
declare interface HTMLParagraphElement extends HTMLElement {}
declare interface HTMLAnchorElement extends HTMLElement {
    href: string;
    target: string;
}
declare interface HTMLButtonElement extends HTMLElement {
    disabled: boolean;
    type: string;
    value: string;
}
declare interface HTMLInputElement extends HTMLElement {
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
declare interface HTMLTextAreaElement extends HTMLElement {
    value: string;
    disabled: boolean;
    rows: number;
    cols: number;
}
declare interface HTMLSelectElement extends HTMLElement {
    value: string;
    disabled: boolean;
    selectedIndex: number;
}
declare interface HTMLOptionElement extends HTMLElement {
    value: string;
    selected: boolean;
}
declare interface HTMLFormElement extends HTMLElement {
    name: string;
    action: string;
    method: string;
}
declare interface HTMLImageElement extends HTMLElement {
    src: string;
    alt: string;
    width: number;
    height: number;
}
declare interface HTMLQuoteElement extends HTMLElement {
    cite: string;
}
declare interface HTMLTemplateElement extends HTMLElement {}
declare interface HTMLTableElement extends HTMLElement {}
declare interface HTMLTableRowElement extends HTMLElement {}
declare interface HTMLTableCellElement extends HTMLElement {
    colSpan: number;
    rowSpan: number;
}
declare interface HTMLLIElement extends HTMLElement {
    value: number;
}
declare interface HTMLUListElement extends HTMLElement {}
declare interface HTMLOListElement extends HTMLElement {}
declare interface HTMLLabelElement extends HTMLElement {
    htmlFor: string;
}

declare interface HTMLElementTagNameMap {
    "blockquote": HTMLQuoteElement;
    "div": HTMLDivElement;
    "img": HTMLImageElement;
}
declare interface Document {
    createElement<K extends keyof HTMLElementTagNameMap>(tagName: K): HTMLElementTagNameMap[K];
    createElement(tagName: string): HTMLElement;
}
declare const document: Document;
declare const $any: (val: any) => any;
declare const console: { log(...args: any[]): void; };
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

export interface InputOptions<T, TransformT> {
    alias?: string;
    transform?: (v: TransformT) => T;
}
export interface InputOptionsWithoutTransform<T> {
    alias?: string;
    transform?: undefined;
}
export interface InputOptionsWithTransform<T, TransformT> {
    alias?: string;
    transform: (v: TransformT) => T;
}
export interface ModelOptions {
    alias?: string;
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
    emit(value?: T): void;
    subscribe(next?: (value: T) => any, error?: (error: any) => any, complete?: () => any): any;
}

export declare class TemplateRef<C = any> {
    readonly elementRef: ElementRef;
    createEmbeddedView(context: C): any;
}
export declare class ElementRef<T = any> {
    nativeElement: T;
    constructor(nativeElement: T);
}

export type NgIterable<T = any> = Array<T> | Iterable<T>;
export interface TrackByFunction<T> {
    (index: number, item: T): any;
}

export type ɵUnwrapDirectiveSignalInputs<Dir, Fields extends keyof Dir> = {
    [P in Fields]: Dir[P] extends { [ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]: infer WriteT } ? WriteT : never;
};
export declare function ɵunwrapWritableSignal<T>(value: T | { [ɵWRITABLE_SIGNAL]: T }): T;
export declare function ɵassertType<T>(value: unknown): asserts value is T;

export declare function signal<T>(initialValue: T, options?: any): WritableSignal<T>;
export declare function computed<T>(computation: () => T, options?: any): Signal<T>;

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

export declare function Component(meta?: any): any;
export declare function Directive(meta?: any): any;
export declare function Pipe(meta?: any): any;
export declare function NgModule(meta?: any): any;
export declare function Injectable(meta?: any): any;
export declare function Input(aliasOrOptions?: any): any;
export declare function Output(alias?: string): any;
export declare function ViewChild(selector: any, opts?: any): any;
export declare function ContentChild(selector: any, opts?: any): any;
export declare function forwardRef(forwardRefFn: () => any): any;

export interface PipeTransform {
    transform(value: any, ...args: any[]): any;
}
export interface SchemaMetadata {
    name: string;
}
export declare const CUSTOM_ELEMENTS_SCHEMA: SchemaMetadata;
export declare const NO_ERRORS_SCHEMA: SchemaMetadata;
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

pub const ANGULAR_FORMS_SIGNALS_DTS: &str = r"
import { InputSignal, ModelSignal, Signal, WritableSignal } from '@angular/core';

export declare const ɵNgFieldDirective: unique symbol;

export interface FieldState<TValue> {
    readonly value: WritableSignal<TValue>;
    readonly touched: Signal<boolean>;
    readonly dirty: Signal<boolean>;
    readonly disabled: Signal<boolean>;
    readonly readonly: Signal<boolean>;
    readonly hidden: Signal<boolean>;
    readonly invalid: Signal<boolean>;
    readonly valid: Signal<boolean>;
    readonly required: Signal<boolean>;
}

export type FieldTree<TModel> = (() => FieldState<TModel>);

export interface FormUiControl {
    readonly errors?: InputSignal<readonly any[]>;
    readonly dirty?: InputSignal<boolean>;
    readonly disabled?: InputSignal<boolean>;
    readonly disabledReasons?: InputSignal<readonly any[]>;
    readonly hidden?: InputSignal<boolean>;
    readonly invalid?: InputSignal<boolean>;
    readonly pending?: InputSignal<boolean>;
    readonly readonly?: InputSignal<boolean>;
    readonly touched?: ModelSignal<boolean> | InputSignal<boolean>;
    readonly name?: InputSignal<string>;
    readonly required?: InputSignal<boolean>;
    readonly min?: InputSignal<number | undefined>;
    readonly minLength?: InputSignal<number | undefined>;
    readonly max?: InputSignal<number | undefined>;
    readonly maxLength?: InputSignal<number | undefined>;
    readonly pattern?: InputSignal<readonly RegExp[]>;
}

export interface FormValueControl<TValue> extends FormUiControl {
    readonly value: ModelSignal<TValue>;
    readonly checked?: undefined;
}

export interface FormCheckboxControl extends FormUiControl {
    readonly checked: ModelSignal<boolean>;
    readonly value?: undefined;
}

export declare class FormField<T> {
    readonly field: InputSignal<FieldTree<T>>;
    readonly [ɵNgFieldDirective]: [
        T extends string ? FormValueControl<string>
        : T extends number | null ? FormValueControl<number | null>
        : T extends number ? FormValueControl<number>
        : T extends boolean ? FormCheckboxControl | FormValueControl<boolean>
        : FormValueControl<T>
    ];
}
";

pub fn all_enabled_config() -> TypeCheckingConfig {
    TypeCheckingConfig {
        apply_template_context_guards: true,
        check_type_of_input_bindings: true,
        honor_access_modifiers_for_input_bindings: true,
        strict_null_input_bindings: true,
        check_type_of_attributes: true,
        check_type_of_dom_bindings: false,
        check_type_of_output_events: true,
        check_type_of_animation_events: true,
        check_type_of_dom_events: true,
        check_unclaimed_event_names: false,
        check_type_of_dom_references: true,
        check_type_of_non_dom_references: true,
        check_type_of_pipes: true,
        check_template_bodies: true,
        check_control_flow_bodies: true,
        always_check_schema_in_template_bodies: true,
        control_flow_preventing_content_projection:
            ngrs_compiler::typecheck::api::TcbDiagnosticBehavior::Warning,
        unused_standalone_imports: ngrs_compiler::typecheck::api::TcbDiagnosticBehavior::Warning,
        strict_safe_navigation_types: true,
        use_context_generic_type: true,
        strict_literal_types: true,
        enable_template_type_checker: false,
        use_inline_type_constructors: true,
        allow_signals_in_two_way_bindings: true,
        allow_dom_event_assertion: true,
        check_unknown_elements: true,
        check_type_of_ng_template_bindings: true,
    }
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum TestInputSpec {
    Simple(String),
    Full {
        class_property_name: String,
        binding_property_name: String,
        required: bool,
        is_signal: bool,
        transform: Option<DecoratorInputTransform>,
    },
}

#[derive(Debug, Clone)]
pub struct TestHostDirective {
    pub directive: TestDirective,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TestDirective {
    pub name: String,
    pub selector: Option<String>,
    pub file: Option<AbsoluteFsPath>,
    pub best_guess_owning_module: Option<OwningModule>,
    pub code: Option<String>,
    pub inputs: IndexMap<String, TestInputSpec>,
    pub outputs: IndexMap<String, String>,
    pub export_as: Option<Vec<String>>,
    pub ng_template_guards: Vec<TemplateGuardMeta>,
    pub has_ng_template_context_guard: bool,
    pub coerced_input_fields: Vec<String>,
    pub restricted_input_fields: Vec<String>,
    pub string_literal_input_fields: Vec<String>,
    pub undeclared_input_fields: Vec<String>,
    pub public_methods: Vec<String>,
    pub queries: Vec<String>,
    pub is_component: bool,
    pub is_standalone: bool,
    pub is_structural: bool,
    pub is_generic: bool,
    pub has_ng_field_directive: bool,
    pub preserve_whitespaces: bool,
    pub ng_content_selectors: Option<Vec<String>>,
    pub host_directives: Option<Vec<TestHostDirective>>,
    pub is_explicitly_deferred: bool,
}

impl TestDirective {
    pub fn new(name: impl Into<String>, selector: Option<&str>) -> Self {
        Self {
            name: name.into(),
            selector: selector.map(str::to_owned),
            file: None,
            best_guess_owning_module: None,
            code: None,
            inputs: IndexMap::new(),
            outputs: IndexMap::new(),
            export_as: None,
            ng_template_guards: Vec::new(),
            has_ng_template_context_guard: false,
            coerced_input_fields: Vec::new(),
            restricted_input_fields: Vec::new(),
            string_literal_input_fields: Vec::new(),
            undeclared_input_fields: Vec::new(),
            public_methods: Vec::new(),
            queries: Vec::new(),
            is_component: false,
            is_standalone: false,
            is_structural: false,
            is_generic: false,
            has_ng_field_directive: false,
            preserve_whitespaces: false,
            ng_content_selectors: None,
            host_directives: None,
            is_explicitly_deferred: false,
        }
    }

    pub fn in_file(mut self, file: AbsoluteFsPath) -> Self {
        self.file = Some(file);
        self
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    pub fn with_input(mut self, field: &str, binding: &str) -> Self {
        self.inputs
            .insert(field.to_owned(), TestInputSpec::Simple(binding.to_owned()));
        self
    }

    pub fn with_full_input(
        mut self,
        field: &str,
        binding: &str,
        is_signal: bool,
        required: bool,
        transform: Option<DecoratorInputTransform>,
    ) -> Self {
        self.inputs.insert(
            field.to_owned(),
            TestInputSpec::Full {
                class_property_name: field.to_owned(),
                binding_property_name: binding.to_owned(),
                required,
                is_signal,
                transform,
            },
        );
        self
    }

    pub fn with_output(mut self, field: &str, binding: &str) -> Self {
        self.outputs.insert(field.to_owned(), binding.to_owned());
        self
    }

    pub fn generic(mut self, is_generic: bool) -> Self {
        self.is_generic = is_generic;
        self
    }

    pub fn standalone(mut self, is_standalone: bool) -> Self {
        self.is_standalone = is_standalone;
        self
    }

    pub fn component(mut self, is_component: bool) -> Self {
        self.is_component = is_component;
        self
    }

    pub fn export_as(mut self, names: Vec<&str>) -> Self {
        self.export_as = Some(names.into_iter().map(str::to_owned).collect());
        self
    }
}

#[derive(Debug, Clone)]
pub struct TestPipe {
    pub name: String,
    pub pipe_name: String,
    pub file: Option<AbsoluteFsPath>,
    pub code: Option<String>,
    pub is_generic: bool,
    pub is_standalone: bool,
    pub is_explicitly_deferred: bool,
}

impl TestPipe {
    pub fn new(name: impl Into<String>, pipe_name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            pipe_name: pipe_name.into(),
            file: None,
            code: None,
            is_generic: false,
            is_standalone: false,
            is_explicitly_deferred: false,
        }
    }

    pub fn in_file(mut self, file: AbsoluteFsPath) -> Self {
        self.file = Some(file);
        self
    }
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum TestDeclaration {
    Directive(TestDirective),
    Pipe(TestPipe),
}

#[derive(Debug, Clone)]
pub struct TypeCheckingTarget {
    pub file_name: AbsoluteFsPath,
    pub source: Option<String>,
    pub templates: IndexMap<String, String>,
    pub declarations: Vec<TestDeclaration>,
    pub foreign_components: Vec<String>,
    pub schemas: Vec<SchemaMetadata>,
    pub host_bindings: IndexMap<String, HostBindingsSpec>,
    pub source_mapping_overrides: IndexMap<String, SourceMappingKind>,
}

#[derive(Debug, Clone)]
pub enum SourceMappingKind {
    External,
    Direct { start_offset_in_source: usize },
    Indirect,
}

#[derive(Debug, Clone)]
pub struct HostBindingsSpec {
    pub properties: Vec<(String, String)>,
    pub listeners: Vec<(String, String)>,
    pub attributes: Vec<(String, String)>,
}

impl TypeCheckingTarget {
    pub fn new(file_name: AbsoluteFsPath) -> Self {
        Self {
            file_name,
            source: None,
            templates: IndexMap::new(),
            declarations: Vec::new(),
            foreign_components: Vec::new(),
            schemas: Vec::new(),
            host_bindings: IndexMap::new(),
            source_mapping_overrides: IndexMap::new(),
        }
    }

    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    pub fn with_template(mut self, class_name: &str, template: impl Into<String>) -> Self {
        self.templates
            .insert(class_name.to_owned(), template.into());
        self
    }

    pub fn with_declarations(mut self, declarations: Vec<TestDeclaration>) -> Self {
        self.declarations = declarations;
        self
    }

    pub fn with_schemas(mut self, schemas: Vec<SchemaMetadata>) -> Self {
        self.schemas = schemas;
        self
    }
}

pub fn ng_if_declaration() -> TestDeclaration {
    let mut dir = TestDirective::new("NgIf", Some("[ngIf]"))
        .in_file(absolute_from("/ngif.d.ts"))
        .with_input("ngIf", "ngIf")
        .with_input("ngIfThen", "ngIfThen")
        .with_input("ngIfElse", "ngIfElse")
        .generic(true);
    dir.has_ng_template_context_guard = true;
    dir.ng_template_guards.push(TemplateGuardMeta {
        input_name: "ngIf".to_owned(),
        r#type: TemplateGuardType::Binding,
    });
    TestDeclaration::Directive(dir)
}

pub fn ng_if_dts() -> TypeCheckingTarget {
    TypeCheckingTarget::new(absolute_from("/ngif.d.ts")).with_source(
        r"
import {TemplateRef} from '@angular/core';
export declare class NgIf<T = unknown> {
    ngIf: T;
    ngIfThen: TemplateRef<NgIfContext<T>> | null;
    ngIfElse: TemplateRef<NgIfContext<T>> | null;
    static ngTemplateContextGuard<T>(dir: NgIf<T>, ctx: any): ctx is NgIfContext<Exclude<T, false|0|''|null|undefined>>;
    static ngTemplateGuard_ngIf: 'binding';
}
export declare class NgIfContext<T = unknown> {
    $implicit: T;
    ngIf: T;
}
",
    )
}

pub fn ng_for_declaration() -> TestDeclaration {
    let mut dir = TestDirective::new("NgForOf", Some("[ngForOf]"))
        .in_file(absolute_from("/ngfor.d.ts"))
        .with_input("ngForOf", "ngForOf")
        .with_input("ngForTrackBy", "ngForTrackBy")
        .with_input("ngForTemplate", "ngForTemplate")
        .generic(true);
    dir.has_ng_template_context_guard = true;
    TestDeclaration::Directive(dir)
}

pub fn ng_for_type_check_target() -> TypeCheckingTarget {
    TypeCheckingTarget::new(absolute_from("/ngfor.d.ts")).with_source(
        r"
export declare class NgForOf<T> {
    ngForOf: T[];
    ngForTrackBy: TrackByFunction<T>;
    static ngTemplateContextGuard<T>(dir: NgForOf<T>, ctx: any): ctx is NgForOfContext<T>;
}

export interface TrackByFunction<T> {
    (index: number, item: T): any;
}

export declare class NgForOfContext<T> {
    $implicit: T;
    index: number;
    count: number;
    readonly odd: boolean;
    readonly even: boolean;
    readonly first: boolean;
    readonly last: boolean;
}
",
    )
}

pub fn init_fs() {
    let _ = init_mock_file_system(MockOsKind::Unix, None);
}

pub fn get_class(sf: P<SourceFile>, name: &str) -> ClassDeclaration {
    for &stmt in sf.statements().nodes() {
        if let Some(cls) = ClassDeclaration::try_from_node(stmt)
            && cls.name == name
        {
            return cls;
        }
    }
    panic!(
        "Class {name} not found in file: {}: {}",
        sf.file_name(),
        sf.text()
    );
}

pub fn get_function(sf: P<SourceFile>, name: &str) -> P<Node> {
    for &stmt in sf.statements().nodes() {
        if is_function_declaration(stmt)
            && stmt.name().is_some_and(|n| n.text() == name)
        {
            return stmt;
        }
    }
    panic!("Function {name} not found in file: {}", sf.file_name());
}

fn parse_input_output_mapping_array(values: &[String]) -> IndexMap<String, String> {
    let mut results = IndexMap::new();
    for value in values {
        let mut parts = value.splitn(2, ':').map(str::trim);
        let field = parts.next().unwrap_or("");
        let property = parts.next().filter(|s| !s.is_empty()).unwrap_or(field);
        results.insert(field.to_owned(), property.to_owned());
    }
    results
}

fn build_directive_meta<F>(decl: &TestDirective, resolve_decl: &F) -> DirectiveMeta
where
    F: Fn(Option<&AbsoluteFsPath>, &str) -> ClassDeclaration,
{
    let cls = resolve_decl(decl.file.as_ref(), &decl.name);
    let r = if let Some(owning) = &decl.best_guess_owning_module {
        Reference::with_owning_module(cls, Some(owning.clone()))
    } else {
        Reference::new(cls)
    };
    let mut meta = DirectiveMeta::new(r);
    meta.name.clone_from(&decl.name);
    meta.selector.clone_from(&decl.selector);
    meta.export_as.clone_from(&decl.export_as);
    meta.has_ng_template_context_guard = decl.has_ng_template_context_guard;
    meta.ng_template_guards.clone_from(&decl.ng_template_guards);
    meta.is_component = decl.is_component;
    meta.is_standalone = decl.is_standalone;
    meta.is_structural = decl.is_structural;
    meta.is_generic = decl.is_generic;
    meta.preserve_whitespaces = decl.preserve_whitespaces;
    meta.ng_content_selectors.clone_from(&decl.ng_content_selectors);
    meta.queries.clone_from(&decl.queries);
    meta.coerced_input_fields = decl.coerced_input_fields.iter().cloned().collect::<IndexSet<_>>();
    meta.restricted_input_fields = decl
        .restricted_input_fields
        .iter()
        .cloned()
        .collect::<IndexSet<_>>();
    meta.string_literal_input_fields = decl
        .string_literal_input_fields
        .iter()
        .cloned()
        .collect::<IndexSet<_>>();
    meta.undeclared_input_fields = decl
        .undeclared_input_fields
        .iter()
        .cloned()
        .collect::<IndexSet<_>>();
    meta.public_methods = decl.public_methods.iter().cloned().collect::<IndexSet<_>>();
    meta.match_source = MatchSource::Selector;
    meta.is_explicitly_deferred = decl.is_explicitly_deferred;

    if !decl.inputs.is_empty() {
        let mut input_map: IndexMap<String, MappedPropertyValue<InputMapping>> = IndexMap::new();
        for (field, spec) in &decl.inputs {
            let mapping = match spec {
                TestInputSpec::Simple(binding) => InputMapping {
                    class_property_name: field.clone(),
                    binding_property_name: binding.clone(),
                    required: false,
                    is_signal: false,
                    transform: None,
                },
                TestInputSpec::Full {
                    class_property_name,
                    binding_property_name,
                    required,
                    is_signal,
                    transform,
                } => InputMapping {
                    class_property_name: class_property_name.clone(),
                    binding_property_name: binding_property_name.clone(),
                    required: *required,
                    is_signal: *is_signal,
                    transform: transform.clone(),
                },
            };
            input_map.insert(field.clone(), MappedPropertyValue::Entry(mapping));
        }
        meta.inputs = ClassPropertyMapping::from_mapped_object(input_map);
    }

    if !decl.outputs.is_empty() {
        let mut output_map: IndexMap<String, MappedPropertyValue<InputOrOutput>> = IndexMap::new();
        for (field, binding) in &decl.outputs {
            output_map.insert(
                field.clone(),
                MappedPropertyValue::Entry(InputOrOutput::new(field.clone(), binding.clone(), false)),
            );
        }
        meta.outputs = ClassPropertyMapping::from_mapped_object(output_map);
    }

    if let Some(host_decls) = &decl.host_directives {
        let mut hds = Vec::new();
        for hd in host_decls {
            let hd_cls = resolve_decl(hd.directive.file.as_ref(), &hd.directive.name);
            let inputs_map = parse_input_output_mapping_array(&hd.inputs);
            let outputs_map = parse_input_output_mapping_array(&hd.outputs);
            hds.push(HostDirectiveMeta::for_reference(
                Reference::new(hd_cls),
                false,
                Some(inputs_map),
                Some(outputs_map),
            ));
        }
        meta.host_directives = Some(hds);
    }

    meta
}

fn prepare_declarations<F>(
    declarations: &[TestDeclaration],
    resolve_decl: F,
    local_meta: &Rc<LocalMetadataRegistry>,
    foreign_component_names: &[String],
) -> (
    SelectorMatcher<Vec<DirectiveMeta>>,
    IndexMap<String, PipeMeta>,
    SelectorlessMatcher<T2ForeignComponentMeta>,
)
where
    F: Fn(Option<&AbsoluteFsPath>, &str) -> ClassDeclaration,
{
    fn register_directive<F>(
        decl: &TestDirective,
        resolve_decl: &F,
        local_meta: &Rc<LocalMetadataRegistry>,
        directives: &mut Vec<DirectiveMeta>,
    ) where
        F: Fn(Option<&AbsoluteFsPath>, &str) -> ClassDeclaration,
    {
        let meta = build_directive_meta(decl, resolve_decl);
        local_meta.register_directive_metadata(meta.clone());
        directives.push(meta);
        if let Some(hds) = &decl.host_directives {
            for hd in hds {
                register_directive(&hd.directive, resolve_decl, local_meta, directives);
            }
        }
    }

    let mut pipes = IndexMap::new();
    let mut directives = Vec::new();

    for decl in declarations {
        match decl {
            TestDeclaration::Directive(dir_decl) => {
                register_directive(dir_decl, &resolve_decl, local_meta, &mut directives);
            }
            TestDeclaration::Pipe(pipe_decl) => {
                let cls = resolve_decl(pipe_decl.file.as_ref(), &pipe_decl.name);
                let mut pipe_meta =
                    PipeMeta::new(Reference::new(cls), Some(pipe_decl.pipe_name.clone()));
                pipe_meta.is_standalone = pipe_decl.is_standalone;
                pipe_meta.is_explicitly_deferred = pipe_decl.is_explicitly_deferred;
                local_meta.register_pipe_metadata(pipe_meta.clone());
                pipes.insert(pipe_decl.pipe_name.clone(), pipe_meta);
            }
        }
    }

    let host_resolver = HostDirectivesResolver::new(Rc::clone(local_meta));
    let mut matcher: SelectorMatcher<Vec<DirectiveMeta>> = SelectorMatcher::new();
    for meta in &directives {
        let sel = meta.selector.as_deref().unwrap_or("");
        if let Ok(parsed) = CssSelector::parse(sel)
            && !parsed.is_empty()
        {
            let mut matches = host_resolver.resolve(meta);
            matches.push(meta.clone());
            matcher.add_selectables(&parsed, matches);
        }
    }

    let mut foreign_registry: HashMap<String, Vec<T2ForeignComponentMeta>> = HashMap::new();
    for name in foreign_component_names {
        foreign_registry.insert(
            name.clone(),
            vec![T2ForeignComponentMeta { name: name.clone() }],
        );
    }
    let foreign_matcher = SelectorlessMatcher::new(foreign_registry);

    (matcher, pipes, foreign_matcher)
}

#[derive(Default)]
pub struct TcbOptions {
    pub emit_spans: bool,
}

fn strip_comments_and_collapse_ws(rendered: &str, emit_spans: bool) -> String {
    let without_comments = if emit_spans {
        rendered.to_owned()
    } else {
        // Matches JS `rendered.replace(/\s+\/\*[\s\S]*?\*\//g, '')`
        let bytes = rendered.as_bytes();
        let mut out = String::with_capacity(rendered.len());
        let mut i = 0;
        while i < bytes.len() {
            let ws_start = i;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i > ws_start && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                if i + 1 < bytes.len() {
                    i += 2;
                }
                continue;
            }
            if i > ws_start {
                out.push_str(&rendered[ws_start..i]);
                continue;
            }
            let ch = rendered[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        out
    };

    // Matches JS `.replace(/\s+/g, ' ')`
    let mut collapsed = String::with_capacity(without_comments.len());
    let mut in_ws = false;
    for ch in without_comments.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                collapsed.push(' ');
                in_ws = true;
            }
        } else {
            in_ws = false;
            collapsed.push(ch);
        }
    }
    collapsed
}

pub fn tcb(
    template: &str,
    declarations: &[TestDeclaration],
    config: Option<TypeCheckingConfig>,
    options: Option<TcbOptions>,
    template_parser_options: Option<ParseTemplateOptions>,
    foreign_components: &[String],
) -> String {
    init_fs();
    let mut code_lines = vec![
        "declare const ɵNgFieldDirective: unique symbol;".to_owned(),
        "export class Test<T extends string> {}".to_owned(),
    ];

    fn add_code_lines(decls: &[TestDeclaration], code_lines: &mut Vec<String>) {
        for decl in decls {
            match decl {
                TestDeclaration::Directive(d) => {
                    if let Some(hds) = &d.host_directives {
                        let hd_decls: Vec<TestDeclaration> = hds
                            .iter()
                            .map(|h| TestDeclaration::Directive(h.directive.clone()))
                            .collect();
                        add_code_lines(&hd_decls, code_lines);
                    }
                    if let Some(code) = &d.code {
                        code_lines.push(code.clone());
                    } else {
                        let field_member = if d.has_ng_field_directive {
                            "[ɵNgFieldDirective]: any;"
                        } else {
                            ""
                        };
                        code_lines.push(format!(
                            "export class {}<T extends string> {{ {field_member} }}",
                            d.name
                        ));
                    }
                }
                TestDeclaration::Pipe(p) => {
                    if let Some(code) = &p.code {
                        code_lines.push(code.clone());
                    } else {
                        let generic = if p.is_generic {
                            "<T extends string>"
                        } else {
                            ""
                        };
                        code_lines.push(format!("export class {}{generic} {{ }}", p.name));
                    }
                }
            }
        }
    }
    add_code_lines(declarations, &mut code_lines);

    let fs = get_file_system();
    let root_file_path = absolute_from("/synthetic.ts");
    fs.write_file_str(&root_file_path, &code_lines.join("\n"))
        .expect("write /synthetic.ts");

    let ts_opts = CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict_null_checks: Tristate::True,
        no_implicit_any: Tristate::True,
        skip_lib_check: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };
    let host = NgtscCompilerHost::new(Arc::clone(&fs), ts_opts.clone());
    let cmd = P::new(new_parsed_command_line(
        P::new(ts_opts),
        vec![root_file_path.as_str().to_owned()],
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);
    let sf = program
        .get_source_file(root_file_path.as_str())
        .expect("/synthetic.ts SourceFile");
    let clazz = get_class(sf, "Test");

    let parse_opts = template_parser_options.unwrap_or(ParseTemplateOptions {
        enable_block_syntax: Some(true),
        enable_let_syntax: Some(true),
        ..ParseTemplateOptions::default()
    });
    let parsed = parse_template(template, "synthetic.html", parse_opts);
    if let Some(errors) = &parsed.errors
        && !errors.is_empty()
    {
        let joined: Vec<String> = errors.iter().map(ToString::to_string).collect();
        panic!("Template parse errors:\n{}", joined.join("\n"));
    }

    let local_meta = Rc::new(LocalMetadataRegistry::new());
    let (matcher, pipes, foreign_matcher) = prepare_declarations(
        declarations,
        |_, name| get_class(sf, name),
        &local_meta,
        foreign_components,
    );
    let binder = R3TargetBinder::new(Some(&matcher), Some(&foreign_matcher));
    let bound_target = Arc::new(binder.bind(Target {
        template: Some(parsed.nodes.into()),
        host: None,
    }));

    let meta = TypeCheckBlockMetadata {
        id: "tcb".into(),
        bound_target,
        pipes: Some(Arc::new(pipes)),
        schemas: Vec::new(),
        is_standalone: false,
        preserve_whitespaces: false,
    };

    let full_config = config.unwrap_or_else(|| {
        let mut c = all_enabled_config();
        c.honor_access_modifiers_for_input_bindings = false;
        c.check_type_of_dom_bindings = false;
        c
    });
    let opts = options.unwrap_or_default();
    let file_name = absolute_from("/type-check-file.ts");
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let ref_emitter = ReferenceEmitter::new(vec![
        Box::new(LocalIdentifierStrategy),
        Box::new(RelativePathStrategy::new(
            TypeScriptReflectionHost::from_program(program),
        )),
    ]);

    let mut env = TypeCheckFile::new(
        file_name,
        full_config,
        &ref_emitter,
        host.use_case_sensitive_file_names(),
    );
    let src_mgr = Rc::new(TemplateSourceManager::new());
    let mut dom_checker = DomSchemaCheckerImpl::new(Rc::clone(&src_mgr) as _);
    let mut oob_recorder = OutOfBandDiagnosticRecorderImpl::new(src_mgr);

    env.add_type_check_block(
        &Reference::new(clazz),
        &meta,
        &mut dom_checker,
        &mut oob_recorder,
        TcbGenericContextBehavior::UseEmitter,
        &reflection_host,
    );

    let rendered = env.render();
    strip_comments_and_collapse_ws(&rendered, opts.emit_spans)
}

#[derive(Clone)]
pub struct SharedProgramDriver(pub Arc<Mutex<TsCreateProgramDriver>>);

impl ProgramDriver for SharedProgramDriver {
    fn inlining_mode(&self) -> InliningMode {
        self.0.lock().unwrap().inlining_mode()
    }

    fn get_program(&self) -> &'static Program {
        self.0.lock().unwrap().get_program()
    }

    fn update_files(&mut self, contents: IndexMap<AbsoluteFsPath, FileUpdate>, update_mode: UpdateMode) {
        self.0.lock().unwrap().update_files(contents, update_mode);
    }
}

#[derive(Default)]
pub struct SetupOverrides {
    pub config: Option<TypeCheckingConfig>,
    pub options: Option<CompilerOptions>,
    pub inlining: Option<bool>,
    pub inlining_mode: Option<InliningMode>,
    pub parse_options: Option<ParseTemplateOptions>,
    pub reference_emitter: Option<&'static ReferenceEmitter<'static>>,
    pub load_forms: bool,
}

#[derive(Clone)]
struct FakeScopeReader {
    scope_map: IndexMap<ClassDeclaration, ScopeData>,
}

impl ComponentScopeReader for FakeScopeReader {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        let sf = tsrs_ast::get_source_file_of_node(clazz.node)?;
        let mod_name = format!("{}Module", clazz.name);
        let ng_module = sf
            .statements()
            .nodes()
            .iter()
            .copied()
            .filter_map(ClassDeclaration::try_from_node)
            .find(|c| c.name == mod_name)?;

        let scope = self.scope_map.get(clazz).cloned().unwrap_or_default();
        Some(ComponentScope::NgModule(std::sync::Arc::new(LocalModuleScope {
            kind: ComponentScopeKind::NgModule,
            ng_module,
            compilation: scope.clone(),
            reexports: Some(Vec::new()),
            schemas: Vec::new(),
            exported: scope,
        })))
    }

    fn get_remote_scope(&self, _clazz: &ClassDeclaration) -> Option<RemoteScope> {
        None
    }
}

pub struct SetupResult {
    pub program: &'static Program,
    pub template_type_checker: Box<dyn TemplateTypeChecker>,
    pub program_strategy: Arc<Mutex<TsCreateProgramDriver>>,
}

pub fn setup(targets: Vec<TypeCheckingTarget>, overrides: SetupOverrides) -> SetupResult {
    let fs = get_file_system();
    fs.ensure_dir(&fs.resolve(&["/node_modules/@angular/core/rxjs-interop"]))
        .expect("ensure @angular/core/rxjs-interop dir");
    fs.ensure_dir(&fs.resolve(&["/node_modules/@angular/animations"]))
        .expect("ensure @angular/animations dir");
    fs.ensure_dir(&fs.resolve(&["/node_modules/rxjs"]))
        .expect("ensure rxjs dir");

    fs.write_file_str(&fs.resolve(&["/lib.d.ts"]), TYPESCRIPT_LIB_DTS)
        .expect("write /lib.d.ts");
    fs.write_file_str(
        &fs.resolve(&["/node_modules/@angular/core/index.d.ts"]),
        ANGULAR_CORE_DTS,
    )
    .expect("write @angular/core/index.d.ts");
    fs.write_file_str(
        &fs.resolve(&["/node_modules/@angular/animations/index.d.ts"]),
        ANGULAR_ANIMATIONS_DTS,
    )
    .expect("write @angular/animations/index.d.ts");
    fs.write_file_str(&fs.resolve(&["/node_modules/rxjs/index.d.ts"]), RXJS_DTS)
        .expect("write rxjs/index.d.ts");
    fs.write_file_str(
        &fs.resolve(&["/node_modules/@angular/core/rxjs-interop/index.d.ts"]),
        ANGULAR_RXJS_INTEROP_DTS,
    )
    .expect("write rxjs-interop/index.d.ts");

    let mut root_files = vec![
        "/lib.d.ts".to_owned(),
        "/node_modules/@angular/core/index.d.ts".to_owned(),
        "/node_modules/@angular/animations/index.d.ts".to_owned(),
        "/node_modules/rxjs/index.d.ts".to_owned(),
        "/node_modules/@angular/core/rxjs-interop/index.d.ts".to_owned(),
    ];

    if overrides.load_forms {
        fs.ensure_dir(&fs.resolve(&["/node_modules/@angular/forms/signals"]))
            .expect("ensure @angular/forms/signals dir");
        fs.write_file_str(
            &fs.resolve(&["/node_modules/@angular/forms/signals/index.d.ts"]),
            ANGULAR_FORMS_SIGNALS_DTS,
        )
        .expect("write @angular/forms/signals/index.d.ts");
        root_files.push("/node_modules/@angular/forms/signals/index.d.ts".to_owned());
    }

    let mut shims: IndexMap<AbsoluteFsPath, AbsoluteFsPath> = IndexMap::new();
    for target in &targets {
        let contents = if let Some(src) = &target.source {
            src.clone()
        } else {
            let mut generated =
                String::from("// generated from templates\n\nexport const MODULE = true;\n\n");
            for class_name in target.templates.keys() {
                use std::fmt::Write as _;
                let _ = writeln!(generated, "export class {class_name} {{}}");
            }
            generated
        };
        let _ = fs.ensure_dir(&target.file_name.dirname());
        fs.write_file_str(&target.file_name, &contents)
            .expect("write target source");
        root_files.push(target.file_name.as_str().to_owned());

        if !target.file_name.as_str().ends_with(".d.ts") {
            let shim_name = TypeCheckShimGenerator::shim_for(&target.file_name);
            fs.write_file_str(&shim_name, "export const MODULE = true;")
                .expect("write shim placeholder");
            root_files.push(shim_name.as_str().to_owned());
            shims.insert(target.file_name.clone(), shim_name);
        }
    }

    // MANDATORY TSRS SAFETY RULE: ALWAYS enforce `no_lib: Tristate::True` and `single_threaded: Tristate::True`!
    let mut ts_opts = overrides.options.unwrap_or_else(|| CompilerOptions {
        strict_null_checks: Tristate::True,
        no_implicit_any: Tristate::True,
        skip_lib_check: Tristate::True,
        ..CompilerOptions::default()
    });
    if ts_opts.target == ScriptTarget::default() {
        ts_opts.target = ScriptTarget::ES2022;
    }
    if ts_opts.module == ModuleKind::default() {
        ts_opts.module = ModuleKind::ES_NEXT;
    }
    if ts_opts.module_resolution == ModuleResolutionKind::default() {
        ts_opts.module_resolution = ModuleResolutionKind::BUNDLER;
    }
    ts_opts.experimental_decorators = Tristate::True;
    if ts_opts.skip_lib_check == Tristate::Unknown {
        ts_opts.skip_lib_check = Tristate::True;
    }
    if ts_opts.strict_null_checks == Tristate::Unknown && ts_opts.strict != Tristate::True {
        ts_opts.strict_null_checks = Tristate::True;
    }
    if ts_opts.no_implicit_any == Tristate::Unknown && ts_opts.strict != Tristate::True {
        ts_opts.no_implicit_any = Tristate::True;
    }
    ts_opts.no_lib = Tristate::True;
    ts_opts.single_threaded = Tristate::True;

    let host = NgtscCompilerHost::new(Arc::clone(&fs), ts_opts.clone());
    let cmd = P::new(new_parsed_command_line(
        P::new(ts_opts),
        root_files,
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);

    let local_meta = Rc::new(LocalMetadataRegistry::new());
    let mut scope_map: IndexMap<ClassDeclaration, ScopeData> = IndexMap::new();

    for target in &targets {
        let sf = program
            .get_source_file(target.file_name.as_str())
            .expect("target source file");

        if let Some(shim_file_name) = shims.get(&target.file_name)
            && let Some(shim_sf) = program.get_source_file(shim_file_name.as_str())
        {
            with_sf_extension_data_mut(shim_sf, |ext| {
                ext.file_shim = Some(NgFileShimData::new(target.file_name.clone(), "ngtypecheck"));
            });
        }

        let mut scope = ScopeData::default();
        for decl in &target.declarations {
            match decl {
                TestDeclaration::Directive(dir_decl) => {
                    fn register_scope_dir<F>(
                        dir_decl: &TestDirective,
                        resolve_fn: &F,
                        local_meta: &Rc<LocalMetadataRegistry>,
                        scope: &mut ScopeData,
                        is_root: bool,
                    ) where
                        F: Fn(Option<&AbsoluteFsPath>, &str) -> ClassDeclaration,
                    {
                        let meta = build_directive_meta(dir_decl, resolve_fn);
                        local_meta.register_directive_metadata(meta.clone());
                        if is_root {
                            scope.dependencies.push(ScopeDependency::Directive(std::sync::Arc::new(meta)));
                        }
                        if let Some(hds) = &dir_decl.host_directives {
                            for hd in hds {
                                register_scope_dir(&hd.directive, resolve_fn, local_meta, scope, false);
                            }
                        }
                    }
                    let resolve_fn = |file: Option<&AbsoluteFsPath>, name: &str| {
                        let dsf = file.map_or(sf, |f| {
                            program
                                .get_source_file(f.as_str())
                                .unwrap_or_else(|| panic!("Unable to locate {f}"))
                        });
                        get_class(dsf, name)
                    };
                    register_scope_dir(dir_decl, &resolve_fn, &local_meta, &mut scope, true);
                }
                TestDeclaration::Pipe(pipe_decl) => {
                    let dsf = pipe_decl.file.as_ref().map_or(sf, |f| {
                        program
                            .get_source_file(f.as_str())
                            .unwrap_or_else(|| panic!("Unable to locate {f}"))
                    });
                    let cls = get_class(dsf, &pipe_decl.name);
                    let mut pmeta =
                        PipeMeta::new(Reference::new(cls), Some(pipe_decl.pipe_name.clone()));
                    pmeta.is_standalone = pipe_decl.is_standalone;
                    pmeta.is_explicitly_deferred = pipe_decl.is_explicitly_deferred;
                    local_meta.register_pipe_metadata(pmeta.clone());
                    scope.dependencies.push(ScopeDependency::Pipe(std::sync::Arc::new(pmeta)));
                }
            }
        }

        for class_name in target.templates.keys() {
            let cls = get_class(sf, class_name);
            scope_map.insert(cls, scope.clone());
        }
    }

    let reflector: &'static TypeScriptReflectionHost<'static> =
        Box::leak(Box::new(TypeScriptReflectionHost::from_program(program)));
    let root_dirs = if !host.options().root_dir.is_empty() {
        vec![fs.resolve(&[host.options().root_dir.as_str()])]
    } else {
        vec![fs.resolve(&["/"])]
    };
    let logical_fs: &'static LogicalFileSystem =
        Box::leak(Box::new(LogicalFileSystem::new(root_dirs, &host)));
    let module_resolver = ModuleResolver::from_program(program);

    let ref_emitter: &'static ReferenceEmitter<'static> =
        overrides.reference_emitter.unwrap_or_else(|| {
            Box::leak(Box::new(ReferenceEmitter::new(vec![
                Box::new(LocalIdentifierStrategy),
                Box::new(AbsoluteModuleStrategy::new(
                    program,
                    module_resolver,
                    TypeScriptReflectionHost::from_program(program),
                )),
                Box::new(LogicalProjectStrategy::new(reflector, logical_fs)),
            ])))
        });

    let mut base_config = overrides.config.unwrap_or_else(all_enabled_config);
    if let Some(inlining) = overrides.inlining {
        base_config.use_inline_type_constructors = inlining;
    }
    let tc_config = TypeCheckConfig::from(base_config);

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let compound_reader: &'static CompoundMetadataReader<'static> = Box::leak(Box::new(
        CompoundMetadataReader::new(vec![Box::new(Rc::clone(&local_meta)), Box::new(dts_reader)]),
    ));
    let host_resolver = HostDirectivesResolver::new(compound_reader);
    let fake_scope_reader = FakeScopeReader { scope_map };
    let type_check_scope_registry: &'static TypeCheckScopeRegistry<_, _, _> = Box::leak(Box::new(
        TypeCheckScopeRegistry::new(fake_scope_reader.clone(), compound_reader, host_resolver),
    ));

    let parse_options_override = overrides.parse_options;
    let targets_for_adapter = targets;
    let local_meta_for_adapter = Rc::clone(&local_meta);
    let check_adapter = move |sf: P<SourceFile>, ctx: &mut dyn TypeCheckContext| {
        for target in &targets_for_adapter {
            let Some(target_sf) = program.get_source_file(target.file_name.as_str()) else {
                continue;
            };
            if target_sf != sf
                || (target.templates.is_empty() && target.host_bindings.is_empty())
            {
                continue;
            }

            let (matcher, pipes, foreign_matcher) = prepare_declarations(
                &target.declarations,
                |file, name| {
                    let decl_sf = file.map_or(sf, |f| {
                        program
                            .get_source_file(f.as_str())
                            .unwrap_or_else(|| panic!("Unable to locate {f} for {name}"))
                    });
                    get_class(decl_sf, name)
                },
                &local_meta_for_adapter,
                &target.foreign_components,
            );

            for (class_name, template) in &target.templates {
                let class_decl = get_class(sf, class_name);
                let template_url = format!("{class_name}.html");
                let parse_opts = parse_options_override.clone().unwrap_or(ParseTemplateOptions {
                    enable_block_syntax: Some(true),
                    enable_let_syntax: Some(true),
                    ..ParseTemplateOptions::default()
                });
                let parsed = parse_template(template, &template_url, parse_opts);
                if let Some(errors) = &parsed.errors
                    && !errors.is_empty()
                {
                    let joined: Vec<String> = errors.iter().map(ToString::to_string).collect();
                    panic!("Template parse errors:\n{}", joined.join("\n"));
                }

                let binder = R3TargetBinder::new(Some(&matcher), Some(&foreign_matcher));
                let class_ref = Reference::new(class_decl.clone());

                let source_mapping = match target.source_mapping_overrides.get(class_name) {
                    Some(SourceMappingKind::Direct {
                        start_offset_in_source: _,
                    }) => TemplateSourceMapping::Direct {
                        node: class_decl.name_node,
                    },
                    Some(SourceMappingKind::Indirect) => TemplateSourceMapping::Indirect {
                        component_class: class_decl.clone(),
                        node: class_decl.name_node,
                        template: Arc::from(template.as_str()),
                    },
                    None | Some(SourceMappingKind::External) => TemplateSourceMapping::External {
                        component_class: class_decl.clone(),
                        node: class_decl.name_node,
                        template: Arc::from(template.as_str()),
                        template_url: template_url.clone(),
                    },
                };

                let template_context = TemplateContext {
                    nodes: parsed.nodes.into(),
                    pipes: Arc::new(pipes.clone()),
                    source_mapping,
                    file: Arc::new(ParseSourceFile::new(template, &template_url)),
                    parse_errors: parsed.errors,
                    preserve_whitespaces: false,
                };

                let host_ctx: Option<HostBindingsContext> = None;
                ctx.add_directive(
                    class_ref,
                    &binder,
                    target.schemas.clone(),
                    Some(template_context),
                    host_ctx,
                    false,
                );
            }
        }
    };

    let mut raw_driver =
        TsCreateProgramDriver::from_ngtsc_host(program, &host, vec!["ngtypecheck".to_owned()]);
    if let Some(mode) = overrides.inlining_mode {
        raw_driver.set_inlining_mode(mode);
    } else if let Some(inlining) = overrides.inlining {
        raw_driver.set_inlining_mode(if inlining {
            InliningMode::InlineOps
        } else {
            InliningMode::Error
        });
    }
    let shared_driver = Arc::new(Mutex::new(raw_driver));
    let ng_module_index = NgModuleIndexImpl::new(compound_reader, Rc::clone(&local_meta));

    let checker = TemplateTypeCheckerImpl::with_type_check_config(
        program,
        SharedProgramDriver(Arc::clone(&shared_driver)),
        check_adapter,
        &tc_config,
        ref_emitter,
        reflector,
        host.use_case_sensitive_file_names(),
        &NOOP_INCREMENTAL_BUILD,
        compound_reader,
        Rc::clone(&local_meta),
        ng_module_index,
        fake_scope_reader,
        type_check_scope_registry,
        &NOOP_PERF_RECORDER,
    );

    SetupResult {
        program,
        template_type_checker: Box::new(checker),
        program_strategy: shared_driver,
    }
}

pub fn format_diagnostic(diag: &TemplateDiagnostic) -> String {
    let text = diag.diagnostic.flatten_message();
    let file_name: String = diag
        .diagnostic
        .file_name
        .clone()
        .or_else(|| diag.diagnostic.file.map(|f| f.file_name().to_owned()))
        .expect("diagnostic file name");
    let start = diag.diagnostic.start.expect("diagnostic start") as usize;
    let file_text = diag
        .diagnostic
        .file
        .map_or("", |f| f.text());
    let line_starts = compute_line_starts_map(file_text);
    let lc = get_line_and_character_from_position(&line_starts, start);
    format!("{file_name}({}, {}): {text}", lc.line + 1, lc.character + 1)
}

pub fn diagnose(
    template: &str,
    source: &str,
    declarations: Option<Vec<TestDeclaration>>,
    additional_sources: Vec<(AbsoluteFsPath, String)>,
    config: Option<TypeCheckingConfig>,
    options: Option<CompilerOptions>,
) -> Vec<String> {
    diagnose_with_overrides(
        template,
        source,
        declarations,
        additional_sources,
        SetupOverrides {
            config,
            options,
            ..SetupOverrides::default()
        },
        Vec::new(),
    )
}

pub fn diagnose_with_overrides(
    template: &str,
    source: &str,
    declarations: Option<Vec<TestDeclaration>>,
    additional_sources: Vec<(AbsoluteFsPath, String)>,
    overrides: SetupOverrides,
    schemas: Vec<SchemaMetadata>,
) -> Vec<String> {
    init_fs();
    let sf_path = absolute_from("/main.ts");
    let mut main_target = TypeCheckingTarget::new(sf_path.clone())
        .with_template("TestComponent", template)
        .with_source(source)
        .with_schemas(schemas);
    if let Some(decls) = declarations {
        main_target = main_target.with_declarations(decls);
    }

    let mut targets = vec![main_target];
    for (file_name, contents) in additional_sources {
        targets.push(TypeCheckingTarget::new(file_name).with_source(contents));
    }

    let mut res = setup(targets, overrides);
    let sf = res
        .program
        .get_source_file(sf_path.as_str())
        .expect("/main.ts SourceFile");
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);

    diags.iter().map(format_diagnostic).collect()
}

pub fn template_ast_nodes(
    checker: &mut dyn TemplateTypeChecker,
    component: &ClassDeclaration,
) -> Vec<r3_ast::Node> {
    checker
        .get_template(component, OptimizeFor::WholeProgram)
        .expect("expected template AST nodes")
        .to_vec()
}

pub fn create_ng_compiler_for_file(
    file_content: &str,
) -> (ngrs_ngtsc::core::NgCompiler, P<SourceFile>) {
    let ts_options = P::new(CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict_null_checks: Tristate::True,
        no_implicit_any: Tristate::True,
        skip_lib_check: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    });
    let mut options = ngrs_ngtsc::core::NgCompilerOptions::with_ts_options(ts_options);
    options.strict_templates = true;
    let (compiler, _fs) = ngrs_ngtsc::core::NgCompiler::from_files_in_memory(
        &[
            ("/lib.d.ts", TYPESCRIPT_LIB_DTS),
            ("/node_modules/@angular/core/index.d.ts", ANGULAR_CORE_DTS),
            ("/main.ts", file_content),
        ],
        options,
    );
    let sf = compiler
        .program()
        .get_source_file("/main.ts")
        .expect("/main.ts SourceFile");
    (compiler, sf)
}
