// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/testing/index.ts` for extended checks.
#![allow(dead_code)]

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher, SelectorlessMatcher};
use ngrs_compiler::property_mapping::{ClassPropertyMapping, MappedPropertyValue};
use ngrs_compiler::render3::view::t2_api::{
    ForeignComponentMeta as T2ForeignComponentMeta, MatchSource,
};
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
use ngrs_compiler::render3::view::template::{ParseTemplateOptions, parse_template};
use ngrs_compiler::util::ParseSourceFile;
use ngrs_ngtsc::core::{NgCompiler, NgCompilerOptions};
use ngrs_ngtsc::file_system::testing::{MockOsKind, init_mock_file_system};
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, LogicalFileSystem, NgtscCompilerHost, get_file_system,
};
use ngrs_ngtsc::imports::{
    AbsoluteModuleStrategy, LocalIdentifierStrategy, LogicalProjectStrategy, ModuleResolver,
    Reference, ReferenceEmitter,
};
use ngrs_ngtsc::incremental::NOOP_INCREMENTAL_BUILD;
use ngrs_ngtsc::metadata::{
    CompoundMetadataReader, DirectiveMeta, DtsMetadataReader, HostDirectivesResolver, InputMapping,
    LocalMetadataRegistry, MetadataRegistry, NgModuleIndexImpl,
};
use ngrs_ngtsc::perf::NOOP_PERF_RECORDER;
use ngrs_ngtsc::program_driver::TsCreateProgramDriver;
use ngrs_ngtsc::reflection::{ClassDeclaration, TypeScriptReflectionHost};
use ngrs_ngtsc::scope::{
    ComponentScope, ComponentScopeKind, ComponentScopeReader, LocalModuleScope, RemoteScope,
    ScopeData, ScopeDependency, TypeCheckScopeRegistry,
};
use ngrs_ngtsc::shims::{NgFileShimData, with_sf_extension_data_mut};
use ngrs_ngtsc::typecheck::api::{
    TemplateContext, TemplateDiagnostic, TemplateSourceMapping, TemplateTypeChecker,
    TypeCheckConfig, TypeCheckContext,
};
use ngrs_ngtsc::typecheck::{TemplateTypeCheckerImpl, TypeCheckShimGenerator};
use tsrs_ast::SourceFile;
use tsrs_compiler::Program;
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    tspath::ComparePathsOptions,
};
use tsrs_tsoptions::new_parsed_command_line;

pub const TYPESCRIPT_LIB_DTS: &str = r#"
type Partial<T> = { [P in keyof T]?: T[P]; };
type Pick<T, K extends keyof T> = { [P in K]: T[P]; };
type NonNullable<T> = T extends null | undefined ? never : T;
type Exclude<T, U> = T extends U ? never : T;

declare interface Object {}
declare interface Boolean {}
declare interface Number {}
declare interface IArguments {}
declare interface RegExp {}
declare interface Symbol {}
declare interface SymbolConstructor {
    readonly iterator: unique symbol;
}
declare var Symbol: SymbolConstructor;

declare interface Function {
    readonly name: string;
    readonly length: number;
    prototype: any;
    call(...args: any[]): any;
}
declare interface CallableFunction extends Function {}
declare interface NewableFunction extends Function {}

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
    [index: number]: T;
    readonly length: number;
    [Symbol.iterator](): IterableIterator<T>;
}
declare interface ReadonlyArray<T> {
    readonly [index: number]: T;
    readonly length: number;
    [Symbol.iterator](): IterableIterator<T>;
}
declare interface String {
    readonly length: number;
}

declare interface Event {
    preventDefault(): void;
    target: any;
}
declare interface MouseEvent extends Event {
    readonly x: number;
    readonly y: number;
}
declare interface HTMLElementEventMap {
    "click": MouseEvent;
}
declare interface HTMLElement {
    addEventListener<K extends keyof HTMLElementEventMap>(type: K, listener: (this: HTMLElement, ev: HTMLElementEventMap[K]) => any): void;
    addEventListener(type: string, listener: (evt: Event) => void): void;
}
declare interface HTMLDivElement extends HTMLElement {}
declare interface HTMLButtonElement extends HTMLElement {
    disabled: boolean;
}
declare interface HTMLSpanElement extends HTMLElement {}
declare interface HTMLInputElement extends HTMLElement {
    value: string;
    checked: boolean;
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
declare interface HTMLElementTagNameMap {
    "blockquote": HTMLQuoteElement;
    "button": HTMLButtonElement;
    "div": HTMLDivElement;
    "img": HTMLImageElement;
    "input": HTMLInputElement;
    "span": HTMLSpanElement;
}
declare interface Document {
    createElement<K extends keyof HTMLElementTagNameMap>(tagName: K): HTMLElementTagNameMap[K];
    createElement(tagName: string): HTMLElement;
}
declare const document: Document;
"#;

pub const ANGULAR_CORE_DTS: &str = r"
export declare const ɵSIGNAL: unique symbol;
export declare const ɵINPUT_SIGNAL_BRAND_WRITE_TYPE: unique symbol;

export interface Signal<T = any> {
    (): T;
    [ɵSIGNAL]: T;
}
export interface WritableSignal<T = any> extends Signal<T> {
    set(value: T): void;
    update(updateFn: (value: T) => T): void;
    asReadonly(): Signal<T>;
}
export interface InputSignalWithTransform<T, TransformT> extends Signal<T> {
    [ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]: TransformT;
}
export type InputSignal<T = any> = InputSignalWithTransform<T, T>;
export interface ModelSignal<T = any> extends WritableSignal<T> {
    [ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]: T;
}
export interface OutputEmitterRef<T = any> {
    subscribe(callback: (value: T) => void): { unsubscribe(): void };
    emit(value: T): void;
}
export declare class EventEmitter<T = any> {
    emit(value?: T): void;
    subscribe(next?: (value: T) => any): any;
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
    required<T = any>(opts?: any): InputSignal<T>;
};
export declare const model: {
    <T>(): ModelSignal<T | undefined>;
    <T>(initialValue: T, opts?: any): ModelSignal<T>;
    required<T = any>(opts?: any): ModelSignal<T>;
};
export declare function output<T = void>(opts?: any): OutputEmitterRef<T>;
export declare function Component(meta?: any): any;
export declare function Directive(meta?: any): any;
export declare function Pipe(meta?: any): any;
export declare function NgModule(meta?: any): any;
export declare function Injectable(meta?: any): any;
export declare function Input(aliasOrOptions?: any): any;
export declare function Output(alias?: string): any;
export interface PipeTransform {
    transform(value: any, ...args: any[]): any;
}
";

pub const ANGULAR_ANIMATIONS_DTS: &str = r"
export declare class AnimationEvent {
    element: any;
}
";

#[derive(Debug, Clone)]
pub enum TestInputSpec {
    Simple(String),
    Signal {
        class_property_name: String,
        binding_property_name: String,
        required: bool,
    },
}

#[derive(Debug, Clone)]
pub struct TestDirective {
    pub name: String,
    pub selector: Option<String>,
    pub file: Option<AbsoluteFsPath>,
    pub inputs: IndexMap<String, TestInputSpec>,
    pub is_standalone: bool,
    pub is_component: bool,
}

impl TestDirective {
    pub fn new(name: impl Into<String>, selector: Option<&str>) -> Self {
        Self {
            name: name.into(),
            selector: selector.map(str::to_owned),
            file: None,
            inputs: IndexMap::new(),
            is_standalone: false,
            is_component: false,
        }
    }

    pub fn standalone(mut self, is_standalone: bool) -> Self {
        self.is_standalone = is_standalone;
        self
    }

    pub fn in_file(mut self, file: AbsoluteFsPath) -> Self {
        self.file = Some(file);
        self
    }

    pub fn with_input(mut self, field: &str, binding: &str) -> Self {
        self.inputs.insert(
            field.to_owned(),
            TestInputSpec::Simple(binding.to_owned()),
        );
        self
    }

    pub fn with_signal_input(
        mut self,
        field: &str,
        binding: &str,
        required: bool,
    ) -> Self {
        self.inputs.insert(
            field.to_owned(),
            TestInputSpec::Signal {
                class_property_name: field.to_owned(),
                binding_property_name: binding.to_owned(),
                required,
            },
        );
        self
    }
}

#[derive(Debug, Clone)]
pub enum TestDeclaration {
    Directive(TestDirective),
}

#[derive(Debug, Clone)]
pub struct TypeCheckingTarget {
    pub file_name: AbsoluteFsPath,
    pub source: Option<String>,
    pub templates: IndexMap<String, String>,
    pub declarations: Vec<TestDeclaration>,
    pub foreign_components: Vec<String>,
}

impl TypeCheckingTarget {
    pub fn new(file_name: AbsoluteFsPath) -> Self {
        Self {
            file_name,
            source: None,
            templates: IndexMap::new(),
            declarations: Vec::new(),
            foreign_components: Vec::new(),
        }
    }

    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    pub fn with_template(mut self, class_name: &str, template: impl Into<String>) -> Self {
        self.templates.insert(class_name.to_owned(), template.into());
        self
    }

    pub fn with_declarations(mut self, declarations: Vec<TestDeclaration>) -> Self {
        self.declarations = declarations;
        self
    }

    pub fn with_foreign_components(mut self, names: Vec<&str>) -> Self {
        self.foreign_components = names.into_iter().map(str::to_owned).collect();
        self
    }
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
    panic!("Class {name} not found in file {}: {}", sf.file_name(), sf.text());
}

pub fn get_source_code_for_diagnostic(diag: &TemplateDiagnostic) -> String {
    diag.snippet()
        .unwrap_or_else(|| panic!("Expected snippet on diagnostic: {diag:#?}"))
        .to_owned()
}

fn build_directive_meta(decl: &TestDirective, program: &'static Program, default_sf: P<SourceFile>) -> DirectiveMeta {
    let decl_sf = if let Some(file) = &decl.file {
        program
            .get_source_file(file.as_str())
            .unwrap_or_else(|| panic!("Unable to locate {file} for directive {}", decl.name))
    } else {
        default_sf
    };
    let cls = get_class(decl_sf, &decl.name);
    let mut meta = DirectiveMeta::new(Reference::new(cls));
    meta.name.clone_from(&decl.name);
    meta.selector.clone_from(&decl.selector);
    meta.is_component = decl.is_component;
    meta.is_standalone = decl.is_standalone;
    meta.match_source = MatchSource::Selector;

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
                TestInputSpec::Signal {
                    class_property_name,
                    binding_property_name,
                    required,
                } => InputMapping {
                    class_property_name: class_property_name.clone(),
                    binding_property_name: binding_property_name.clone(),
                    required: *required,
                    is_signal: true,
                    transform: None,
                },
            };
            input_map.insert(field.clone(), MappedPropertyValue::Entry(mapping));
        }
        meta.inputs = ClassPropertyMapping::from_mapped_object(input_map);
    }

    meta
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

pub fn setup(targets: Vec<TypeCheckingTarget>) -> (&'static Program, Box<dyn TemplateTypeChecker>) {
    let fs = get_file_system();
    fs.ensure_dir(&fs.resolve(&["/node_modules/@angular/core"]))
        .expect("ensure @angular/core dir");
    fs.ensure_dir(&fs.resolve(&["/node_modules/@angular/animations"]))
        .expect("ensure @angular/animations dir");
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

    let mut root_files = vec![
        "/lib.d.ts".to_owned(),
        "/node_modules/@angular/core/index.d.ts".to_owned(),
        "/node_modules/@angular/animations/index.d.ts".to_owned(),
    ];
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
        let parent = target.file_name.dirname();
        let _ = fs.ensure_dir(&parent);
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

    // MANDATORY TSRS SAFETY RULE #1: `no_lib: Tristate::True` + `single_threaded: Tristate::True`!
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
                    let meta = build_directive_meta(dir_decl, program, sf);
                    local_meta.register_directive_metadata(meta.clone());
                    scope.dependencies.push(ScopeDependency::Directive(std::sync::Arc::new(meta)));
                }
            }
        }

        for class_name in target.templates.keys() {
            let cls = get_class(sf, class_name);
            scope_map.insert(cls, scope.clone());
        }
    }

    let reflector: &'static TypeScriptReflectionHost =
        Box::leak(Box::new(TypeScriptReflectionHost::from_program(program)));
    let logical_fs: &'static LogicalFileSystem =
        Box::leak(Box::new(LogicalFileSystem::new(vec![fs.resolve(&["/"])], &host)));
    let module_resolver = ModuleResolver::from_program(program);

    let ref_emitter: &'static ReferenceEmitter<'static> = Box::leak(Box::new(
        ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy),
            Box::new(AbsoluteModuleStrategy::new(
                program,
                module_resolver,
                TypeScriptReflectionHost::from_program(program),
            )),
            Box::new(LogicalProjectStrategy::new(reflector, logical_fs)),
        ]),
    ));

    let dts_reader = DtsMetadataReader::new(TypeScriptReflectionHost::from_program(program));
    let compound_reader: &'static CompoundMetadataReader<'static> = Box::leak(Box::new(
        CompoundMetadataReader::new(vec![Box::new(Rc::clone(&local_meta)), Box::new(dts_reader)]),
    ));
    let host_resolver = HostDirectivesResolver::new(compound_reader);
    let fake_scope_reader = FakeScopeReader { scope_map };
    let type_check_scope_registry: &'static TypeCheckScopeRegistry<_, _, _> = Box::leak(Box::new(
        TypeCheckScopeRegistry::new(fake_scope_reader.clone(), compound_reader, host_resolver),
    ));

    let targets_for_adapter = targets;
    let local_meta_for_adapter = Rc::clone(&local_meta);
    let check_adapter = move |sf: P<SourceFile>, ctx: &mut dyn TypeCheckContext| {
        for target in &targets_for_adapter {
            let Some(target_sf) = program.get_source_file(target.file_name.as_str()) else {
                continue;
            };
            if target_sf != sf || target.templates.is_empty() {
                continue;
            }

            let mut directives = Vec::new();
            for decl in &target.declarations {
                match decl {
                    TestDeclaration::Directive(dir_decl) => {
                        let meta = build_directive_meta(dir_decl, program, sf);
                        local_meta_for_adapter.register_directive_metadata(meta.clone());
                        directives.push(meta);
                    }
                }
            }

            let host_resolver = HostDirectivesResolver::new(Rc::clone(&local_meta_for_adapter));
            let mut matcher: SelectorMatcher<Vec<DirectiveMeta>> = SelectorMatcher::new();
            for meta in &directives {
                let selector_str = meta.selector.as_deref().unwrap_or("");
                if let Ok(parsed) = CssSelector::parse(selector_str)
                    && !parsed.is_empty()
                {
                    let mut matches = host_resolver.resolve(meta);
                    matches.push(meta.clone());
                    matcher.add_selectables(&parsed, matches);
                }
            }

            let mut foreign_registry: HashMap<String, Vec<T2ForeignComponentMeta>> = HashMap::new();
            for name in &target.foreign_components {
                foreign_registry.insert(
                    name.clone(),
                    vec![T2ForeignComponentMeta { name: name.clone() }],
                );
            }
            let foreign_matcher = SelectorlessMatcher::new(foreign_registry);

            for (class_name, template) in &target.templates {
                let class_decl = get_class(sf, class_name);
                let template_url = format!("{class_name}.html");
                let parsed = parse_template(
                    template,
                    &template_url,
                    ParseTemplateOptions {
                        enable_block_syntax: Some(true),
                        enable_let_syntax: Some(true),
                        ..ParseTemplateOptions::default()
                    },
                );
                if let Some(errors) = &parsed.errors
                    && !errors.is_empty()
                {
                    let joined: Vec<String> = errors.iter().map(ToString::to_string).collect();
                    panic!("Template parse errors:\n{}", joined.join("\n"));
                }

                let binder = R3TargetBinder::new(Some(&matcher), Some(&foreign_matcher));
                let class_ref = Reference::new(class_decl.clone());
                let template_context = TemplateContext {
                    nodes: parsed.nodes.into(),
                    pipes: Arc::new(IndexMap::new()),
                    source_mapping: TemplateSourceMapping::External {
                        component_class: class_decl.clone(),
                        node: class_decl.name_node,
                        template: Arc::from(template.as_str()),
                        template_url: template_url.clone(),
                    },
                    file: Arc::new(ParseSourceFile::new(template, &template_url)),
                    parse_errors: parsed.errors,
                    preserve_whitespaces: false,
                };
                ctx.add_directive(
                    class_ref,
                    &binder,
                    Vec::new(),
                    Some(template_context),
                    None,
                    false,
                );
            }
        }
    };

    let program_driver =
        TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);
    let ng_module_index = NgModuleIndexImpl::new(compound_reader, Rc::clone(&local_meta));

    let checker = TemplateTypeCheckerImpl::with_type_check_config(
        program,
        program_driver,
        check_adapter,
        &TypeCheckConfig::strict(),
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

    (program, Box::new(checker))
}

pub fn create_ng_compiler_for_file(file_content: &str) -> (NgCompiler, P<SourceFile>) {
    init_fs();
    let ts_options = P::new(CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    });
    let mut opts = NgCompilerOptions::with_ts_options(ts_options);
    opts.strict_templates = true;
    let (compiler, _fs) = NgCompiler::from_files_in_memory(&[("/main.ts", file_content)], opts);
    let sf = compiler
        .program()
        .get_source_file("/main.ts")
        .expect("/main.ts SourceFile");
    (compiler, sf)
}
