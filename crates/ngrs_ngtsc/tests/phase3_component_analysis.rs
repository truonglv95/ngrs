//! End-to-end Phase 3 `.component.ts` analysis -> scope resolution -> Ivy JS codegen test.
//!
//! Exercises:
//! 1. `MockFileSystemPosix` + `NgtscCompilerHost::create_single_threaded_program` (`no_lib` +
//!    `single_threaded`) over an in-memory multi-file Angular TypeScript project
//! 2. `TypeScriptReflectionHost` inspecting `@Component`, `@Directive`, `@Pipe`, `@NgModule`
//!    decorators, class members, signal `input.required<T>()`, and constructor DI parameters
//! 3. `PartialEvaluator` statically evaluating decorator metadata objects including cross-file
//!    imported constants and array spreads
//! 4. `LocalMetadataRegistry` + `DtsMetadataReader` + `CompoundMetadataReader`
//! 5. `StandaloneComponentScopeReader`, `LocalModuleScopeRegistry`, `TypeCheckScopeRegistry`, and
//!    `SourceFileValidator`
//! 6. `ngrs_compiler` (`parse_template` + `R3TargetBinder` + `compile_component_from_metadata` +
//!    `JsEmitter`) producing Ivy `ɵɵdefineComponent` JavaScript output

use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::core::ViewEncapsulation;
use ngrs_compiler::output::output_ast::{self as o, Expression, Statement, StmtModifier};
use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput};
use ngrs_compiler::render3::view::api::{
    DeclarationListEmitMode, R3ComponentDeferMetadata, R3ComponentMetadata,
    R3ComponentTemplateMetadata, R3DirectiveDeps, R3DirectiveDependencyMetadata,
    R3DirectiveMetadata, R3HostMetadata, R3InputMetadata, R3LifecycleMetadata,
    R3PipeDependencyMetadata, R3TemplateDependencyMetadata,
};
use ngrs_compiler::render3::view::t2_api::{BoundTarget, Target, TargetBinder};
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
use ngrs_compiler::typecheck::api::{TcbDiagnosticBehavior, TypeCheckingConfig};
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};
use ngrs_compiler::{
    ConstantPool, JsEmitter, ParseTemplateOptions, R3Reference, compile_component_from_metadata,
    make_binding_parser, parse_template,
};
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileSystem, NgtscCompilerHost, PathManipulation, absolute_from,
    with_file_system,
};
use ngrs_ngtsc::imports::{
    AbsoluteModuleStrategy, ImportFlags, ImportedSymbolsTracker, LocalIdentifierStrategy,
    ModuleResolver, Reference, ReferenceEmitter, RelativePathStrategy,
    assert_successful_reference_emit,
};
use ngrs_ngtsc::metadata::{
    CompoundMetadataReader, CompoundMetadataRegistry, DirectiveMeta, DtsMetadataReader,
    HostDirectivesResolver, InputMapping, LocalMetadataRegistry, MetadataReader, MetadataRegistry,
    NgModuleMeta, PipeMeta, extract_directive_type_check_meta,
};
use ngrs_ngtsc::partial_evaluator::{PartialEvaluator, ResolvedValue, ResolvedValueMap};
use ngrs_ngtsc::reflection::{
    ClassDeclaration, Decorator, ReflectionHost, TypeScriptReflectionHost, TypeValueReference,
    filter_to_members_with_decorator, find_member, reflect_object_literal,
};
use ngrs_ngtsc::scope::{
    ComponentScopeKind, ComponentScopeReader, CompoundComponentScopeReader,
    LocalModuleScopeRegistry, MetadataDtsModuleScopeResolver, StandaloneComponentScopeReader,
    TypeCheckScopeRegistry,
};
use ngrs_ngtsc::validation::{
    SimpleTemplateUsageTracker, SourceFileValidator, try_parse_initializer_api,
};
use pretty_assertions::assert_eq;
use tsrs_compiler::Program;
use tsrs_core::tspath::ComparePathsOptions;
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate};
use tsrs_tsoptions::new_parsed_command_line;

const ANGULAR_CORE_DTS: &str = r"
export declare function Component(meta: any): ClassDecorator;
export declare function Directive(meta?: any): ClassDecorator;
export declare function Pipe(meta: any): ClassDecorator;
export declare function NgModule(meta?: any): ClassDecorator;
export declare function Input(alias?: string): PropertyDecorator;
export declare function Output(alias?: string): PropertyDecorator;
export declare function Inject(token: any): ParameterDecorator;
export declare function Optional(): ParameterDecorator;
export declare class InjectionToken<T> {
    constructor(desc: string);
}
export declare const input: {
    <T>(initial?: T): () => T;
    required<T>(opts?: { alias?: string }): () => T;
};
export declare function output<T = void>(): any;

export type ɵɵDirectiveDeclaration<
    T,
    Selector,
    ExportAs,
    InputMap,
    OutputMap,
    QueryFields,
    NgContentSelectors = never,
    IsStandalone = false,
    HostDirectives = never
> = unknown;

export type ɵɵComponentDeclaration<
    T,
    Selector,
    ExportAs,
    InputMap,
    OutputMap,
    QueryFields,
    NgContentSelectors,
    IsStandalone = false,
    HostDirectives = never
> = unknown;

export type ɵɵPipeDeclaration<T, Name, IsStandalone = false> = unknown;
export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = unknown;
";

const UI_KIT_DTS: &str = r#"
import * as i0 from '@angular/core';

export declare class BadgeDirective {
    badgeLevel: string;
    static ɵdir: i0.ɵɵDirectiveDeclaration<
        BadgeDirective,
        "[uiBadge]",
        ["uiBadge"],
        { "badgeLevel": { "alias": "uiBadge", "required": false } },
        {},
        never,
        never,
        true
    >;
}

export declare class TitleCasePipe {
    static ɵpipe: i0.ɵɵPipeDeclaration<TitleCasePipe, "titleCase", true>;
}

export declare class UiKitModule {
    static ɵmod: i0.ɵɵNgModuleDeclaration<
        UiKitModule,
        never,
        [typeof BadgeDirective, typeof TitleCasePipe],
        [typeof BadgeDirective, typeof TitleCasePipe]
    >;
}
"#;

const CONSTANTS_TS: &str = r"
import { BadgeDirective, TitleCasePipe } from 'ui-kit';

export const APP_SELECTOR = 'app-dashboard';
export const EXTRA_STANDALONE_IMPORTS = [BadgeDirective, TitleCasePipe];
export const CARD_STYLES = ['.card { border: 1px solid navy; }'];
";

const THEME_SERVICE_TS: &str = r"
import { InjectionToken } from '@angular/core';

export const API_BASE_URL = new InjectionToken<string>('API_BASE_URL');

export class ThemeService {
    primary = '#003366';
}
";

const HIGHLIGHT_DIRECTIVE_TS: &str = r"
import { Directive, Input, Output, output } from '@angular/core';

@Directive({
    selector: '[appHighlight]',
    standalone: true,
    exportAs: 'hl',
})
export class HighlightDirective {
    @Input('appHighlight') color = 'yellow';
    @Output() highlighted = output<string>();
}
";

const SHARED_MODULE_TS: &str = r"
import { Component, Input, NgModule, Pipe } from '@angular/core';
import { UiKitModule } from 'ui-kit';
import { HighlightDirective } from './highlight.directive';

@Component({
    selector: 'legacy-banner',
    standalone: false,
    template: `<div class='banner' [appHighlight]='bannerTone'>{{ label | titleCase }}</div>`,
})
export class LegacyBannerComponent {
    @Input() label = '';
    bannerTone = 'cyan';
}

@Pipe({
    name: 'exclaim',
    standalone: false,
})
export class ExclaimPipe {}

@NgModule({
    declarations: [LegacyBannerComponent, ExclaimPipe],
    imports: [HighlightDirective, UiKitModule],
    exports: [LegacyBannerComponent, ExclaimPipe, HighlightDirective, UiKitModule],
})
export class SharedModule {}
";

const APP_COMPONENT_TS: &str = r#"
import { Component, Inject, Input, Optional, input } from '@angular/core';
import { APP_SELECTOR, CARD_STYLES, EXTRA_STANDALONE_IMPORTS } from './constants';
import { HighlightDirective } from './highlight.directive';
import { SharedModule } from './shared.module';
import { API_BASE_URL, ThemeService } from './theme.service';

@Component({
    selector: APP_SELECTOR,
    standalone: true,
    imports: [HighlightDirective, SharedModule, ...EXTRA_STANDALONE_IMPORTS],
    styles: [...CARD_STYLES],
    template: `<section class="card" [appHighlight]="accentColor" #hlRef="hl"><h1 [uiBadge]="'pro'">{{ title() | titleCase | exclaim }}</h1><legacy-banner [label]="bannerLabel"></legacy-banner></section>`,
})
export class AppComponent {
    readonly title = input.required<string>();
    @Input() accentColor = 'gold';
    bannerLabel = 'Welcome';

    constructor(
        private readonly theme: ThemeService,
        @Optional() @Inject(API_BASE_URL) readonly apiUrl: string | null,
    ) {}
}
"#;

const TSCONFIG_JSON: &str = r#"{
    "compilerOptions": {
        "target": "es2022",
        "module": "esnext",
        "moduleResolution": "bundler",
        "experimentalDecorators": true,
        "strict": true,
        "noLib": true
    },
    "files": [
        "src/constants.ts",
        "src/theme.service.ts",
        "src/highlight.directive.ts",
        "src/shared.module.ts",
        "src/app.component.ts"
    ]
}"#;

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

fn find_ng_decorator<'a>(decorators: &'a [Decorator], name: &str) -> &'a Decorator {
    decorators
        .iter()
        .find(|d| {
            d.import
                .as_ref()
                .is_some_and(|imp| imp.from == "@angular/core" && imp.name == name)
        })
        .unwrap_or_else(|| panic!("missing @{name} decorator from @angular/core"))
}

fn evaluate_decorator_map(
    evaluator: &PartialEvaluator<'_, TypeScriptReflectionHost<'_>>,
    decorator: &Decorator,
) -> ResolvedValueMap {
    let args = decorator
        .args
        .as_ref()
        .expect("decorator should be invoked");
    assert_eq!(args.len(), 1);
    evaluator
        .evaluate(args[0])
        .into_map()
        .expect("decorator metadata should evaluate to a static object map")
}

fn extract_class_refs(value: Option<&ResolvedValue>) -> Vec<Reference<ClassDeclaration>> {
    let Some(ResolvedValue::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let raw_ref = item
                .as_reference()
                .unwrap_or_else(|| panic!("expected class Reference, got {item:?}"));
            let cls = ClassDeclaration::try_from_node(raw_ref.node)
                .expect("reference should point to a ClassDeclaration");
            let mut typed = if raw_ref.is_ambient {
                Reference::ambient(cls)
            } else {
                Reference::with_owning_module(cls, raw_ref.best_guess_owning_module.clone())
            };
            for &id in raw_ref.identifiers() {
                typed.add_identifier(id);
            }
            if let Some(alias) = raw_ref.alias() {
                typed = typed.clone_with_alias(alias.clone());
            }
            typed
        })
        .collect()
}

fn dummy_source_span(file_path: &str) -> ParseSourceSpan {
    let sf = Arc::new(ParseSourceFile::new("", file_path));
    let loc = ParseLocation::new(sf, 0, 0, 0);
    ParseSourceSpan::new(loc.clone(), loc)
}

#[test]
fn end_to_end_component_ts_analysis_scope_resolution_and_ivy_codegen() {
    // -------------------------------------------------------------------------
    // 1. Load multi-file Angular project in MockFileSystemPosix + NgtscCompilerHost
    // -------------------------------------------------------------------------
    let mock_fs = Arc::new(
        MockFileSystemPosix::with_files(
            true,
            [
                ("/project/tsconfig.json", TSCONFIG_JSON),
                (
                    "/project/node_modules/@angular/core/index.d.ts",
                    ANGULAR_CORE_DTS,
                ),
                ("/project/node_modules/ui-kit/index.d.ts", UI_KIT_DTS),
                ("/project/src/constants.ts", CONSTANTS_TS),
                ("/project/src/theme.service.ts", THEME_SERVICE_TS),
                ("/project/src/highlight.directive.ts", HIGHLIGHT_DIRECTIVE_TS),
                ("/project/src/shared.module.ts", SHARED_MODULE_TS),
                ("/project/src/app.component.ts", APP_COMPONENT_TS),
            ],
        )
        .expect("in-memory MockFileSystemPosix setup"),
    );
    mock_fs.chdir(&AbsoluteFsPath::new_unchecked("/project"));
    let fs: Arc<dyn FileSystem> = mock_fs;

    with_file_system(Arc::clone(&fs), || {
        let host_opts = CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        };
        let ng_host = NgtscCompilerHost::new(Arc::clone(&fs), host_opts.clone());

        let tsconfig_text = fs
            .read_file(&absolute_from("/project/tsconfig.json"))
            .expect("tsconfig.json");
        let parsed_tsconfig =
            ng_host.parse_tsconfig_json("/project/tsconfig.json", &tsconfig_text);
        assert!(
            parsed_tsconfig.errors.is_empty(),
            "unexpected tsconfig errors: {:?}",
            parsed_tsconfig.errors
        );

        // Enforce mandatory single-threaded + no_lib options on CompilerOptions AND ProgramOptions.
        let cmd = P::new(new_parsed_command_line(
            P::new(host_opts),
            vec![
                "/project/src/constants.ts".to_owned(),
                "/project/src/theme.service.ts".to_owned(),
                "/project/src/highlight.directive.ts".to_owned(),
                "/project/src/shared.module.ts".to_owned(),
                "/project/src/app.component.ts".to_owned(),
            ],
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: "/project".to_owned(),
            },
        ));

        let program = ng_host.create_single_threaded_program(cmd);

        // ---------------------------------------------------------------------
        // 2. Reflection over decorators, members, signal inputs, and DI params
        // ---------------------------------------------------------------------
        let reflection_host = TypeScriptReflectionHost::from_program(program);
        let imported_tracker = ImportedSymbolsTracker::new();

        let highlight_cls = get_class(
            program,
            "/project/src/highlight.directive.ts",
            "HighlightDirective",
        );
        let banner_cls = get_class(
            program,
            "/project/src/shared.module.ts",
            "LegacyBannerComponent",
        );
        let exclaim_cls = get_class(program, "/project/src/shared.module.ts", "ExclaimPipe");
        let shared_mod_cls = get_class(program, "/project/src/shared.module.ts", "SharedModule");
        let app_cls = get_class(program, "/project/src/app.component.ts", "AppComponent");
        let badge_dts_cls = get_class(
            program,
            "/project/node_modules/ui-kit/index.d.ts",
            "BadgeDirective",
        );
        let title_pipe_dts_cls = get_class(
            program,
            "/project/node_modules/ui-kit/index.d.ts",
            "TitleCasePipe",
        );

        // Verify constructor DI reflection on AppComponent
        let ctor_params = reflection_host
            .get_constructor_parameters(&app_cls)
            .expect("AppComponent constructor parameters");
        assert_eq!(ctor_params.len(), 2);
        assert_eq!(ctor_params[0].name.as_deref(), Some("theme"));
        match &ctor_params[0].type_value_reference {
            TypeValueReference::Imported {
                module_name,
                imported_name,
                ..
            } => {
                assert_eq!(module_name, "./theme.service");
                assert_eq!(imported_name, "ThemeService");
            }
            other => panic!("expected Imported ThemeService DI ref, got {other:?}"),
        }
        assert_eq!(ctor_params[1].name.as_deref(), Some("apiUrl"));
        let param1_decs = ctor_params[1]
            .decorators
            .as_ref()
            .expect("@Optional and @Inject decorators");
        assert_eq!(
            param1_decs
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Optional", "Inject"]
        );

        // Inspect AppComponent members: signal `input.required<string>()` + `@Input() accentColor`
        let app_members = reflection_host.get_members_of_class(&app_cls);
        let title_member = find_member(&app_members, "title", false).expect("title signal input");
        let title_init = title_member.value.expect("title initializer");
        let parsed_init_api = try_parse_initializer_api(
            &[ngrs_ngtsc::validation::INPUT_INITIALIZER_FN],
            title_init,
            &reflection_host,
            &imported_tracker,
        )
        .expect("should recognize input.required<string>() initializer");
        assert!(parsed_init_api.is_required);

        let decorated_app_inputs =
            filter_to_members_with_decorator(&app_members, "Input", Some("@angular/core"));
        assert_eq!(decorated_app_inputs.len(), 1);
        assert_eq!(decorated_app_inputs[0].member.name, "accentColor");

        // ---------------------------------------------------------------------
        // 3. Statically evaluate decorators via PartialEvaluator
        // ---------------------------------------------------------------------
        let evaluator = PartialEvaluator::new(&reflection_host, None);

        // 3a. HighlightDirective (`@Directive`)
        let hl_decs = reflection_host
            .get_decorators_of_declaration(highlight_cls.node)
            .expect("HighlightDirective decorators");
        let hl_dec = find_ng_decorator(&hl_decs, "Directive");
        let hl_map = evaluate_decorator_map(&evaluator, hl_dec);
        assert_eq!(
            hl_map.get("selector").and_then(ResolvedValue::as_string),
            Some("[appHighlight]")
        );
        assert_eq!(
            hl_map.get("standalone").and_then(ResolvedValue::as_bool),
            Some(true)
        );
        assert_eq!(
            hl_map.get("exportAs").and_then(ResolvedValue::as_string),
            Some("hl")
        );

        let hl_members = reflection_host.get_members_of_class(&highlight_cls);
        let hl_inputs =
            filter_to_members_with_decorator(&hl_members, "Input", Some("@angular/core"));
        assert_eq!(hl_inputs.len(), 1);
        let hl_alias = evaluator
            .evaluate(hl_inputs[0].decorators[0].args.as_ref().unwrap()[0])
            .into_string()
            .expect("HighlightDirective @Input alias");
        assert_eq!(hl_alias, "appHighlight");

        let hl_outputs =
            filter_to_members_with_decorator(&hl_members, "Output", Some("@angular/core"));
        assert_eq!(hl_outputs.len(), 1);
        assert_eq!(hl_outputs[0].member.name, "highlighted");

        // 3b. LegacyBannerComponent, ExclaimPipe, SharedModule
        let banner_decs = reflection_host
            .get_decorators_of_declaration(banner_cls.node)
            .expect("LegacyBannerComponent decorators");
        let banner_dec = find_ng_decorator(&banner_decs, "Component");
        let banner_map = evaluate_decorator_map(&evaluator, banner_dec);
        let banner_template_str = banner_map
            .get("template")
            .and_then(ResolvedValue::as_string)
            .expect("banner template")
            .to_owned();

        let pipe_decs = reflection_host
            .get_decorators_of_declaration(exclaim_cls.node)
            .expect("ExclaimPipe decorators");
        let pipe_dec = find_ng_decorator(&pipe_decs, "Pipe");
        let pipe_map = evaluate_decorator_map(&evaluator, pipe_dec);
        let exclaim_name = pipe_map
            .get("name")
            .and_then(ResolvedValue::as_string)
            .expect("pipe name")
            .to_owned();
        assert_eq!(exclaim_name, "exclaim");

        let mod_decs = reflection_host
            .get_decorators_of_declaration(shared_mod_cls.node)
            .expect("SharedModule decorators");
        let mod_dec = find_ng_decorator(&mod_decs, "NgModule");
        let mod_map = evaluate_decorator_map(&evaluator, mod_dec);

        // 3c. AppComponent (`@Component` with imported `APP_SELECTOR`, `...EXTRA_STANDALONE_IMPORTS`, `...CARD_STYLES`)
        let app_decs = reflection_host
            .get_decorators_of_declaration(app_cls.node)
            .expect("AppComponent decorators");
        let app_dec = find_ng_decorator(&app_decs, "Component");
        let raw_app_obj = app_dec.args.as_ref().unwrap()[0];
        let raw_app_props = reflect_object_literal(raw_app_obj);
        let app_map = evaluate_decorator_map(&evaluator, app_dec);

        let app_selector = app_map
            .get("selector")
            .and_then(ResolvedValue::as_string)
            .expect("evaluated APP_SELECTOR")
            .to_owned();
        assert_eq!(app_selector, "app-dashboard");
        assert_eq!(
            app_map.get("standalone").and_then(ResolvedValue::as_bool),
            Some(true)
        );

        let app_styles: Vec<String> = app_map
            .get("styles")
            .and_then(ResolvedValue::as_array)
            .expect("evaluated spread styles")
            .iter()
            .map(|v| v.as_string().expect("style string").to_owned())
            .collect();
        assert_eq!(app_styles, vec![".card { border: 1px solid navy; }"]);

        let app_template_str = app_map
            .get("template")
            .and_then(ResolvedValue::as_string)
            .expect("evaluated AppComponent template")
            .to_owned();

        let app_imports = extract_class_refs(app_map.get("imports"));
        assert_eq!(
            app_imports
                .iter()
                .map(|r| r.node.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "HighlightDirective",
                "SharedModule",
                "BadgeDirective",
                "TitleCasePipe"
            ]
        );

        // ---------------------------------------------------------------------
        // 4. Populate LocalMetadataRegistry + read external .d.ts via DtsMetadataReader
        // ---------------------------------------------------------------------
        let dts_reader = Rc::new(DtsMetadataReader::new(TypeScriptReflectionHost::from_program(
            program,
        )));

        // Verify direct `.d.ts` Ivy metadata extraction on BadgeDirective (`ɵdir`) & TitleCasePipe (`ɵpipe`)
        let badge_dts_meta = dts_reader
            .get_directive_metadata(&Reference::new(badge_dts_cls))
            .expect("BadgeDirective ɵdir metadata from .d.ts");
        assert_eq!(badge_dts_meta.selector.as_deref(), Some("[uiBadge]"));
        assert!(badge_dts_meta.is_standalone);
        assert!(badge_dts_meta.inputs.has_binding_property_name("uiBadge"));

        let title_pipe_dts_meta = dts_reader
            .get_pipe_metadata(&Reference::new(title_pipe_dts_cls))
            .expect("TitleCasePipe ɵpipe metadata from .d.ts");
        assert_eq!(title_pipe_dts_meta.name.as_deref(), Some("titleCase"));
        assert!(title_pipe_dts_meta.is_standalone);

        let local_meta = Rc::new(LocalMetadataRegistry::new());
        let full_meta_reader = Rc::new(CompoundMetadataReader::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&dts_reader)),
        ]));
        let dts_scope_resolver = Rc::new(MetadataDtsModuleScopeResolver::new(
            Rc::clone(&dts_reader),
            None,
        ));

        let module_resolver = ModuleResolver::from_program(program);
        let ref_emitter = Rc::new(ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy),
            Box::new(AbsoluteModuleStrategy::new(
                program,
                module_resolver,
                TypeScriptReflectionHost::from_program(program),
            )),
            Box::new(RelativePathStrategy::new(TypeScriptReflectionHost::from_program(
                program,
            ))),
        ]));

        let local_scope_reg = Rc::new(LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_meta_reader),
            Rc::clone(&dts_scope_resolver),
            Rc::clone(&ref_emitter),
            None,
        ));
        let compound_registry = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&local_scope_reg)),
        ]);

        // Register HighlightDirective
        let mut hl_meta = DirectiveMeta::new(Reference::new(highlight_cls.clone()));
        hl_meta.selector = hl_map
            .get("selector")
            .and_then(ResolvedValue::as_string)
            .map(str::to_owned);
        hl_meta.is_standalone = hl_map
            .get("standalone")
            .and_then(ResolvedValue::as_bool)
            .unwrap_or(false);
        hl_meta.export_as = hl_map
            .get("exportAs")
            .and_then(ResolvedValue::as_string)
            .map(|s| vec![s.to_owned()]);
        hl_meta.inputs = ClassPropertyMapping::from_entries([(
            "color".to_owned(),
            InputMapping::new("color", hl_alias, false, false, None),
        )]);
        hl_meta.outputs = ClassPropertyMapping::from_entries([(
            "highlighted".to_owned(),
            InputOrOutput {
                class_property_name: "highlighted".to_owned(),
                binding_property_name: "highlighted".to_owned(),
                is_signal: true,
            },
        )]);
        let hl_tc = extract_directive_type_check_meta(&highlight_cls, &hl_meta.inputs, &reflection_host);
        hl_meta = hl_meta.with_type_check_meta(hl_tc);
        compound_registry.register_directive_metadata(hl_meta);

        // Register LegacyBannerComponent (non-standalone, declared in SharedModule)
        let mut banner_meta = DirectiveMeta::new(Reference::new(banner_cls.clone()));
        banner_meta.is_component = true;
        banner_meta.is_standalone = false;
        banner_meta.selector = banner_map
            .get("selector")
            .and_then(ResolvedValue::as_string)
            .map(str::to_owned);
        banner_meta.inputs = ClassPropertyMapping::from_entries([(
            "label".to_owned(),
            InputMapping::new("label", "label", false, false, None),
        )]);
        compound_registry.register_directive_metadata(banner_meta);

        // Register ExclaimPipe (non-standalone, declared in SharedModule)
        let mut exclaim_meta = PipeMeta::new(Reference::new(exclaim_cls), Some(exclaim_name));
        exclaim_meta.is_standalone = false;
        compound_registry.register_pipe_metadata(exclaim_meta);

        // Register SharedModule
        let mut shared_mod_meta = NgModuleMeta::new(Reference::new(shared_mod_cls));
        shared_mod_meta.declarations = extract_class_refs(mod_map.get("declarations"));
        shared_mod_meta.imports = extract_class_refs(mod_map.get("imports"));
        shared_mod_meta.exports = extract_class_refs(mod_map.get("exports"));
        compound_registry.register_ng_module_metadata(shared_mod_meta);

        // Register AppComponent (standalone)
        let mut app_meta = DirectiveMeta::new(Reference::new(app_cls.clone()));
        app_meta.is_component = true;
        app_meta.is_standalone = true;
        app_meta.selector = Some(app_selector.clone());
        app_meta.inputs = ClassPropertyMapping::from_entries([
            (
                "title".to_owned(),
                InputMapping::new("title", "title", true, true, None),
            ),
            (
                "accentColor".to_owned(),
                InputMapping::new("accentColor", "accentColor", false, false, None),
            ),
        ]);
        app_meta.raw_imports = raw_app_props.get("imports").copied();
        app_meta.imports = Some(app_imports);
        let app_tc = extract_directive_type_check_meta(&app_cls, &app_meta.inputs, &reflection_host);
        app_meta = app_meta.with_type_check_meta(app_tc);
        compound_registry.register_directive_metadata(app_meta.clone());

        // ---------------------------------------------------------------------
        // 5. Resolve component scopes (both Standalone AND NgModule!)
        // ---------------------------------------------------------------------
        let standalone_scope_reader = Rc::new(StandaloneComponentScopeReader::new(
            Rc::clone(&full_meta_reader),
            local_scope_reg.as_ref(),
            Rc::clone(&dts_scope_resolver),
        ));
        let compound_scope_reader = CompoundComponentScopeReader::new(vec![
            Box::new(Rc::clone(&local_scope_reg)),
            Box::new(Rc::clone(&standalone_scope_reader)),
        ]);

        // Verify NgModule scope on LegacyBannerComponent via LocalModuleScopeRegistry
        let banner_scope = compound_scope_reader
            .get_scope_for_component(&banner_cls)
            .expect("LegacyBannerComponent NgModule scope");
        assert_eq!(banner_scope.kind(), ComponentScopeKind::NgModule);
        assert!(!banner_scope.is_poisoned());

        // Verify Standalone scope on AppComponent via StandaloneComponentScopeReader
        let app_scope = compound_scope_reader
            .get_scope_for_component(&app_cls)
            .expect("AppComponent Standalone scope");
        assert_eq!(app_scope.kind(), ComponentScopeKind::Standalone);
        assert!(!app_scope.is_poisoned());

        let host_dir_resolver = HostDirectivesResolver::new(Rc::clone(&full_meta_reader));
        let tc_scope_registry = TypeCheckScopeRegistry::new(
            &compound_scope_reader,
            Rc::clone(&full_meta_reader),
            &host_dir_resolver,
        );

        // Also verify LegacyBannerComponent's NgModule TypeCheckScope binds HighlightDirective + TitleCasePipe
        let banner_tc_scope =
            tc_scope_registry.get_type_check_scope(&Reference::new(banner_cls.clone()));
        assert!(!banner_tc_scope.is_poisoned);
        let parsed_banner_tpl = parse_template(
            &banner_template_str,
            "/project/src/shared.module.ts",
            ParseTemplateOptions::default(),
        );
        assert!(parsed_banner_tpl.errors.is_none());
        let banner_binder = banner_tc_scope.create_target_binder();
        let bound_banner = banner_binder.bind(Target {
            template: Some(parsed_banner_tpl.nodes.into()),
            host: None,
        });
        assert_eq!(
            bound_banner
                .get_used_directives()
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            vec!["HighlightDirective"]
        );
        assert_eq!(bound_banner.get_used_pipes(), vec!["titleCase"]);

        // ---------------------------------------------------------------------
        // 6. Bind AppComponent template -> compile_component_from_metadata -> JsEmitter
        // ---------------------------------------------------------------------
        let app_tc_scope = tc_scope_registry.get_type_check_scope(&Reference::new(app_cls.clone()));
        assert!(!app_tc_scope.is_poisoned);
        assert!(app_tc_scope.pipes.contains_key("titleCase"));
        assert!(app_tc_scope.pipes.contains_key("exclaim"));

        let parsed_app_tpl = parse_template(
            &app_template_str,
            "/project/src/app.component.ts",
            ParseTemplateOptions::default(),
        );
        assert!(
            parsed_app_tpl.errors.is_none(),
            "unexpected template parse errors: {:?}",
            parsed_app_tpl.errors
        );

        let app_binder: R3TargetBinder<'_, DirectiveMeta> = app_tc_scope.create_target_binder();
        let bound_app = app_binder.bind(Target {
            template: Some(parsed_app_tpl.nodes.clone().into()),
            host: None,
        });

        let used_directives = bound_app.get_used_directives();
        let used_pipes = bound_app.get_used_pipes();
        assert_eq!(
            used_directives
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "HighlightDirective",
                "BadgeDirective",
                "LegacyBannerComponent"
            ]
        );
        assert_eq!(used_pipes, vec!["exclaim", "titleCase"]);

        // Validate `/project/src/app.component.ts` with SourceFileValidator + SimpleTemplateUsageTracker
        let app_sf = program
            .get_source_file("/project/src/app.component.ts")
            .expect("app.component.ts");
        let usage_tracker = SimpleTemplateUsageTracker::new(Rc::clone(&local_meta));
        let used_pipe_metas: Vec<PipeMeta> = used_pipes
            .iter()
            .filter_map(|p| app_tc_scope.pipes.get(p).cloned())
            .collect();
        usage_tracker.record_component_usage(
            app_cls.clone(),
            used_directives.clone(),
            used_pipes.clone(),
        );
        let validator = SourceFileValidator::new(
            &reflection_host,
            &imported_tracker,
            &usage_tracker,
            TypeCheckingConfig {
                unused_standalone_imports: TcbDiagnosticBehavior::Error,
                ..TypeCheckingConfig::default()
            },
        );
        assert_eq!(validator.get_diagnostics_for_file(app_sf), None);

        // Convert bound template dependencies into R3TemplateDependencyMetadata using ReferenceEmitter
        let emit_class_expr = |cls_ref: &Reference<ClassDeclaration>| -> Expression {
            let node_ref = cls_ref.to_erased();
            let emitted = assert_successful_reference_emit(
                ref_emitter.emit(&node_ref, app_sf, ImportFlags::NONE),
                cls_ref.node.node,
                "dependency",
            )
            .expect("ReferenceEmitter should emit dependency reference");
            match emitted.expression {
                Expression::WrappedNode(_) => o::variable(cls_ref.node.name.clone()),
                other => other,
            }
        };

        let mut declarations: Vec<R3TemplateDependencyMetadata> = Vec::new();
        for dir in &used_directives {
            declarations.push(R3TemplateDependencyMetadata::Directive(
                R3DirectiveDependencyMetadata {
                    r#type: emit_class_expr(&dir.r#ref),
                    selector: dir.selector.clone().expect("matched directive selector"),
                    inputs: dir
                        .inputs
                        .iter()
                        .map(|i| i.binding_property_name.clone())
                        .collect(),
                    outputs: dir
                        .outputs
                        .iter()
                        .map(|o| o.binding_property_name.clone())
                        .collect(),
                    export_as: dir.export_as.clone(),
                    is_component: dir.is_component,
                },
            ));
        }
        for pipe in &used_pipe_metas {
            declarations.push(R3TemplateDependencyMetadata::Pipe(
                R3PipeDependencyMetadata {
                    r#type: emit_class_expr(&pipe.r#ref),
                    name: pipe.name.clone().expect("pipe name"),
                },
            ));
        }

        let app_type_expr = o::variable("AppComponent");
        let r3_inputs: IndexMap<String, R3InputMetadata> = app_meta
            .inputs
            .iter()
            .map(|entry| {
                (
                    entry.class_property_name.clone(),
                    R3InputMetadata {
                        class_property_name: entry.class_property_name.clone(),
                        binding_property_name: entry.binding_property_name.clone(),
                        required: entry.required,
                        is_signal: entry.is_signal,
                        transform_function: None,
                    },
                )
            })
            .collect();

        let r3_cmp_meta = R3ComponentMetadata {
            directive: R3DirectiveMetadata {
                name: "AppComponent".to_owned(),
                r#type: R3Reference {
                    value: app_type_expr.clone(),
                    r#type: app_type_expr,
                },
                type_argument_count: 0,
                type_source_span: dummy_source_span("/project/src/app.component.ts"),
                deps: R3DirectiveDeps::None,
                selector: Some(app_selector),
                queries: Vec::new(),
                view_queries: Vec::new(),
                host: R3HostMetadata::default(),
                lifecycle: R3LifecycleMetadata::default(),
                inputs: r3_inputs,
                outputs: IndexMap::new(),
                uses_inheritance: false,
                control_create: None,
                export_as: None,
                providers: None,
                is_standalone: true,
                host_directives: None,
                legacy_optional_chaining: false,
                enable_css_var_namespacing: false,
            },
            template: R3ComponentTemplateMetadata {
                nodes: parsed_app_tpl.nodes.into(),
                ng_content_selectors: parsed_app_tpl.ng_content_selectors,
                preserve_whitespaces: Some(false),
            },
            declarations,
            defer: R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() },
            declaration_list_emit_mode: DeclarationListEmitMode::Direct,
            styles: app_styles,
            external_styles: None,
            encapsulation: ViewEncapsulation::Emulated,
            animations: None,
            view_providers: None,
            relative_context_file_path: "src/app.component.ts".to_owned(),
            i18n_use_external_ids: true,
            change_detection: None,
            relative_template_path: None,
            has_directive_dependencies: !used_directives.is_empty(),
            raw_imports: None,
            foreign_imports: None,
            enable_template_source_locations: Some(false),
        };

        let mut constant_pool = ConstantPool::default();
        let mut binding_parser = make_binding_parser();
        let compiled = compile_component_from_metadata(
            &r3_cmp_meta,
            &mut constant_pool,
            &mut binding_parser,
        );

        let mut all_stmts: Vec<Statement> = constant_pool.statements;
        all_stmts.extend(compiled.statements);
        all_stmts.push(Statement::DeclareVar(o::DeclareVarStmt::new(
            "AppComponent_ɵcmp",
            Some(compiled.expression),
            None,
            StmtModifier::Final,
            None,
            Vec::new(),
        )));

        let js_code = JsEmitter::new().emit_statements(&all_stmts);

        // Verify emitted Ivy JavaScript codegen!
        // - `HighlightDirective` is already imported in `app.component.ts`, so `LocalIdentifierStrategy`
        //   reuses the local identifier `HighlightDirective` directly.
        // - `BadgeDirective` and `TitleCasePipe` come from `EXTRA_STANDALONE_IMPORTS` in `constants.ts`
        //   (owned by `'ui-kit'`), so `AbsoluteModuleStrategy` emits `import * as i1 from 'ui-kit';`.
        // - `LegacyBannerComponent` and `ExclaimPipe` come from `SharedModule` in `./shared.module.ts`,
        //   so `RelativePathStrategy` emits `import * as i2 from './shared.module';`.
        assert!(
            js_code.contains("import * as i0 from '@angular/core';"),
            "missing @angular/core namespace import in:\n{js_code}"
        );
        assert!(
            js_code.contains("import * as i1 from 'ui-kit';"),
            "missing ui-kit external .d.ts auto-import in:\n{js_code}"
        );
        assert!(
            js_code.contains("import * as i2 from './shared.module';"),
            "missing ./shared.module auto-import in:\n{js_code}"
        );
        assert!(
            js_code.contains("ɵɵdefineComponent"),
            "missing ɵɵdefineComponent in:\n{js_code}"
        );
        assert!(
            js_code.contains("selectors: [['app-dashboard']]")
                || js_code.contains("selectors: [[\"app-dashboard\"]]"),
            "missing evaluated selector in:\n{js_code}"
        );
        assert!(
            js_code.contains("inputs: {title: [1, 'title'], accentColor: 'accentColor'}"),
            "missing signal + decorator input metadata in:\n{js_code}"
        );
        assert!(
            js_code.contains(".card[_ngcontent-%COMP%]"),
            "missing emulated ShadowCss style encapsulation in:\n{js_code}"
        );
        assert!(
            js_code.contains("ɵɵproperty('appHighlight'")
                || js_code.contains("ɵɵproperty(\"appHighlight\""),
            "missing [appHighlight] property instruction in:\n{js_code}"
        );
        assert!(
            js_code.contains("ɵɵproperty('uiBadge'") || js_code.contains("ɵɵproperty(\"uiBadge\""),
            "missing [uiBadge] property instruction in:\n{js_code}"
        );
        assert!(
            js_code.contains("ɵɵpipe(") && js_code.contains("'titleCase'") && js_code.contains("'exclaim'"),
            "missing titleCase and exclaim pipe instructions in:\n{js_code}"
        );
        assert!(
            js_code.contains("dependencies: [HighlightDirective, i1.BadgeDirective, i2.LegacyBannerComponent, i2.ExclaimPipe, i1.TitleCasePipe]"),
            "missing or unexpected dependencies array in:\n{js_code}"
        );
    });
}
