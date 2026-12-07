//! Angular Template Type Checker (`ngrs_ngtsc::typecheck`) powered in-process by `tsrs_checker`
//! and `ngrs_compiler::typecheck`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/typecheck/`

pub mod api;
pub mod checker;
pub mod comments;
pub mod completion;
pub mod context;
pub mod diagnostics;
pub mod dom;
pub mod environment;
pub mod extended;
pub mod line_mappings;
pub mod oob;
pub mod reference_emit_environment;
pub mod shim;
pub mod source;
pub mod tcb_adapter;
pub mod tcb_util;
pub mod template_semantics;
pub mod template_symbol_builder;
pub mod ts_util;
pub mod type_check_file;
pub mod type_constructor;
pub mod type_parameter_emitter;

pub use api::{
    BindingSymbol, BindingTargetSymbol, ClassSymbol, Completion, CompletionKind,
    DeprecatedDiagnosticInfo, DirectiveModuleExportDetails, DirectiveSymbol, DomBindingHostSymbol,
    DomBindingSymbol, ElementSymbol, ExpressionCompletion, ExpressionCompletionTarget,
    ExpressionSymbol, FullSourceMapping, FullTemplateMapping, GetPotentialAngularMetaOptions,
    GlobalCompletion, HostBindingsContext, InputBindingSymbol, LetDeclarationCompletion,
    LetDeclarationSymbol, LiteralCompletionTarget, NgTemplateDiagnostic, OptimizeFor,
    OutputBindingSymbol, PipeSymbol, PotentialDirective, PotentialDirectiveModuleSpecifierResolver,
    PotentialDomBinding, PotentialImport, PotentialImportKind, PotentialImportMode, PotentialPipe,
    ProgramTypeCheckAdapter, ReferenceCompletion, ReferenceSymbol, ReferenceSymbolTarget,
    SelectorlessComponentSymbol, SelectorlessDirectiveSymbol, SourceLocation, SourceMapping,
    Symbol, SymbolKind, SymbolNode, SymbolReference, TcbDiagnosticBehavior, TcbLocation,
    TemplateContext, TemplateDiagnostic, TemplateId, TemplateRelatedMessage, TemplateSourceMapping,
    TemplateSpan, TemplateSymbol, TemplateTypeChecker, TsCompletionEntryInfo,
    TypeCheckBlockMetadata, TypeCheckConfig, TypeCheckContext, TypeCheckId,
    TypeCheckableDirectiveMeta, TypeCheckingConfig, VariableCompletion, VariableSymbol,
};
pub use checker::TemplateTypeCheckerImpl;
pub use comments::{
    CommentTriviaType, ExpressionIdentifier, FindOptions, IGNORE_FOR_DIAGNOSTICS_MARKER,
    ScannedCommentKind, find_all_matching_nodes, find_first_matching_node,
    for_each_leading_comment_range, for_each_trailing_comment_range, has_expression_identifier,
    has_ignore_for_diagnostics_marker, parse_span_comment, read_directive_id_from_comment,
    read_span_comment,
};
pub use completion::CompletionEngine;
pub use context::{
    FileTypeCheckingData, ShimTypeCheckingData, TypeCheckContextImpl, TypeCheckData,
    TypeCheckingHost,
};
pub use diagnostics::{
    convert_diagnostic, get_template_diagnostics, make_template_diagnostic,
    reset_parse_template_as_source_file_for_test, set_parse_template_as_source_file_for_test,
    should_report_diagnostic, translate_diagnostic, verify_compatible_type_check_options_json,
};
pub use dom::{DomSchemaCheckerImpl, REGISTRY as DOM_SCHEMA_REGISTRY, RegistryDomSchemaChecker};
pub use environment::Environment;
pub use extended::{
    DEPRECATED_DIAGNOSTICS, EXTENDED_ERROR_DETAILS_PAGE_BASE_URL, ExtendedTemplateChecker,
    ExtendedTemplateCheckerImpl, SUPPORTED_DIAGNOSTIC_NAMES, TemplateCheck, TemplateCheckFactory,
    TemplateCheckNode, TemplateCheckWithVisitor, TemplateContext as ExtendedTemplateContext,
    all_diagnostic_factories, format_extended_error, is_access_from_unchecked_index,
};
pub use line_mappings::{
    LineAndCharacter, compute_line_starts_map, get_line_and_character_from_position,
};
pub use oob::{OutOfBandDiagnosticRecorderImpl, SourceFileLookupFn};
pub use reference_emit_environment::{ReferenceEmitEnvironment, default_tcb_type_import_flags};
pub use shim::{DEFAULT_TYPE_CHECK_SHIM_CONTENT, TypeCheckShimGenerator};
pub use source::{DirectiveSourceManager, TemplateSourceManager, TypeCheckSourceResolver};
pub use tcb_adapter::{AdaptedBoundTarget, AdaptedTcbBlockBundle, adapt_type_check_block_metadata};
pub use tcb_util::{
    TcbInliningRequirement, check_if_generic_type_bounds_can_be_emitted,
    ensure_type_check_file_preparation_imports, find_node_in_file, find_source_location,
    find_type_check_block, generate_tcb_type_parameters, get_source_mapping,
    get_type_check_id_from_tcb, is_in_host_binding_tcb, requires_inline_type_check_block,
    temp_print,
};
pub use template_semantics::{TemplateSemanticsChecker, TemplateSemanticsCheckerImpl};
pub use template_symbol_builder::{SymbolBoundTarget, SymbolBuilder, SymbolDirectiveMeta};
pub use ts_util::{
    is_access_expression, is_class_declaration_or_name, is_directive_declaration,
    is_signal_reference, is_symbol_alias_of,
};
pub use type_check_file::{TCB_FUNCTION_PREFIX, TypeCheckFile};
pub use type_constructor::{
    generate_inline_type_ctor, generate_type_ctor_declaration_fn, requires_inline_type_ctor,
};
pub use type_parameter_emitter::TypeParameterEmitter;

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use indexmap::IndexMap;
    use ngrs_compiler::property_mapping::{
        ClassPropertyMapping, InputOrOutput, MappedPropertyValue,
    };
    use ngrs_compiler::render3::r3_ast;
    use ngrs_compiler::render3::view::template::{ParseTemplateOptions, parse_template};
    use ngrs_compiler::typecheck::host_bindings::{
        HostElementOwnerType, HostObjectLiteralBinding, SourceNode, StaticSourceNode,
        StaticSourceNodeKind, create_host_element,
    };
    use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};
    use pretty_assertions::assert_eq;
    use tsrs_ast::{is_string_literal, is_variable_declaration};
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::{ErrorCode, ng_error_code};
    use crate::file_system::AbsoluteFsPath;
    use crate::file_system::testing::{MockOsKind, init_mock_file_system};
    use crate::imports::{
        AbsoluteModuleStrategy, LocalIdentifierStrategy, ModuleResolver, Reference,
        ReferenceEmitter, RelativePathStrategy,
    };
    use crate::incremental::NOOP_INCREMENTAL_BUILD;
    use crate::metadata::{
        CompoundMetadataReader, DirectiveMeta, DtsMetadataReader, HostDirectivesResolver,
        InputMapping, LocalMetadataRegistry, MetadataRegistry, NgModuleIndexImpl, PipeMeta,
        extract_directive_type_check_meta,
    };
    use crate::perf::NOOP_PERF_RECORDER;
    use crate::program_driver::TsCreateProgramDriver;
    use crate::reflection::{ClassDeclaration, TypeScriptReflectionHost};
    use crate::scope::{
        CompoundComponentScopeReader, DtsModuleScopeResolver, ExportScope,
        LocalModuleScopeRegistry, StandaloneComponentScopeReader, TypeCheckScopeRegistry,
    };

    const MINIMAL_LIB_AND_CORE_DTS: &str = r"
        interface Boolean {}
        interface Function {}
        interface CallableFunction extends Function {}
        interface NewableFunction extends Function {}
        interface IArguments {}
        interface Number {}
        interface Object {}
        interface RegExp {}
        interface String { toUpperCase(): string; length: number; }
        interface Array<T> { length: number; [n: number]: T; }
        interface ReadonlyArray<T> { readonly length: number; readonly [n: number]: T; }
        type Pick<T, K extends keyof T> = { [P in K]: T[P]; };
        interface Event { target: any; }
        interface HTMLElement { addEventListener(name: string, cb: (e: Event) => any): any; }
        interface HTMLInputElement extends HTMLElement { value: string; }
        interface HTMLDivElement extends HTMLElement {}
        interface HTMLSpanElement extends HTMLElement {}
        interface HTMLElementTagNameMap {
            div: HTMLDivElement;
            span: HTMLSpanElement;
            input: HTMLInputElement;
        }
        declare var document: {
            createElement<K extends keyof HTMLElementTagNameMap>(tag: K): HTMLElementTagNameMap[K];
            createElement(tag: string): HTMLElement;
        };
    ";

    const ANGULAR_CORE_DTS: &str = r"
        export interface EventEmitter<T> {
            subscribe(next: (value: T) => any): any;
        }
        export interface Signal<T> { (): T; }
        export interface WritableSignal<T> extends Signal<T> { set(v: T): void; }
        export declare const ɵINPUT_SIGNAL_BRAND_WRITE_TYPE: unique symbol;
        export type ɵUnwrapDirectiveSignalInputs<Dir, Fields extends keyof Dir> = {
            [P in Fields]: Dir[P];
        };
    ";

    /// Mandatory tsrs test helper enforcing `no_lib: Tristate::True` and `single_threaded: Tristate::True`
    /// on BOTH `CompilerOptions` and `ProgramOptions`!
    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let _ = init_mock_file_system(MockOsKind::Unix, None);
        let mut all_files: Vec<(&str, &str)> = vec![
            ("/lib.min.ts", MINIMAL_LIB_AND_CORE_DTS),
            ("/node_modules/@angular/core/index.d.ts", ANGULAR_CORE_DTS),
        ];
        all_files.extend_from_slice(files);

        let root_files: Vec<String> = all_files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
            .collect();
        let vfs = vfstest::from_map(all_files.iter().map(|&(k, v)| (k, v)), true);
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

    fn parse_template_r3(
        template_str: &str,
        url: &str,
    ) -> (Arc<ParseSourceFile>, Vec<r3_ast::Node>, Vec<ngrs_compiler::util::ParseError>) {
        let parsed = parse_template(
            template_str,
            url,
            ParseTemplateOptions {
                always_attempt_html_to_r3_ast_conversion: Some(true),
                enable_block_syntax: Some(true),
                enable_let_syntax: Some(true),
                ..ParseTemplateOptions::default()
            },
        );
        let file = Arc::new(ParseSourceFile::new(template_str, url));
        (file, parsed.nodes, parsed.errors.unwrap_or_default())
    }

    struct NullDtsScopeResolver;
    impl DtsModuleScopeResolver for NullDtsScopeResolver {
        fn resolve(&self, _ref: &Reference<ClassDeclaration>) -> Option<ExportScope> {
            None
        }
    }

    #[test]
    fn line_mappings_comments_and_shim_paths_work_accurately() {
        let html = "first\r\nsecond\nthird";
        let starts = compute_line_starts_map(html);
        assert_eq!(
            get_line_and_character_from_position(&starts, 0),
            LineAndCharacter {
                line: 0,
                character: 0
            }
        );
        assert_eq!(
            get_line_and_character_from_position(&starts, 7),
            LineAndCharacter {
                line: 1,
                character: 0
            }
        );
        assert_eq!(
            get_line_and_character_from_position(&starts, 16),
            LineAndCharacter {
                line: 2,
                character: 2
            }
        );

        assert_eq!(
            TypeCheckShimGenerator::shim_for(&AbsoluteFsPath::new_unchecked("/app/cmp.ts")),
            AbsoluteFsPath::new_unchecked("/app/cmp.ngtypecheck.ts")
        );
        assert_eq!(
            TypeCheckShimGenerator::shim_for(&AbsoluteFsPath::new_unchecked("/app/view.tsx")),
            AbsoluteFsPath::new_unchecked("/app/view.ngtypecheck.ts")
        );

        let sf = tsrs_parser::parse_source_file(
            tsrs_ast::SourceFileParseOptions {
                file_name: "/app/cmp.ngtypecheck.ts".to_owned(),
                path: tsrs_core::tspath::Path::new("/app/cmp.ngtypecheck.ts"),
                ..Default::default()
            },
            "/*T:tcb1*/\nfunction _tcb1() {\n  var _t1 /*T:DIR:2*/ /*10,25*/ = null! /*ignore*/;\n}\n",
            tsrs_core::ScriptKind::TS,
        );
        let tcb_fn = find_type_check_block(sf, "tcb1", false).expect("find /*T:tcb1*/ block");
        let dir_nodes = find_all_matching_nodes(
            tcb_fn,
            &FindOptions::new(is_directive_declaration)
                .with_span(ngrs_compiler::expression_parser::ast::AbsoluteSourceSpan::new(10, 25)),
        );
        assert_eq!(dir_nodes.len(), 1);
        assert_eq!(read_directive_id_from_comment(sf, dir_nodes[0]), Some(2));

        // Verify `/*ignore*/` suppresses source location when `is_diagnostics_request = true`
        let null_tok = crate::util::get_token_at_position(sf, 65);
        assert!(find_source_location(null_tok, sf, true).is_none());
    }

    #[test]
    fn template_type_checker_catches_ts_type_errors_dom_schema_oob_and_semantics_in_external_html()
    {
        let program = make_program(&[
            (
                "/child.ts",
                r"
                import { EventEmitter } from '@angular/core';
                export class ChildCmp {
                    count: number = 0;
                    reqLabel: string = '';
                    saved!: EventEmitter<number>;
                }
                export class ShoutPipe {
                    transform(val: string, times: number): string { return val; }
                }
                ",
            ),
            (
                "/app.ts",
                r"
                export const TEMPLATE_URL = '/app.html';
                export class AppCmp {
                    wrongCount: string = 'not-a-number';
                    userName: string = 'Alice';
                    items: string[] = ['a', 'b'];
                    private secretCode: number = 7;
                    handleSave(label: string): void {}
                }
                ",
            ),
        ]);

        let child_cls = get_class(program, "/child.ts", "ChildCmp");
        let pipe_cls = get_class(program, "/child.ts", "ShoutPipe");
        let app_cls = get_class(program, "/app.ts", "AppCmp");
        let app_sf = program.get_source_file("/app.ts").unwrap();
        let tpl_url_node = app_sf
            .statements()
            .nodes()
            .iter()
            .copied()
            .find_map(|s| {
                let mut found = None;
                s.for_each_child(&mut |c| {
                    c.for_each_child(&mut |gc| {
                        if is_variable_declaration(gc)
                            && let Some(init) = gc.as_variable_declaration().initializer()
                            && is_string_literal(init)
                        {
                            found = Some(init);
                            return true;
                        }
                        false
                    })
                });
                found
            })
            .expect("TEMPLATE_URL string literal");

        let reflector = TypeScriptReflectionHost::from_program(program);
        let dts_reader = Rc::new(DtsMetadataReader::new(TypeScriptReflectionHost::from_program(
            program,
        )));
        let local_meta = Rc::new(LocalMetadataRegistry::new());

        // Register ChildCmp (`[count]` number, required `[reqLabel]` string, `(saved)` EventEmitter<number>)
        let mut child_inputs_map = IndexMap::new();
        child_inputs_map.insert(
            "count".to_owned(),
            MappedPropertyValue::Entry(InputMapping::new("count", "count", false, false, None)),
        );
        child_inputs_map.insert(
            "reqLabel".to_owned(),
            MappedPropertyValue::Entry(InputMapping::new(
                "reqLabel",
                "reqLabel",
                false,
                true,
                None,
            )),
        );
        let child_inputs = ClassPropertyMapping::from_mapped_object(child_inputs_map);
        let mut child_outputs_map = IndexMap::new();
        child_outputs_map.insert(
            "saved".to_owned(),
            MappedPropertyValue::Entry(InputOrOutput::new("saved", "saved", false)),
        );
        let child_tc_meta =
            extract_directive_type_check_meta(&child_cls, &child_inputs, &reflector);
        let mut child_meta =
            DirectiveMeta::new(Reference::new(child_cls.clone())).with_type_check_meta(child_tc_meta);
        child_meta.is_component = true;
        child_meta.is_standalone = true;
        child_meta.selector = Some("child-cmp".to_owned());
        child_meta.inputs = child_inputs;
        child_meta.outputs = ClassPropertyMapping::from_mapped_object(child_outputs_map);
        local_meta.register_directive_metadata(child_meta);

        // Register ShoutPipe
        let mut pipe_meta = PipeMeta::new(Reference::new(pipe_cls.clone()), Some("shout".to_owned()));
        pipe_meta.is_standalone = true;
        local_meta.register_pipe_metadata(pipe_meta);

        // Register AppCmp (standalone, imports ChildCmp & ShoutPipe)
        let mut app_meta = DirectiveMeta::new(Reference::new(app_cls.clone()));
        app_meta.is_component = true;
        app_meta.is_standalone = true;
        app_meta.selector = Some("app-root".to_owned());
        app_meta.imports = Some(vec![Reference::new(child_cls), Reference::new(pipe_cls)]);
        local_meta.register_directive_metadata(app_meta);

        let full_reader = Rc::new(CompoundMetadataReader::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&dts_reader)),
        ]));
        let ref_emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy::new()),
            Box::new(AbsoluteModuleStrategy::new(
                program,
                ModuleResolver::from_program(program),
                TypeScriptReflectionHost::from_program(program),
            )),
            Box::new(RelativePathStrategy::new(
                TypeScriptReflectionHost::from_program(program),
            )),
        ]);
        let local_mod_reg = LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_reader),
            NullDtsScopeResolver,
            ReferenceEmitter::new(Vec::new()),
            None,
        );
        let standalone_reader = Rc::new(StandaloneComponentScopeReader::new(
            Rc::clone(&full_reader),
            &local_mod_reg,
            NullDtsScopeResolver,
        ));
        let scope_reader = CompoundComponentScopeReader::new(vec![
            Box::new(&local_mod_reg),
            Box::new(Rc::clone(&standalone_reader)),
        ]);
        let host_dir_resolver = HostDirectivesResolver::new(Rc::clone(&full_reader));
        let tc_scope_reg = TypeCheckScopeRegistry::new(
            &scope_reader,
            Rc::clone(&full_reader),
            &host_dir_resolver,
        );
        let ng_mod_index = NgModuleIndexImpl::new(Rc::clone(&full_reader), Rc::clone(&local_meta));

        // External HTML template exercising:
        // - TS2322 on `[count]="wrongCount"` (string assigned to number, line 0)
        // - NG8008 missing required input `reqLabel` on `<child-cmp>` (line 0)
        // - TS2345 on `(saved)="handleSave($event)"` (number passed to string param, line 0)
        // - TS2345 on `{{ userName | shout:'badArg' }}` (string passed to number pipe arg, line 1)
        // - Private property read `{{ secretCode }}` MUST be allowed (`TS2341` suppressed on `this.secretCode`!)
        // - NG8001 unknown element `<unknown-widget>` (line 2)
        // - NG8002 unknown DOM property `[notAProp]="1"` on `<div>` (line 3)
        // - NG8003 missing `#badRef="noSuchDir"` reference target (line 4)
        // - NG8004 missing pipe `{{ userName | date }}` with `DatePipe` hint (line 5)
        // - NG8015 illegal write to `@let` + NG8005 illegal write to `@for` `item` variable (lines 6-7)
        let html_source = concat!(
            "<child-cmp [count]=\"wrongCount\" (saved)=\"handleSave($event)\"></child-cmp>\n",
            "<span>{{ userName | shout:'badArg' }} {{ secretCode }}</span>\n",
            "<unknown-widget></unknown-widget>\n",
            "<div [notAProp]=\"1\"></div>\n",
            "<div #badRef=\"noSuchDir\"></div>\n",
            "<p>{{ userName | date }}</p>\n",
            "@let counter = 1;\n",
            "@for (item of items; track item) { <button (click)=\"item = 'x'; counter = 2\"></button> }"
        );

        let app_cls_for_adapter = app_cls.clone();
        let tc_scope_ref = &tc_scope_reg;
        let adapter = move |sf: P<tsrs_ast::SourceFile>, ctx: &mut dyn TypeCheckContext| {
            if sf.file_name() != "/app.ts" {
                return;
            }
            let scope = tc_scope_ref.get_type_check_scope(&Reference::new(app_cls_for_adapter.clone()));
            let binder = scope.create_target_binder();
            let (parse_file, nodes, errors) = parse_template_r3(html_source, "/app.html");

            // Also include a host binding with a TS type mismatch (`[tabIndex]="'not-a-num'"`)
            let host_span = ParseSourceSpan::new(
                ParseLocation::new(
                    Arc::new(ParseSourceFile::new(sf.text(), sf.file_name())),
                    0,
                    0,
                    0,
                ),
                ParseLocation::new(
                    Arc::new(ParseSourceFile::new(sf.text(), sf.file_name())),
                    10,
                    0,
                    10,
                ),
            );
            let host_el = create_host_element(
                HostElementOwnerType::Component,
                Some("div"),
                host_span.clone(),
                &[HostObjectLiteralBinding {
                    key: SourceNode::Static(StaticSourceNode {
                        kind: StaticSourceNodeKind::String,
                        source: "'[unknownHostProp]'".to_owned(),
                        text: "[unknownHostProp]".to_owned(),
                        source_span: host_span.clone(),
                    }),
                    value: SourceNode::Static(StaticSourceNode {
                        kind: StaticSourceNodeKind::String,
                        source: "'123'".to_owned(),
                        text: "123".to_owned(),
                        source_span: host_span,
                    }),
                    source_span: ParseSourceSpan::new(
                        ParseLocation::new(
                            Arc::new(ParseSourceFile::new(sf.text(), sf.file_name())),
                            0,
                            0,
                            0,
                        ),
                        ParseLocation::new(
                            Arc::new(ParseSourceFile::new(sf.text(), sf.file_name())),
                            10,
                            0,
                            10,
                        ),
                    ),
                }],
                &[],
                &[],
            );

            ctx.add_directive(
                Reference::new(app_cls_for_adapter.clone()),
                &binder,
                scope.schemas.clone(),
                Some(TemplateContext {
                    nodes: nodes.into(),
                    source_mapping: TemplateSourceMapping::External {
                        component_class: app_cls_for_adapter.clone(),
                        node: tpl_url_node,
                        template: Arc::from(html_source),
                        template_url: "/app.html".to_owned(),
                    },
                    file: parse_file,
                    parse_errors: (!errors.is_empty()).then_some(errors),
                    pipes: scope.pipes.clone(),
                    preserve_whitespaces: false,
                }),
                host_el.map(|node| HostBindingsContext {
                    node,
                    directives: scope.directives_on_host.clone().unwrap_or_default(),
                    source_mapping: TemplateSourceMapping::Direct { node: tpl_url_node },
                }),
                true,
            );
        };

        let driver = TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);
        let mut ttc = TemplateTypeCheckerImpl::with_type_check_config(
            program,
            driver,
            adapter,
            &TypeCheckConfig::strict(),
            &ref_emitter,
            &reflector,
            true,
            &NOOP_INCREMENTAL_BUILD,
            Rc::clone(&full_reader),
            Rc::clone(&local_meta),
            &ng_mod_index,
            &scope_reader,
            &tc_scope_reg,
            &NOOP_PERF_RECORDER,
        );

        let diags = ttc.get_diagnostics_for_component(&app_cls);
        assert!(
            ttc.is_tracked_type_check_file(&AbsoluteFsPath::new_unchecked(
                "/app.ngtypecheck.ts"
            ))
        );
        assert!(ttc.get_type_check_block(&app_cls).is_some());

        let codes: Vec<i32> = diags.iter().map(|d| d.code).collect();

        // 1. TS2322 (`Type 'string' is not assignable to type 'number'`) mapped to `/app.html`!
        let ts_2322 = diags
            .iter()
            .find(|d| d.code == 2322)
            .expect("expected TS2322 on [count]=\"wrongCount\"");
        assert_eq!(ts_2322.file_name.as_deref(), Some("/app.html"));
        assert_eq!(ts_2322.line_and_column(), Some((0, 12)));
        assert_eq!(ts_2322.snippet(), Some("count"));
        assert_eq!(
            ts_2322.source_file.as_ref().map(|sf| sf.file_name()),
            Some("/app.ts")
        );

        // 2. TS2345 (`Argument of type ... is not assignable to parameter of type ...`) for output `$event` & pipe arg!
        let ts_2345_count = diags.iter().filter(|d| d.code == 2345).count();
        assert_eq!(
            ts_2345_count, 2,
            "expected 2 TS2345 errors (output $event & pipe arg), got {diags:#?}"
        );

        // 3. Private property read `this.secretCode` MUST NOT report TS2341!
        assert!(
            !codes.contains(&2341),
            "TS2341 on private component property should be suppressed"
        );

        // 4. DOM Schema NG8001 (`<unknown-widget>`) & NG8002 (`[notAProp]` + host `[unknownHostProp]`)
        let ng8001 = diags
            .iter()
            .find(|d| d.code == ng_error_code(ErrorCode::SchemaInvalidElement))
            .expect("expected NG8001 unknown element");
        assert!(
            ng8001
                .flatten_message()
                .contains("'@Component.imports'")
        );
        assert!(
            ng8001
                .flatten_message()
                .contains("CUSTOM_ELEMENTS_SCHEMA")
        );
        assert_eq!(ng8001.line_and_column(), Some((2, 0)));

        assert!(
            diags
                .iter()
                .filter(|d| d.code == ng_error_code(ErrorCode::SchemaInvalidAttribute))
                .count()
                >= 2,
            "expected NG8002 on template [notAProp] and host [unknownHostProp]"
        );

        // 5. Out-of-band NG8003, NG8004 (with DatePipe hint), NG8008, NG8015
        assert!(codes.contains(&ng_error_code(ErrorCode::MissingReferenceTarget)));
        let ng8004 = diags
            .iter()
            .find(|d| d.code == ng_error_code(ErrorCode::MissingPipe))
            .expect("expected NG8004 missing pipe");
        assert!(ng8004.flatten_message().contains("DatePipe"));
        assert!(codes.contains(&ng_error_code(ErrorCode::MissingRequiredInputs)));
        assert!(codes.contains(&ng_error_code(ErrorCode::IllegalLetWrite)));

        // 6. TemplateSemanticsChecker NG8005 (`item = 'x'`)
        let ng8005 = diags
            .iter()
            .find(|d| d.code == ng_error_code(ErrorCode::WriteToReadOnlyVariable))
            .expect("expected NG8005 write to read-only @for variable 'item'");
        assert!(
            ng8005
                .flatten_message()
                .contains("Cannot use variable 'item'")
        );
    }

    #[test]
    fn symbol_builder_and_completion_engine_resolve_types_symbols_and_completions_in_process() {
        let program = make_program(&[(
            "/cmp.ts",
            r"
            export interface UserProfile {
                displayName: string;
                formatTag(): string;
            }
            export class ProfileCmp {
                profile!: UserProfile;
                count: number = 1;
            }
            ",
        )]);

        let cmp_cls = get_class(program, "/cmp.ts", "ProfileCmp");
        let cmp_sf = program.get_source_file("/cmp.ts").unwrap();
        let reflector = TypeScriptReflectionHost::from_program(program);
        let local_meta = Rc::new(LocalMetadataRegistry::new());
        let mut cmp_meta = DirectiveMeta::new(Reference::new(cmp_cls.clone()));
        cmp_meta.is_component = true;
        cmp_meta.is_standalone = true;
        cmp_meta.selector = Some("app-profile".to_owned());
        local_meta.register_directive_metadata(cmp_meta);

        let ref_emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy::new()),
            Box::new(RelativePathStrategy::new(
                TypeScriptReflectionHost::from_program(program),
            )),
        ]);
        let local_mod_reg = LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&local_meta),
            NullDtsScopeResolver,
            ReferenceEmitter::new(Vec::new()),
            None,
        );
        let standalone_reader = Rc::new(StandaloneComponentScopeReader::new(
            Rc::clone(&local_meta),
            &local_mod_reg,
            NullDtsScopeResolver,
        ));
        let scope_reader = CompoundComponentScopeReader::new(vec![
            Box::new(&local_mod_reg),
            Box::new(Rc::clone(&standalone_reader)),
        ]);
        let host_dir_resolver = HostDirectivesResolver::new(Rc::clone(&local_meta));
        let tc_scope_reg = TypeCheckScopeRegistry::new(
            &scope_reader,
            Rc::clone(&local_meta),
            &host_dir_resolver,
        );
        let ng_mod_index = NgModuleIndexImpl::new(Rc::clone(&local_meta), Rc::clone(&local_meta));

        let html = "@let greeting = 'hi';\n<input #box [value]=\"profile.displayName\" />";
        let cmp_for_adapter = cmp_cls.clone();
        let tc_scope_ref = &tc_scope_reg;
        let mut cfg = TypeCheckConfig::strict();
        cfg.enable_template_type_checker = true;

        let adapter = move |sf: P<tsrs_ast::SourceFile>, ctx: &mut dyn TypeCheckContext| {
            if sf.file_name() != "/cmp.ts" {
                return;
            }
            let scope = tc_scope_ref.get_type_check_scope(&Reference::new(cmp_for_adapter.clone()));
            let binder = scope.create_target_binder();
            let (parse_file, nodes, _) = parse_template_r3(html, "/cmp.html");
            ctx.add_directive(
                Reference::new(cmp_for_adapter.clone()),
                &binder,
                Vec::new(),
                Some(TemplateContext {
                    nodes: nodes.into(),
                    source_mapping: TemplateSourceMapping::External {
                        component_class: cmp_for_adapter.clone(),
                        node: cmp_sf.as_node(),
                        template: Arc::from(html),
                        template_url: "/cmp.html".to_owned(),
                    },
                    file: parse_file,
                    parse_errors: None,
                    pipes: Arc::new(IndexMap::new()),
                    preserve_whitespaces: false,
                }),
                None,
                true,
            );
        };

        let driver = TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);
        let mut ttc = TemplateTypeCheckerImpl::with_type_check_config(
            program,
            driver,
            adapter,
            &cfg,
            &ref_emitter,
            &reflector,
            true,
            &NOOP_INCREMENTAL_BUILD,
            Rc::clone(&local_meta),
            Rc::clone(&local_meta),
            &ng_mod_index,
            &scope_reader,
            &tc_scope_reg,
            &NOOP_PERF_RECORDER,
        );

        let tpl_nodes = ttc
            .get_template(&cmp_cls, OptimizeFor::SingleFile)
            .expect("parsed template");
        let let_node = match &tpl_nodes[0] {
            r3_ast::Node::LetDeclaration(l) => l.clone(),
            other => panic!("expected LetDeclaration, got {other:?}"),
        };
        let input_el = match &tpl_nodes[1] {
            r3_ast::Node::Element(el) => el.clone(),
            other => panic!("expected Element, got {other:?}"),
        };

        // 1. Element, Reference & LetDeclaration symbols + `tsrs_checker` types!
        let el_sym = ttc
            .get_symbol_of_node(SymbolNode::from(&input_el), &cmp_cls)
            .expect("ElementSymbol");
        assert_eq!(el_sym.kind(), SymbolKind::Element);
        assert!(ttc.get_type_of_symbol(&el_sym).is_some());

        let ref_sym = ttc
            .get_symbol_of_node(SymbolNode::from(&input_el.references[0]), &cmp_cls)
            .expect("ReferenceSymbol");
        assert_eq!(ref_sym.kind(), SymbolKind::Reference);

        let let_sym = ttc
            .get_symbol_of_node(SymbolNode::from(&let_node), &cmp_cls)
            .expect("LetDeclarationSymbol");
        assert_eq!(let_sym.kind(), SymbolKind::LetDeclaration);
        assert!(ttc.get_type_of_symbol(&let_sym).is_some());

        // 2. Expression symbol + in-process `get_expression_completions` via `tsrs_checker`!
        let value_expr = &input_el.inputs[0].value.ast;
        let expr_sym = ttc
            .get_symbol_of_node(SymbolNode::from(value_expr), &cmp_cls)
            .expect("ExpressionSymbol");
        assert_eq!(expr_sym.kind(), SymbolKind::Expression);
        let ts_sym = ttc
            .get_ts_symbol_of_symbol(&expr_sym)
            .expect("tsrs Symbol for displayName");
        assert_eq!(ts_sym.name(), "displayName");

        let ngrs_compiler::expression_parser::ast::AST::PropertyRead(prop_read) = value_expr
        else {
            panic!("expected PropertyRead");
        };
        let expr_completions = ttc
            .get_expression_completions(ExpressionCompletionTarget::from(prop_read), &cmp_cls)
            .expect("expression completions on UserProfile");
        let mut comp_names: Vec<(String, CompletionKind)> = expr_completions
            .into_iter()
            .map(|c| (c.name, c.kind))
            .collect();
        comp_names.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            comp_names,
            vec![
                ("displayName".to_owned(), CompletionKind::Property),
                ("formatTag".to_owned(), CompletionKind::Method),
            ]
        );

        // 3. Global completions include both `#box` Reference and `@let greeting` LetDeclaration!
        let global_comp = ttc
            .get_global_completions(None, &cmp_cls, None)
            .expect("GlobalCompletion");
        assert_eq!(
            global_comp
                .template_context
                .get("box")
                .map(Completion::kind),
            Some(CompletionKind::Reference)
        );
        assert_eq!(
            global_comp
                .template_context
                .get("greeting")
                .map(Completion::kind),
            Some(CompletionKind::LetDeclaration)
        );
    }

    #[test]
    fn direct_inline_template_mapping_writable_signal_let_and_unexported_inline_tcb_work() {
        let inline_ts = concat!(
            "import { EventEmitter, WritableSignal } from '@angular/core';\n",
            "export class BoxDir {\n",
            "    value: string = '';\n",
            "    valueChange!: EventEmitter<string>;\n",
            "    num: number = 0;\n",
            "}\n",
            "const INLINE_TPL = '<div [num]=\"badNum\" [(value)]=\"sigLet\" [(value)]=\"plainLet\"></div>';\n",
            "class UnexportedCmp {\n",
            "    badNum: string = 'nope';\n",
            "    sigProp!: WritableSignal<string>;\n",
            "}\n",
        );
        let program = make_program(&[("/inline.ts", inline_ts)]);
        let box_cls = get_class(program, "/inline.ts", "BoxDir");
        let unexported_cls = get_class(program, "/inline.ts", "UnexportedCmp");
        let inline_sf = program.get_source_file("/inline.ts").unwrap();

        let tpl_lit_node = inline_sf
            .statements()
            .nodes()
            .iter()
            .copied()
            .find_map(|s| {
                let mut found = None;
                s.for_each_child(&mut |c| {
                    c.for_each_child(&mut |gc| {
                        if is_variable_declaration(gc)
                            && let Some(init) = gc.as_variable_declaration().initializer()
                            && is_string_literal(init)
                            && init.text().contains("[num]")
                        {
                            found = Some(init);
                            return true;
                        }
                        false
                    })
                });
                found
            })
            .expect("INLINE_TPL string literal");

        let reflector = TypeScriptReflectionHost::from_program(program);
        let local_meta = Rc::new(LocalMetadataRegistry::new());

        let mut box_inputs_map = IndexMap::new();
        box_inputs_map.insert(
            "value".to_owned(),
            MappedPropertyValue::Entry(InputMapping::new("value", "value", false, false, None)),
        );
        box_inputs_map.insert(
            "num".to_owned(),
            MappedPropertyValue::Entry(InputMapping::new("num", "num", false, false, None)),
        );
        let box_inputs = ClassPropertyMapping::from_mapped_object(box_inputs_map);
        let mut box_outputs_map = IndexMap::new();
        box_outputs_map.insert(
            "valueChange".to_owned(),
            MappedPropertyValue::Entry(InputOrOutput::new("valueChange", "valueChange", false)),
        );
        let box_tc_meta = extract_directive_type_check_meta(&box_cls, &box_inputs, &reflector);
        let mut box_meta =
            DirectiveMeta::new(Reference::new(box_cls.clone())).with_type_check_meta(box_tc_meta);
        box_meta.is_standalone = true;
        box_meta.selector = Some("div".to_owned());
        box_meta.inputs = box_inputs;
        box_meta.outputs = ClassPropertyMapping::from_mapped_object(box_outputs_map);
        local_meta.register_directive_metadata(box_meta);

        let mut cmp_meta = DirectiveMeta::new(Reference::new(unexported_cls.clone()));
        cmp_meta.is_component = true;
        cmp_meta.is_standalone = true;
        cmp_meta.selector = Some("unexported-cmp".to_owned());
        cmp_meta.imports = Some(vec![Reference::new(box_cls.clone())]);
        local_meta.register_directive_metadata(cmp_meta);

        let ref_emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy::new()),
            Box::new(RelativePathStrategy::new(
                TypeScriptReflectionHost::from_program(program),
            )),
        ]);
        let local_mod_reg = LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&local_meta),
            NullDtsScopeResolver,
            ReferenceEmitter::new(Vec::new()),
            None,
        );
        let standalone_reader = Rc::new(StandaloneComponentScopeReader::new(
            Rc::clone(&local_meta),
            &local_mod_reg,
            NullDtsScopeResolver,
        ));
        let scope_reader = CompoundComponentScopeReader::new(vec![
            Box::new(&local_mod_reg),
            Box::new(Rc::clone(&standalone_reader)),
        ]);
        let host_dir_resolver = HostDirectivesResolver::new(Rc::clone(&local_meta));
        let tc_scope_reg = TypeCheckScopeRegistry::new(
            &scope_reader,
            Rc::clone(&local_meta),
            &host_dir_resolver,
        );
        let ng_mod_index = NgModuleIndexImpl::new(Rc::clone(&local_meta), Rc::clone(&local_meta));

        let tpl_text =
            "@let sigLet = sigProp; @let plainLet = 'abc'; <div [num]=\"badNum\" [(value)]=\"sigLet\" [(value)]=\"plainLet\"></div>";
        let cmp_for_adapter = unexported_cls.clone();
        let tc_scope_ref = &tc_scope_reg;
        let adapter = move |sf: P<tsrs_ast::SourceFile>, ctx: &mut dyn TypeCheckContext| {
            if sf.file_name() != "/inline.ts" {
                return;
            }
            let scope =
                tc_scope_ref.get_type_check_scope(&Reference::new(cmp_for_adapter.clone()));
            let binder = scope.create_target_binder();
            let (parse_file, nodes, _) = parse_template_r3(tpl_text, "/inline.ts");
            ctx.add_directive(
                Reference::new(cmp_for_adapter.clone()),
                &binder,
                Vec::new(),
                Some(TemplateContext {
                    nodes: nodes.into(),
                    source_mapping: TemplateSourceMapping::Direct { node: tpl_lit_node },
                    file: parse_file,
                    parse_errors: None,
                    pipes: Arc::new(IndexMap::new()),
                    preserve_whitespaces: false,
                }),
                None,
                true,
            );
        };

        let driver = TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);
        let mut ttc = TemplateTypeCheckerImpl::with_type_check_config(
            program,
            driver,
            adapter,
            &TypeCheckConfig::strict(),
            &ref_emitter,
            &reflector,
            true,
            &NOOP_INCREMENTAL_BUILD,
            Rc::clone(&local_meta),
            Rc::clone(&local_meta),
            &ng_mod_index,
            &scope_reader,
            &tc_scope_reg,
            &NOOP_PERF_RECORDER,
        );

        // WholeProgram check on unexported component forces inline TCB into `/inline.ts`!
        let diags = ttc.get_diagnostics_for_file(inline_sf, OptimizeFor::WholeProgram);
        let ts_2322 = diags
            .iter()
            .find(|d| d.code == 2322)
            .expect("expected TS2322 from inline TCB on unexported component");
        assert_eq!(ts_2322.file_name.as_deref(), Some("/inline.ts"));
        assert_eq!(
            ts_2322.source_file.as_ref().map(|sf| sf.file_name()),
            Some("/inline.ts")
        );

        // `[(value)]="sigLet"` (WritableSignal) MUST NOT report NG8005, while `[(value)]="plainLet"` MUST report NG8005!
        let ng8005_diags: Vec<_> = diags
            .iter()
            .filter(|d| d.code == ng_error_code(ErrorCode::WriteToReadOnlyVariable))
            .collect();
        assert_eq!(
            ng8005_diags.len(),
            1,
            "only non-signal @let plainLet should trigger NG8005, got {ng8005_diags:#?}"
        );
        assert!(ng8005_diags[0].flatten_message().contains("plainLet"));

        // Verify `invalidate_class` + `get_potential_imports_for`
        ttc.invalidate_class(&unexported_cls);
        assert!(!ttc.get_diagnostics_for_component(&unexported_cls).is_empty());
        let potential_imports = ttc.get_potential_imports_for(
            &Reference::new(box_cls),
            unexported_cls.node,
            PotentialImportMode::Normal,
            None,
        );
        assert!(!potential_imports.is_empty());
        assert_eq!(potential_imports[0].symbol_name, "BoxDir");
    }
}
