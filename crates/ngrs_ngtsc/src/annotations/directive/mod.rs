//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/`
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/directive/`

pub mod handler;
pub mod initializer_function_access;
pub mod initializer_functions;
pub mod input_function;
pub mod input_output_parse_options;
pub mod model_function;
pub mod output_function;
pub mod query_functions;
pub mod shared;
pub mod symbol;

pub use handler::{DirectiveDecoratorHandler, DirectiveHandlerData, DirectiveHandlerOptions};
pub use initializer_function_access::validate_access_of_initializer_api_member;
pub use initializer_functions::{
    ALL_INITIALIZER_FNS, INPUT_INITIALIZER_FN, InitializerApiFunction, InitializerFunctionMetadata,
    MODEL_INITIALIZER_FN, OUTPUT_INITIALIZER_FNS, QUERY_INITIALIZER_FNS, REQUIRED_INITIALIZER_FNS,
    expand_forward_ref, try_parse_initializer_api, try_unwrap_forward_ref,
    try_unwrap_forward_ref_with_core, unwrap_expression,
};
pub use input_function::try_parse_signal_input_mapping;
pub use input_output_parse_options::{
    InputOutputOptions, is_string_literal_like, parse_and_validate_input_and_output_options,
};
pub use model_function::try_parse_signal_model_mapping;
pub use output_function::{ParsedInitializerOutput, try_parse_initializer_based_output};
pub use query_functions::{
    ParsedSignalQuery, QueryFunctionName, try_parse_signal_query_from_initializer,
};
pub use shared::{
    AnalysisOutput, CompilationMode, CompileResult, ConstructorDepError, ConstructorDeps,
    DetectResult, DirectiveMetadataResult, ExtractDirectiveConfig, ExtractedDirectiveMetadata,
    HandlerPrecedence, HostBindingNodes, InjectableClassRegistry, InjectableMeta,
    InjectableRegistry, JitDeclarationRegistry, NoopReferencesRegistry, QUERY_DECORATOR_NAMES,
    ReferencesRegistry, ResolveResult, UndecoratedMetadataExtractor,
    assert_local_compilation_unresolved_const, check_inheritance_of_injectable,
    compile_declare_factory, compile_input_transform_fields, compile_ng_factory_def_field,
    compile_results, create_forward_ref_resolver, create_source_span,
    create_value_has_wrong_type_error, directive_deps_to_factory_deps, extract_class_metadata,
    extract_decorator_query_metadata, extract_directive_metadata, extract_host_binding_resources,
    factory_deps_to_directive_deps, find_angular_decorator, get_angular_decorators,
    get_constructor_dependencies, get_directive_diagnostics,
    get_directive_undecorated_metadata_extractor, get_provider_diagnostics,
    get_undecorated_class_with_angular_features_diagnostic, get_valid_constructor_dependencies,
    is_abstract_class_declaration, is_angular_core,
    is_angular_core_reference_with_potential_aliasing, is_angular_decorator,
    make_duplicate_declaration_error, parse_decorator_input_transform_function,
    parse_directive_styles, parse_field_string_array_value, parse_standalone_option,
    resolve_providers_requiring_factory, to_factory_metadata, to_r3_reference,
    unwrap_constructor_dependencies, validate_constructor_dependencies, validate_host_directives,
    value_reference_to_expression, wrap_type_reference,
};
pub use symbol::{DirectiveSymbol, DirectiveSymbolData, create_directive_symbol};

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use ngrs_compiler::constant_pool::ConstantPool;
    use pretty_assertions::assert_eq;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::imports::{
        ImportManager, ImportedSymbolsTracker, LocalIdentifierStrategy, Reference,
        ReferenceEmitter, RelativePathStrategy,
    };
    use crate::incremental::semantic_graph::{SemanticDepGraphUpdater, SemanticSymbol};
    use crate::metadata::{
        DirectiveMeta, LocalMetadataRegistry, MetadataReader, MetadataRegistry, ResourceRegistry,
    };
    use crate::partial_evaluator::PartialEvaluator;
    use crate::perf::NOOP_PERF_RECORDER;
    use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
    use crate::translator::{TranslatorOptions, print_node, translate_expression, translate_type};

    const CORE_DTS: &str = r"
        export declare function Directive(meta?: any): ClassDecorator;
        export declare function Component(meta?: any): ClassDecorator;
        export declare function Injectable(meta?: any): ClassDecorator;
        export declare function Input(opts?: any): PropertyDecorator;
        export declare function Output(alias?: string): PropertyDecorator;
        export declare function HostBinding(hostPropertyName?: string): PropertyDecorator;
        export declare function HostListener(eventName?: string, args?: string[]): MethodDecorator;
        export declare function ViewChild(selector: any, opts?: any): PropertyDecorator;
        export declare function ViewChildren(selector: any, opts?: any): PropertyDecorator;
        export declare function ContentChild(selector: any, opts?: any): PropertyDecorator;
        export declare function ContentChildren(selector: any, opts?: any): PropertyDecorator;
        export declare function Inject(token: any): ParameterDecorator;
        export declare function Optional(): ParameterDecorator;
        export declare function Self(): ParameterDecorator;
        export declare function SkipSelf(): ParameterDecorator;
        export declare function Host(): ParameterDecorator;
        export declare function Attribute(name: string): ParameterDecorator;
        export declare function forwardRef(fn: () => any): any;

        export interface InputSignal<T> { (): T; }
        export interface ModelSignal<T> { (): T; set(v: T): void; }
        export interface OutputEmitterRef<T> { emit(v: T): void; }
        export interface Signal<T> { (): T; }

        export declare const input: {
            <T>(initialValue?: T, opts?: { alias?: string; transform?: (v: any) => T }): InputSignal<T>;
            required<T>(opts?: { alias?: string; transform?: (v: any) => T }): InputSignal<T>;
        };
        export declare const model: {
            <T>(initialValue?: T, opts?: { alias?: string }): ModelSignal<T>;
            required<T>(opts?: { alias?: string }): ModelSignal<T>;
        };
        export declare function output<T = void>(opts?: { alias?: string }): OutputEmitterRef<T>;
        export declare const viewChild: {
            <T>(locator: any, opts?: { read?: any }): Signal<T | undefined>;
            required<T>(locator: any, opts?: { read?: any }): Signal<T>;
        };
        export declare function viewChildren<T>(locator: any, opts?: { read?: any }): Signal<readonly T[]>;
        export declare const contentChild: {
            <T>(locator: any, opts?: { read?: any; descendants?: boolean }): Signal<T | undefined>;
            required<T>(locator: any, opts?: { read?: any; descendants?: boolean }): Signal<T>;
        };
        export declare function contentChildren<T>(locator: any, opts?: { read?: any; descendants?: boolean }): Signal<readonly T[]>;

        export declare class TemplateRef<T = any> {}
        export declare class ElementRef<T = any> {}
        export declare class ViewContainerRef {}
    ";

    const RXJS_INTEROP_DTS: &str = r"
        export declare function outputFromObservable<T>(observable: any, opts?: { alias?: string }): any;
    ";

    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let mut all_files: Vec<(&str, &str)> = vec![
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            (
                "/node_modules/@angular/core/rxjs-interop/index.d.ts",
                RXJS_INTEROP_DTS,
            ),
        ];
        all_files.extend_from_slice(files);

        let root_files: Vec<String> = files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
            .collect();
        let vfs = vfstest::from_map(all_files, true);
        let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));

        let opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });

        let cmd = P::new(new_parsed_command_line(
            opts,
            root_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: "/".to_owned(),
            },
        ));

        let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
    }

    fn get_class(program: &'static Program, file_name: &str, class_name: &str) -> ClassDeclaration {
        let sf = program
            .get_source_file(file_name)
            .unwrap_or_else(|| panic!("missing source file {file_name}"));
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
        }
        panic!("class {class_name} not found in {file_name}");
    }

    fn make_emitter(host: &dyn ReflectionHost) -> ReferenceEmitter<'_> {
        ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy),
            Box::new(RelativePathStrategy::new(host)),
        ])
    }

    #[test]
    fn analyzes_and_compiles_full_and_partial_directive_with_signals_models_queries_host_and_transforms() {
        let program = make_program(&[(
            "/dir.ts",
            r"
            import {
                Directive, Input, Output, HostBinding, HostListener,
                ContentChild, ViewChild, TemplateRef, ElementRef,
                input, model, output, viewChild, viewChildren, contentChild, contentChildren
            } from '@angular/core';
            import { outputFromObservable } from '@angular/core/rxjs-interop';

            export function toBool(value: string | boolean): boolean {
                return Boolean(value);
            }

            export class BaseDir {}

            @Directive({
                selector: '[myDir]',
                exportAs: 'myDir, altDir',
                inputs: ['metaIn: metaAlias'],
                outputs: ['metaOut: metaOutAlias'],
                host: {
                    'role': 'button',
                    '[class.active]': 'isActive',
                    '(keydown)': 'onKey($event)',
                },
            })
            export class MyDir extends BaseDir {
                @Input({ alias: 'disabledAlias', required: true, transform: toBool })
                disabled = false;

                sigIn = input<number>(0);
                sigReq = input.required<string>({ alias: 'reqAlias' });
                value = model.required<string>({ alias: 'val' });

                @Output('clickedAlias') clicked: any;
                closed = output<void>({ alias: 'closedAlias' });
                obsOut = outputFromObservable({} as any, { alias: 'obsAlias' });

                @ContentChild('item') contentItem: any;
                @ViewChild(ElementRef, { static: true }) viewEl: any;
                vChildSig = viewChild.required(ElementRef);
                vChildrenSig = viewChildren('row');
                cChildSig = contentChild('header', { descendants: false });
                cChildrenSig = contentChildren('cell');

                @HostBinding('attr.aria-label') label = 'hi';
                @HostListener('click', ['$event.target'])
                onClick(target: any) {}

                constructor(private tpl: TemplateRef<any>) {
                    super();
                }

                ngOnChanges() {}
            }
            ",
        )]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reflector: &dyn ReflectionHost = &host;
        let evaluator = PartialEvaluator::new(reflector, None);
        let meta_reg = Rc::new(LocalMetadataRegistry::new());
        let inj_reg = InjectableClassRegistry::new(reflector, false);
        let ref_emitter = make_emitter(reflector);
        let import_tracker = ImportedSymbolsTracker::default();
        let jit_reg = JitDeclarationRegistry::new();
        let res_reg = ResourceRegistry::new();
        let updater = RefCell::new(SemanticDepGraphUpdater::new(None));

        let handler = DirectiveDecoratorHandler::new(
            reflector,
            &evaluator,
            meta_reg.as_ref(),
            meta_reg.as_ref(),
            &inj_reg,
            &ref_emitter,
            &NoopReferencesRegistry,
            &import_tracker,
            &jit_reg,
            &res_reg,
            &NOOP_PERF_RECORDER,
            Some(&updater),
            DirectiveHandlerOptions::default(),
        );

        let cls = get_class(program, "/dir.ts", "MyDir");
        let decs = reflector.get_decorators_of_declaration(cls.node);
        let detected = handler
            .detect(&cls, decs.as_deref())
            .expect("should detect @Directive");
        let output = handler
            .analyze(&cls, detected.metadata.as_ref())
            .expect("analyze succeeds");
        assert!(output.diagnostics.is_none());
        let analysis = output.analysis.expect("analysis present");

        // Standalone defaults to true!
        assert!(analysis.meta.is_standalone);
        assert!(analysis.is_structural);
        assert!(analysis.has_signals);
        assert!(analysis.meta.uses_inheritance);
        assert!(analysis.meta.lifecycle.uses_on_changes);
        assert_eq!(
            analysis.meta.export_as,
            Some(vec!["myDir".to_owned(), "altDir".to_owned()])
        );

        // Inputs: metaIn, disabled (with transform), sigIn, sigReq, value (from model)
        assert_eq!(analysis.inputs.property_names().len(), 5);
        let disabled_in = analysis
            .inputs
            .get_by_class_property_name("disabled")
            .expect("disabled input");
        assert!(disabled_in.required);
        assert!(!disabled_in.is_signal);
        assert!(disabled_in.transform.is_some());
        assert_eq!(disabled_in.binding_property_name, "disabledAlias");

        let val_in = analysis
            .inputs
            .get_by_class_property_name("value")
            .expect("model input");
        assert!(val_in.is_signal);
        assert!(val_in.required);
        assert_eq!(val_in.binding_property_name, "val");

        // Outputs: metaOut, value -> valChange, clicked -> clickedAlias, closed -> closedAlias, obsOut -> obsAlias
        let val_out = analysis
            .outputs
            .get_by_class_property_name("value")
            .expect("model output");
        assert_eq!(val_out.binding_property_name, "valChange");
        assert_eq!(
            analysis
                .outputs
                .get_by_class_property_name("obsOut")
                .unwrap()
                .binding_property_name,
            "obsAlias"
        );

        // Queries: signal queries precede decorator queries
        assert_eq!(analysis.meta.view_queries.len(), 3);
        assert!(analysis.meta.view_queries[0].is_signal);
        assert_eq!(analysis.meta.view_queries[0].property_name, "vChildSig");
        assert_eq!(analysis.meta.view_queries[1].property_name, "vChildrenSig");
        assert!(!analysis.meta.view_queries[2].is_signal);
        assert!(analysis.meta.view_queries[2].r#static);

        assert_eq!(analysis.meta.queries.len(), 3);
        assert_eq!(analysis.meta.queries[0].property_name, "cChildSig");
        assert!(!analysis.meta.queries[0].descendants);
        assert_eq!(analysis.meta.queries[1].property_name, "cChildrenSig");
        assert!(!analysis.meta.queries[1].descendants);
        assert_eq!(analysis.meta.queries[2].property_name, "contentItem");

        // Host bindings
        assert!(analysis.meta.host.attributes.contains_key("role"));
        assert!(analysis.meta.host.properties.contains_key("class.active"));
        assert!(analysis.meta.host.properties.contains_key("attr.aria-label"));
        assert_eq!(
            analysis.meta.host.listeners.get("click").map(String::as_str),
            Some("onClick($event.target)")
        );

        // Register & Symbol
        handler.register(&cls, &analysis);
        assert!(
            meta_reg
                .get_directive_metadata(&Reference::new(cls.clone()))
                .is_some()
        );
        assert!(inj_reg.get_injectable_meta(&cls).is_some());

        let sym = handler.symbol(&cls, &analysis);
        assert_eq!(sym.decl().name, "MyDir");

        let resolved = handler.resolve(&cls, &analysis, Some(&sym));
        assert!(resolved.diagnostics.is_none());
        assert!(sym.base_class().is_some());

        // Compile Full: ɵfac + ɵdir + ngAcceptInputType_disabled
        let sf = program.get_source_file("/dir.ts").unwrap();
        let mut pool = ConstantPool::default();
        let full_results = handler.compile_full(&cls, &analysis, &mut pool);
        assert_eq!(full_results.len(), 3);
        assert_eq!(full_results[0].name, "ɵfac");
        assert_eq!(full_results[1].name, "ɵdir");
        assert_eq!(full_results[2].name, "ngAcceptInputType_disabled");

        let mut import_mgr = ImportManager::default();
        let full_dir_js = print_node(translate_expression(
            sf,
            full_results[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(full_dir_js.contains("ɵɵdefineDirective"));
        assert!(full_dir_js.contains("myDir"));

        let coerce_type_ts = print_node(translate_type(
            &full_results[2].type_,
            sf,
            reflector,
            &ref_emitter,
            &mut import_mgr,
        ));
        assert_eq!(coerce_type_ts, "string | boolean");

        // Compile Partial: ɵfac + ɵɵngDeclareDirective + ngAcceptInputType_disabled
        let partial_results = handler.compile_partial(&cls, &analysis);
        assert_eq!(partial_results.len(), 3);
        let partial_dir_js = print_node(translate_expression(
            sf,
            partial_results[1].initializer.as_ref().unwrap(),
            &mut import_mgr,
            TranslatorOptions::default(),
        ));
        assert!(partial_dir_js.contains("ɵɵngDeclareDirective"));
        assert!(partial_dir_js.contains("17.2.0")); // signal queries -> minVersion 17.2.0
    }

    #[test]
    fn validates_host_directives_forwarding_and_reports_errors() {
        let program = make_program(&[(
            "/host_dirs.ts",
            r"
            import { Directive, Component, Input, Output } from '@angular/core';

            @Directive({ selector: '[nonSa]', standalone: false })
            export class NonStandaloneHostDir {}

            @Component({ selector: 'bad-cmp' })
            export class HostCmpAsDir {}

            @Directive({ selector: '[reqHost]' })
            export class RequiredHostDir {
                @Input({ required: true }) reqProp!: string;
                @Input() otherProp = 1;
                @Output() done: any;
            }

            @Directive({
                selector: '[consumer]',
                hostDirectives: [
                    NonStandaloneHostDir,
                    HostCmpAsDir,
                    {
                        directive: RequiredHostDir,
                        inputs: ['nonExistent', 'otherProp: reqProp'],
                        outputs: ['missingOut'],
                    },
                ],
            })
            export class ConsumerDir {}
            ",
        )]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reflector: &dyn ReflectionHost = &host;
        let evaluator = PartialEvaluator::new(reflector, None);
        let meta_reg = Rc::new(LocalMetadataRegistry::new());
        let inj_reg = InjectableClassRegistry::new(reflector, false);
        let ref_emitter = make_emitter(reflector);
        let import_tracker = ImportedSymbolsTracker::default();
        let jit_reg = JitDeclarationRegistry::new();
        let res_reg = ResourceRegistry::new();

        let handler = DirectiveDecoratorHandler::new(
            reflector,
            &evaluator,
            meta_reg.as_ref(),
            meta_reg.as_ref(),
            &inj_reg,
            &ref_emitter,
            &NoopReferencesRegistry,
            &import_tracker,
            &jit_reg,
            &res_reg,
            &NOOP_PERF_RECORDER,
            None,
            DirectiveHandlerOptions::default(),
        );

        // Analyze & register host directives
        for name in ["NonStandaloneHostDir", "RequiredHostDir"] {
            let c = get_class(program, "/host_dirs.ts", name);
            let decs = reflector.get_decorators_of_declaration(c.node);
            let det = handler.detect(&c, decs.as_deref()).unwrap();
            let out = handler.analyze(&c, det.metadata.as_ref()).unwrap();
            handler.register(&c, out.analysis.as_ref().unwrap());
        }

        // Register HostCmpAsDir as a component in metadata registry
        let cmp_cls = get_class(program, "/host_dirs.ts", "HostCmpAsDir");
        let mut cmp_meta = DirectiveMeta::new(Reference::new(cmp_cls));
        cmp_meta.is_component = true;
        cmp_meta.is_standalone = true;
        meta_reg.register_directive_metadata(cmp_meta);

        // Analyze & resolve ConsumerDir
        let consumer = get_class(program, "/host_dirs.ts", "ConsumerDir");
        let decs = reflector.get_decorators_of_declaration(consumer.node);
        let det = handler.detect(&consumer, decs.as_deref()).unwrap();
        let out = handler.analyze(&consumer, det.metadata.as_ref()).unwrap();
        let analysis = out.analysis.unwrap();
        handler.register(&consumer, &analysis);

        let res = handler.resolve(&consumer, &analysis, None);
        let diags = res.diagnostics.expect("expected hostDirectives diagnostics");
        let codes: Vec<i32> = diags.iter().map(|d| d.code).collect();

        assert!(codes.contains(&ng_error_code(ErrorCode::HostDirectiveNotStandalone)));
        assert!(codes.contains(&ng_error_code(ErrorCode::HostDirectiveComponent)));
        assert!(codes.contains(&ng_error_code(ErrorCode::HostDirectiveUndefinedBinding)));
        assert!(codes.contains(&ng_error_code(ErrorCode::HostDirectiveConflictingAlias)));
        assert!(codes.contains(&ng_error_code(ErrorCode::HostDirectiveMissingRequiredBinding)));
    }

    #[test]
    fn enforces_initializer_visibility_collisions_jit_undecorated_and_provider_diagnostics() {
        let program = make_program(&[(
            "/errors.ts",
            r"
            import { Directive, Input, input, output } from '@angular/core';

            export class PlainProviderWithCtor {
                constructor(x: string) {}
            }

            @Directive({ selector: '[privSig]' })
            export class PrivateSignalDir {
                private secret = input(1);
            }

            @Directive({ selector: '[collide]' })
            export class CollideInputDir {
                @Input() prop = input(1);
            }

            @Directive({ selector: '[dupBind]' })
            export class DuplicateBindingDir {
                @Input('same') first = 1;
                second = input(2, { alias: 'same' });
            }

            @Directive({ selector: '[jitDir]', jit: true })
            export class JitDir {}

            export class UndecoratedWithLifecycle {
                ngOnInit() {}
            }

            @Directive({
                selector: '[provDir]',
                standalone: false,
                providers: [PlainProviderWithCtor],
            })
            export class ProviderAndNonStandaloneDir {}
            ",
        )]);

        let host = TypeScriptReflectionHost::from_program(program);
        let reflector: &dyn ReflectionHost = &host;
        let evaluator = PartialEvaluator::new(reflector, None);
        let meta_reg = Rc::new(LocalMetadataRegistry::new());
        let inj_reg = InjectableClassRegistry::new(reflector, false);
        let ref_emitter = make_emitter(reflector);
        let import_tracker = ImportedSymbolsTracker::default();
        let jit_reg = JitDeclarationRegistry::new();
        let res_reg = ResourceRegistry::new();

        let handler = DirectiveDecoratorHandler::new(
            reflector,
            &evaluator,
            meta_reg.as_ref(),
            meta_reg.as_ref(),
            &inj_reg,
            &ref_emitter,
            &NoopReferencesRegistry,
            &import_tracker,
            &jit_reg,
            &res_reg,
            &NOOP_PERF_RECORDER,
            None,
            DirectiveHandlerOptions {
                strict_standalone: true,
                ..DirectiveHandlerOptions::default()
            },
        );

        // 1. Disallowed private visibility on signal input
        let priv_cls = get_class(program, "/errors.ts", "PrivateSignalDir");
        let priv_det = handler
            .detect(
                &priv_cls,
                reflector.get_decorators_of_declaration(priv_cls.node).as_deref(),
            )
            .unwrap();
        let priv_err = handler.analyze(&priv_cls, priv_det.metadata.as_ref()).unwrap_err();
        assert_eq!(priv_err.code, ErrorCode::InitializerApiDisallowedMemberVisibility);

        // 2. @Input + input() collision
        let col_cls = get_class(program, "/errors.ts", "CollideInputDir");
        let col_det = handler
            .detect(
                &col_cls,
                reflector.get_decorators_of_declaration(col_cls.node).as_deref(),
            )
            .unwrap();
        let col_err = handler.analyze(&col_cls, col_det.metadata.as_ref()).unwrap_err();
        assert_eq!(col_err.code, ErrorCode::InitializerApiWithDisallowedDecorator);

        // 3. Duplicate input binding name
        let dup_cls = get_class(program, "/errors.ts", "DuplicateBindingDir");
        let dup_det = handler
            .detect(
                &dup_cls,
                reflector.get_decorators_of_declaration(dup_cls.node).as_deref(),
            )
            .unwrap();
        let dup_err = handler.analyze(&dup_cls, dup_det.metadata.as_ref()).unwrap_err();
        assert_eq!(dup_err.code, ErrorCode::DuplicateBindingName);

        // 4. jit: true skips compilation and records in JitDeclarationRegistry
        let jit_cls = get_class(program, "/errors.ts", "JitDir");
        let jit_det = handler
            .detect(
                &jit_cls,
                reflector.get_decorators_of_declaration(jit_cls.node).as_deref(),
            )
            .unwrap();
        let jit_out = handler.analyze(&jit_cls, jit_det.metadata.as_ref()).unwrap();
        assert!(jit_out.analysis.is_none());
        assert!(jit_reg.is_jit_declaration(&jit_cls));

        // 5. Undecorated class with lifecycle hook detected & flagged
        let undec_cls = get_class(program, "/errors.ts", "UndecoratedWithLifecycle");
        let undec_det = handler
            .detect(
                &undec_cls,
                reflector.get_decorators_of_declaration(undec_cls.node).as_deref(),
            )
            .expect("detects undecorated class with ngOnInit");
        assert!(undec_det.metadata.is_none());
        let undec_out = handler.analyze(&undec_cls, None).unwrap();
        assert_eq!(
            undec_out.diagnostics.unwrap()[0].code,
            ng_error_code(ErrorCode::UndecoratedClassUsingAngularFeatures)
        );

        // 6. strictStandalone diagnostic + UndecoratedProvider diagnostic in resolve
        let prov_cls = get_class(program, "/errors.ts", "ProviderAndNonStandaloneDir");
        let prov_det = handler
            .detect(
                &prov_cls,
                reflector.get_decorators_of_declaration(prov_cls.node).as_deref(),
            )
            .unwrap();
        let prov_out = handler.analyze(&prov_cls, prov_det.metadata.as_ref()).unwrap();
        assert!(!prov_out.is_standalone);
        assert_eq!(
            prov_out.diagnostics.as_ref().unwrap()[0].code,
            ng_error_code(ErrorCode::NonStandaloneNotAllowed)
        );
        let prov_res = handler.resolve(&prov_cls, prov_out.analysis.as_ref().unwrap(), None);
        assert_eq!(
            prov_res.diagnostics.unwrap()[0].code,
            ng_error_code(ErrorCode::UndecoratedProvider)
        );
    }
}
