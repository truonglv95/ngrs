//! End-to-end multi-file `NgCompiler` compilation tests across Full, Partial (Library),
//! Diagnostics, and Incremental compilation modes!
//!
//! Exercises the complete `NgCompiler` pipeline over realistic multi-file Angular projects in
//! `MockFileSystemPosix`:
//! 1. **Full Compilation Mode**: Standalone `@Component`, `@Directive`, `@Pipe`, `@Injectable`,
//!    `@NgModule` + non-standalone `@Component`, external `templateUrl` & `styleUrl` with scoped
//!    CSS (`[_ngcontent-%COMP%]`), `@if` / `@for` control flow (`ɵɵconditional`,
//!    `ɵɵrepeaterCreate`), signal `input()`, constructor DI, TypeScript decorator stripping, and
//!    `.d.ts` static Ivy declaration emission (`static ɵcmp`, `static ɵdir`, `static ɵpipe`,
//!    `static ɵmod`, `static ɵinj`, `static ɵprov`, `static ɵfac`).
//! 2. **Partial Library Compilation Mode (`CompilationMode::Partial`)**: Linker declaration
//!    emission (`ɵɵngDeclareComponent`, `ɵɵngDeclareDirective`, `ɵɵngDeclarePipe`,
//!    `ɵɵngDeclareInjectable`, `ɵɵngDeclareNgModule`, `ɵɵngDeclareInjector`, `ɵɵngDeclareFactory`).
//! 3. **Diagnostics Verification**: Angular `ErrorCode` reporting (`NG6008` standalone component in
//!    `@NgModule.declarations`, `NG2008` missing external `templateUrl`, `NG2012` invalid
//!    `@Component.imports`, `NG2010` `imports` on non-standalone `@Component`, `NG2001` missing
//!    template, `NG8110` illegal signal `input()` call site, and `NG8113` unused standalone import).

use std::path::Path;
use std::sync::Arc;

use indexmap::IndexSet;
use ngrs_ngtsc::core::{
    CompilationTicket, NgCompiler, NgCompilerHost, NgCompilerOptions,
    incremental_from_compiler_ticket,
};
use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, set_file_system};
use ngrs_ngtsc::transform::CompilationMode;
use pretty_assertions::assert_eq;
use tsrs_compiler::ProgramOptions;
use tsrs_core::tspath::ComparePathsOptions;
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate};
use tsrs_tsoptions::new_parsed_command_line;

const ANGULAR_CORE_DTS: &str = r"
declare global {
    interface Object {}
    interface Function {}
    interface CallableFunction extends Function {}
    interface NewableFunction extends Function {}
    interface IArguments {}
    interface Number {}
    interface Boolean {}
    interface String {
        readonly length: number;
        toUpperCase(): string;
        toLowerCase(): string;
        trim(): string;
    }
    interface Array<T> {
        readonly length: number;
        push(...items: T[]): number;
        map<U>(callbackfn: (value: T, index: number, array: T[]) => U): U[];
    }
    interface ReadonlyArray<T> {
        readonly length: number;
    }
    interface RegExp {}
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
export declare function Input(aliasOrOptions?: any): PropertyDecorator;
export declare function Output(alias?: string): PropertyDecorator;
export declare interface PipeTransform {
    transform(value: any, ...args: any[]): any;
}
export declare const input: {
    <T>(initialValue?: T, opts?: any): () => T;
    required<T>(opts?: any): () => T;
};
export declare function output<T = void>(opts?: any): any;

export type ɵɵFactoryDeclaration<T, CtorDependencies> = any;
export type ɵɵComponentDeclaration<
    T,
    Selector,
    ExportAs,
    Inputs,
    Outputs,
    Queries,
    NgContentSelectors,
    IsStandalone,
    HostDirectives,
    Signal = false
> = any;
export type ɵɵDirectiveDeclaration<
    T,
    Selector,
    ExportAs,
    Inputs,
    Outputs,
    Queries,
    IsStandalone,
    HostDirectives,
    Signal = false
> = any;
export type ɵɵPipeDeclaration<T, Name, IsStandalone> = any;
export type ɵɵInjectorDeclaration<T> = any;
export type ɵɵNgModuleDeclaration<T, Declarations, Imports, Exports> = any;
export type ɵɵInjectableDeclaration<T> = any;
";

const LOGGER_SERVICE_TS: &str = r"
import { Injectable } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class LoggerService {
    log(message: string): string {
        return message.trim();
    }
}
";

const SHOUT_PIPE_TS: &str = r"
import { Pipe, PipeTransform } from '@angular/core';

@Pipe({ name: 'shout' })
export class ShoutPipe implements PipeTransform {
    transform(v: string): string {
        return v.toUpperCase();
    }
}
";

const BADGE_DIRECTIVE_TS: &str = r"
import { Directive, Input } from '@angular/core';

@Directive({ selector: '[appBadge]' })
export class BadgeDirective {
    @Input() appBadge = '';
}
";

const CARD_COMPONENT_HTML: &str = r#"
<section class="card">
  @if (visible) {
    <h2 [appBadge]="title()">{{ title() | shout }}</h2>
  }
  @for (tag of tags; track tag) {
    <span class="card-tag">{{ tag | shout }}</span>
  }
</section>
"#;

const CARD_COMPONENT_CSS: &str = r"
.card { border: 1px solid #ddd; padding: 12px; }
.card-tag { color: royalblue; }
";

const CARD_COMPONENT_TS: &str = r"
import { Component, input } from '@angular/core';
import { BadgeDirective } from './badge.directive';
import { LoggerService } from './logger.service';
import { ShoutPipe } from './shout.pipe';

@Component({
    selector: 'app-card',
    templateUrl: './card.component.html',
    styleUrl: './card.component.css',
    imports: [BadgeDirective, ShoutPipe],
})
export class CardComponent {
    title = input('Card');
    visible = true;
    tags: string[] = ['news', 'featured'];

    constructor(private logger: LoggerService) {}
}
";

const LEGACY_MODULE_TS: &str = r"
import { Component, NgModule } from '@angular/core';

@Component({
    selector: 'legacy-comp',
    standalone: false,
    template: '<p>Legacy</p>',
})
export class LegacyComp {}

@NgModule({
    declarations: [LegacyComp],
    exports: [LegacyComp],
})
export class LegacyModule {}
";

const APP_COMPONENT_TS: &str = r#"
import { Component } from '@angular/core';
import { CardComponent } from './card.component';
import { LegacyModule } from './legacy.module';

@Component({
    selector: 'app-root',
    imports: [CardComponent, LegacyModule],
    template: '<app-card [title]="heading" /><legacy-comp />',
})
export class AppComponent {
    heading = 'Welcome';
}
"#;

fn make_ts_options(declaration: bool) -> P<CompilerOptions> {
    // MANDATORY TSRS SAFETY RULE #1:
    // Always set `no_lib: Tristate::True, single_threaded: Tristate::True` on `CompilerOptions`!
    P::new(CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict: Tristate::True,
        declaration: if declaration {
            Tristate::True
        } else {
            Tristate::False
        },
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    })
}

fn setup_compiler_in_mock_fs(
    files: &[(&str, &str)],
    mut options: NgCompilerOptions,
) -> (NgCompiler, Arc<dyn FileSystem>, NgCompilerHost) {
    // Enforce MANDATORY TSRS SAFETY RULE #1 on both `CompilerOptions` and `ProgramOptions`!
    let mut ts_opts = (*options.ts_options).clone();
    ts_opts.no_lib = Tristate::True;
    ts_opts.single_threaded = Tristate::True;
    options.ts_options = P::new(ts_opts);

    let fs_dyn: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
    set_file_system(Arc::clone(&fs_dyn));

    let mut root_files = Vec::new();
    for &(path, contents) in files {
        let abs = fs_dyn.resolve(&[path]);
        let parent = AbsoluteFsPath::new_unchecked(fs_dyn.dirname_str(abs.as_str()));
        fs_dyn.ensure_dir(&parent).expect("ensure_dir");
        fs_dyn
            .write_file(&abs, contents.as_bytes(), false)
            .expect("write_file");

        let is_external = path.contains("/node_modules/");
        let is_ts_source = Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ts") || ext.eq_ignore_ascii_case("tsx"));
        if !is_external && is_ts_source {
            root_files.push(abs.into_string());
        }
    }

    let host = NgCompilerHost::wrap(Arc::clone(&fs_dyn), root_files, &options);
    let cmd = P::new(new_parsed_command_line(
        options.ts_options,
        host.input_files().to_vec(),
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.delegate().use_case_sensitive_file_names(),
            current_directory: host.delegate().get_current_directory(),
        },
    ));
    let mut prog_opts = ProgramOptions::new(cmd, host.delegate().tsrs_host());
    prog_opts.single_threaded = Tristate::True;
    prog_opts.canonical_diagnostics = false;
    let program = tsrs_compiler::new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled");

    let adapter = host.create_adapter(program, &options);
    let compiler = NgCompiler::new(program, Box::new(adapter), options);
    (compiler, fs_dyn, host)
}

fn realistic_project_files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("/node_modules/@angular/core/index.d.ts", ANGULAR_CORE_DTS),
        ("/src/logger.service.ts", LOGGER_SERVICE_TS),
        ("/src/shout.pipe.ts", SHOUT_PIPE_TS),
        ("/src/badge.directive.ts", BADGE_DIRECTIVE_TS),
        ("/src/card.component.html", CARD_COMPONENT_HTML),
        ("/src/card.component.css", CARD_COMPONENT_CSS),
        ("/src/card.component.ts", CARD_COMPONENT_TS),
        ("/src/legacy.module.ts", LEGACY_MODULE_TS),
        ("/src/app.component.ts", APP_COMPONENT_TS),
    ]
}

fn contains_core_namespace_import(js: &str) -> bool {
    js.contains("import * as i0 from \"@angular/core\"")
        || js.contains("import * as i0 from '@angular/core'")
}

// ============================================================================
// Test 1: Full Compilation Mode — Standalone + NgModule + External Resources + DI + Signals
// ============================================================================

#[test]
fn test_1_full_compilation_mode_standalone_ngmodule_external_resources_di_and_signals() {
    let mut options = NgCompilerOptions::with_ts_options(make_ts_options(true));
    options.strict_templates = true;
    options.strict_injection_parameters = true;

    let (mut compiler, mock_fs, _host) =
        setup_compiler_in_mock_fs(&realistic_project_files(), options);

    // 1. Verify `get_diagnostics()` has 0 errors (and 0 warnings)!
    let diagnostics = compiler.get_diagnostics();
    let error_diags: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.category == NgDiagnosticCategory::Error)
        .collect();
    assert!(
        error_diags.is_empty(),
        "Expected 0 error diagnostics, got: {error_diags:#?}"
    );
    assert!(
        diagnostics.is_empty(),
        "Expected 0 total diagnostics on clean project, got: {diagnostics:#?}"
    );

    // Verify external template & stylesheet dependency tracking on `CardComponent`
    let card_deps = compiler.get_resource_dependencies("/src/card.component.ts");
    assert!(
        card_deps.contains(&"/src/card.component.html".to_owned()),
        "card_deps: {card_deps:?}"
    );
    assert!(
        card_deps.contains(&"/src/card.component.css".to_owned()),
        "card_deps: {card_deps:?}"
    );
    assert_eq!(
        compiler
            .get_components_with_template_file("/src/card.component.html")
            .len(),
        1
    );
    assert_eq!(
        compiler
            .get_components_with_style_file("/src/card.component.css")
            .len(),
        1
    );

    // 2. Emit `.js` and `.d.ts` files for all 6 `.ts` source files
    let emit_res = compiler.emit();
    assert!(!emit_res.emit_skipped);
    assert!(
        emit_res.diagnostics.is_empty(),
        "Expected 0 emit diagnostics, got: {:#?}",
        emit_res.diagnostics
    );

    let expected_js_paths = [
        "/src/logger.service.js",
        "/src/shout.pipe.js",
        "/src/badge.directive.js",
        "/src/card.component.js",
        "/src/legacy.module.js",
        "/src/app.component.js",
    ];
    for js_path in expected_js_paths {
        let js = emit_res
            .get(js_path)
            .unwrap_or_else(|| panic!("Missing emitted JS file {js_path}"));
        assert!(
            contains_core_namespace_import(js),
            "Expected `@angular/core` namespace import in {js_path}:\n{js}"
        );
        for raw_dec in [
            "@Component",
            "@Directive",
            "@Pipe",
            "@Injectable",
            "@NgModule",
            "@Input",
        ] {
            assert!(
                !js.contains(raw_dec),
                "Raw TypeScript decorator `{raw_dec}` leaked into {js_path}:\n{js}"
            );
        }
        // Verify each emitted JS file was persisted to `MockFileSystemPosix`
        let persisted = mock_fs
            .read_file(&mock_fs.resolve(&[js_path]))
            .unwrap_or_else(|e| panic!("Expected {js_path} written to MockFileSystemPosix: {e}"));
        assert_eq!(persisted, js);
    }

    // Verify `LoggerService` (`ɵfac` & `ɵprov` / `ɵɵdefineInjectable`)
    let logger_js = emit_res.get("/src/logger.service.js").unwrap();
    assert!(logger_js.contains("static ɵfac ="), "logger_js:\n{logger_js}");
    assert!(
        logger_js.contains("static ɵprov =") && logger_js.contains("ɵɵdefineInjectable"),
        "logger_js:\n{logger_js}"
    );
    assert!(
        logger_js.contains("providedIn: \"root\"") || logger_js.contains("providedIn: 'root'"),
        "logger_js:\n{logger_js}"
    );

    // Verify `ShoutPipe` (`ɵfac` & `ɵpipe` / `ɵɵdefinePipe`)
    let pipe_js = emit_res.get("/src/shout.pipe.js").unwrap();
    assert!(pipe_js.contains("static ɵfac ="), "pipe_js:\n{pipe_js}");
    assert!(
        pipe_js.contains("static ɵpipe =") && pipe_js.contains("ɵɵdefinePipe"),
        "pipe_js:\n{pipe_js}"
    );
    assert!(
        pipe_js.contains("\"shout\"") || pipe_js.contains("'shout'"),
        "pipe_js:\n{pipe_js}"
    );

    // Verify `BadgeDirective` (`ɵfac` & `ɵdir` / `ɵɵdefineDirective`)
    let badge_js = emit_res.get("/src/badge.directive.js").unwrap();
    assert!(badge_js.contains("static ɵfac ="), "badge_js:\n{badge_js}");
    assert!(
        badge_js.contains("static ɵdir =") && badge_js.contains("ɵɵdefineDirective"),
        "badge_js:\n{badge_js}"
    );
    assert!(badge_js.contains("appBadge"), "badge_js:\n{badge_js}");

    // Verify `CardComponent` (`ɵfac`, `ɵcmp`, scoped CSS `[_ngcontent-`, `@if`/`@for` instructions,
    // constructor DI `LoggerService`, signal `title`, and `dependencies: [BadgeDirective, ShoutPipe]`)
    let card_js = emit_res.get("/src/card.component.js").unwrap();
    assert!(card_js.contains("static ɵfac ="), "card_js:\n{card_js}");
    assert!(
        card_js.contains("ɵɵdirectiveInject(i1.LoggerService)")
            || card_js.contains("ɵɵdirectiveInject(LoggerService)"),
        "Expected DI injection of LoggerService in CardComponent.ɵfac:\n{card_js}"
    );
    assert!(
        card_js.contains("static ɵcmp =") && card_js.contains("ɵɵdefineComponent"),
        "card_js:\n{card_js}"
    );
    assert!(
        card_js.contains("[_ngcontent-"),
        "Expected Emulated ViewEncapsulation scoped CSS `[_ngcontent-` in card_js:\n{card_js}"
    );
    assert!(
        card_js.contains("ɵɵconditional"),
        "Expected `@if` instruction `ɵɵconditional` in card_js:\n{card_js}"
    );
    assert!(
        card_js.contains("ɵɵrepeaterCreate"),
        "Expected `@for` instruction `ɵɵrepeaterCreate` in card_js:\n{card_js}"
    );
    assert!(
        card_js.contains("ɵɵpipe") && card_js.contains("shout"),
        "Expected `| shout` pipe instruction in card_js:\n{card_js}"
    );
    assert!(
        card_js.contains("dependencies: [BadgeDirective, ShoutPipe]")
            || card_js.contains("dependencies: () => [BadgeDirective, ShoutPipe]"),
        "Expected `[BadgeDirective, ShoutPipe]` in CardComponent dependencies:\n{card_js}"
    );

    // Verify `LegacyModule` + `LegacyComp` (`ɵfac`, `ɵmod` / `ɵɵdefineNgModule`, `ɵinj` / `ɵɵdefineInjector`, `ɵcmp`)
    let legacy_js = emit_res.get("/src/legacy.module.js").unwrap();
    assert!(legacy_js.contains("static ɵfac ="), "legacy_js:\n{legacy_js}");
    assert!(
        legacy_js.contains("static ɵcmp =") && legacy_js.contains("ɵɵdefineComponent"),
        "legacy_js:\n{legacy_js}"
    );
    assert!(
        legacy_js.contains("standalone: false"),
        "Expected `standalone: false` on LegacyComp:\n{legacy_js}"
    );
    assert!(
        legacy_js.contains("static ɵmod =") && legacy_js.contains("ɵɵdefineNgModule"),
        "legacy_js:\n{legacy_js}"
    );
    assert!(
        legacy_js.contains("static ɵinj =") && legacy_js.contains("ɵɵdefineInjector"),
        "legacy_js:\n{legacy_js}"
    );

    // Verify `AppComponent` resolves both standalone `CardComponent` and `LegacyComp` exported by `LegacyModule`
    let app_js = emit_res.get("/src/app.component.js").unwrap();
    assert!(app_js.contains("static ɵfac ="), "app_js:\n{app_js}");
    assert!(
        app_js.contains("static ɵcmp =") && app_js.contains("ɵɵdefineComponent"),
        "app_js:\n{app_js}"
    );
    assert!(
        app_js.contains("CardComponent") && app_js.contains("LegacyComp"),
        "Expected both CardComponent and exported LegacyComp in AppComponent:\n{app_js}"
    );

    // 3. Verify emitted `.d.ts` files contain Ivy static type declarations!
    let logger_dts = emit_res.get("/src/logger.service.d.ts").expect("logger.d.ts");
    assert!(logger_dts.contains("static ɵfac: i0.ɵɵFactoryDeclaration<LoggerService"), "dts:\n{logger_dts}");
    assert!(logger_dts.contains("static ɵprov: i0.ɵɵInjectableDeclaration<"), "dts:\n{logger_dts}");

    let pipe_dts = emit_res.get("/src/shout.pipe.d.ts").expect("shout.pipe.d.ts");
    assert!(pipe_dts.contains("static ɵfac: i0.ɵɵFactoryDeclaration<ShoutPipe"), "dts:\n{pipe_dts}");
    assert!(pipe_dts.contains("static ɵpipe: i0.ɵɵPipeDeclaration<ShoutPipe, \"shout\", true>"), "dts:\n{pipe_dts}");

    let badge_dts = emit_res.get("/src/badge.directive.d.ts").expect("badge.directive.d.ts");
    assert!(badge_dts.contains("static ɵfac: i0.ɵɵFactoryDeclaration<BadgeDirective"), "dts:\n{badge_dts}");
    assert!(badge_dts.contains("static ɵdir: i0.ɵɵDirectiveDeclaration<BadgeDirective, \"[appBadge]\""), "dts:\n{badge_dts}");

    let card_dts = emit_res.get("/src/card.component.d.ts").expect("card.component.d.ts");
    assert!(card_dts.contains("static ɵfac: i0.ɵɵFactoryDeclaration<CardComponent"), "dts:\n{card_dts}");
    assert!(card_dts.contains("static ɵcmp: i0.ɵɵComponentDeclaration<CardComponent, \"app-card\""), "dts:\n{card_dts}");

    let legacy_dts = emit_res.get("/src/legacy.module.d.ts").expect("legacy.module.d.ts");
    assert!(legacy_dts.contains("static ɵcmp: i0.ɵɵComponentDeclaration<LegacyComp, \"legacy-comp\""), "dts:\n{legacy_dts}");
    assert!(legacy_dts.contains("static ɵmod: i0.ɵɵNgModuleDeclaration<LegacyModule"), "dts:\n{legacy_dts}");
    assert!(legacy_dts.contains("static ɵinj: i0.ɵɵInjectorDeclaration<LegacyModule>"), "dts:\n{legacy_dts}");
    assert!(legacy_dts.contains("static ɵfac: i0.ɵɵFactoryDeclaration<LegacyModule"), "dts:\n{legacy_dts}");

    let app_dts = emit_res.get("/src/app.component.d.ts").expect("app.component.d.ts");
    assert!(app_dts.contains("static ɵfac: i0.ɵɵFactoryDeclaration<AppComponent"), "dts:\n{app_dts}");
    assert!(app_dts.contains("static ɵcmp: i0.ɵɵComponentDeclaration<AppComponent, \"app-root\""), "dts:\n{app_dts}");
}

// ============================================================================
// Test 2: Partial Library Compilation Mode (`CompilationMode::Partial`)
// ============================================================================

#[test]
fn test_2_partial_library_compilation_mode_emits_ng_declare_calls() {
    let mut options = NgCompilerOptions::with_ts_options(make_ts_options(true));
    options.compilation_mode = CompilationMode::Partial;
    options.strict_templates = true;
    options.strict_injection_parameters = true;

    let (mut compiler, _mock_fs, _host) =
        setup_compiler_in_mock_fs(&realistic_project_files(), options);

    let diagnostics = compiler.get_diagnostics();
    assert!(
        diagnostics.is_empty(),
        "Expected 0 diagnostics in Partial compilation mode, got: {diagnostics:#?}"
    );

    let emit_res = compiler.emit();
    assert!(!emit_res.emit_skipped);
    assert!(
        emit_res.diagnostics.is_empty(),
        "Expected 0 emit diagnostics in Partial mode, got: {:#?}",
        emit_res.diagnostics
    );

    // 1. `@Injectable` -> `ɵɵngDeclareFactory` + `ɵɵngDeclareInjectable`
    let logger_js = emit_res.get("/src/logger.service.js").expect("logger.js");
    assert!(logger_js.contains("ɵɵngDeclareFactory"), "logger_js:\n{logger_js}");
    assert!(logger_js.contains("ɵɵngDeclareInjectable"), "logger_js:\n{logger_js}");
    assert!(!logger_js.contains("ɵɵdefineInjectable"), "logger_js:\n{logger_js}");
    assert!(!logger_js.contains("@Injectable"), "logger_js:\n{logger_js}");

    // 2. `@Pipe` -> `ɵɵngDeclareFactory` + `ɵɵngDeclarePipe`
    let pipe_js = emit_res.get("/src/shout.pipe.js").expect("shout.pipe.js");
    assert!(pipe_js.contains("ɵɵngDeclareFactory"), "pipe_js:\n{pipe_js}");
    assert!(pipe_js.contains("ɵɵngDeclarePipe"), "pipe_js:\n{pipe_js}");
    assert!(!pipe_js.contains("ɵɵdefinePipe"), "pipe_js:\n{pipe_js}");
    assert!(!pipe_js.contains("@Pipe"), "pipe_js:\n{pipe_js}");

    // 3. `@Directive` -> `ɵɵngDeclareFactory` + `ɵɵngDeclareDirective`
    let badge_js = emit_res.get("/src/badge.directive.js").expect("badge.directive.js");
    assert!(badge_js.contains("ɵɵngDeclareFactory"), "badge_js:\n{badge_js}");
    assert!(badge_js.contains("ɵɵngDeclareDirective"), "badge_js:\n{badge_js}");
    assert!(!badge_js.contains("ɵɵdefineDirective"), "badge_js:\n{badge_js}");
    assert!(!badge_js.contains("@Directive"), "badge_js:\n{badge_js}");

    // 4. `@Component` -> `ɵɵngDeclareFactory` + `ɵɵngDeclareComponent` (with inlined external template & CSS)
    let card_js = emit_res.get("/src/card.component.js").expect("card.component.js");
    assert!(card_js.contains("ɵɵngDeclareFactory"), "card_js:\n{card_js}");
    assert!(card_js.contains("ɵɵngDeclareComponent"), "card_js:\n{card_js}");
    assert!(card_js.contains("minVersion:"), "card_js:\n{card_js}");
    assert!(card_js.contains(".card-tag"), "Expected inlined external CSS in partial declare:\n{card_js}");
    assert!(card_js.contains("@for (tag of tags; track tag)"), "Expected inlined external HTML template in partial declare:\n{card_js}");
    assert!(!card_js.contains("ɵɵdefineComponent"), "card_js:\n{card_js}");
    assert!(!card_js.contains("@Component"), "card_js:\n{card_js}");

    // 5. `@NgModule` -> `ɵɵngDeclareFactory` + `ɵɵngDeclareNgModule` + `ɵɵngDeclareInjector`
    let legacy_js = emit_res.get("/src/legacy.module.js").expect("legacy.module.js");
    assert!(legacy_js.contains("ɵɵngDeclareFactory"), "legacy_js:\n{legacy_js}");
    assert!(legacy_js.contains("ɵɵngDeclareComponent"), "legacy_js:\n{legacy_js}");
    assert!(legacy_js.contains("ɵɵngDeclareNgModule"), "legacy_js:\n{legacy_js}");
    assert!(legacy_js.contains("ɵɵngDeclareInjector"), "legacy_js:\n{legacy_js}");
    assert!(!legacy_js.contains("ɵɵdefineNgModule"), "legacy_js:\n{legacy_js}");
    assert!(!legacy_js.contains("@NgModule"), "legacy_js:\n{legacy_js}");

    // 6. Verify `.d.ts` declarations are still strongly typed with `static ɵcmp`, `static ɵdir`, etc.
    let card_dts = emit_res.get("/src/card.component.d.ts").expect("card.d.ts");
    assert!(card_dts.contains("static ɵcmp: i0.ɵɵComponentDeclaration<CardComponent, \"app-card\""));
    let legacy_dts = emit_res.get("/src/legacy.module.d.ts").expect("legacy.d.ts");
    assert!(legacy_dts.contains("static ɵmod: i0.ɵɵNgModuleDeclaration<LegacyModule"));
}

// ============================================================================
// Test 3: Diagnostics Verification (Angular `ErrorCode`s)
// ============================================================================

#[test]
fn test_3_diagnostics_verification_reports_angular_error_codes() {
    let mut options = NgCompilerOptions::with_ts_options(make_ts_options(false));
    options.strict_templates = true;

    let broken_files = &[
        ("/node_modules/@angular/core/index.d.ts", ANGULAR_CORE_DTS),
        (
            "/src/standalone_in_ngmodule.ts",
            r"
            import { Component, NgModule } from '@angular/core';

            @Component({
                selector: 'app-standalone-widget',
                standalone: true,
                template: '<span>Standalone</span>',
            })
            export class StandaloneWidgetComponent {}

            // Error 1: Standalone component declared inside `@NgModule.declarations` (NG6008)!
            @NgModule({
                declarations: [StandaloneWidgetComponent],
            })
            export class InvalidDeclarationsModule {}
            ",
        ),
        (
            "/src/missing_resources.ts",
            r"
            import { Component } from '@angular/core';

            // Error 2: Missing external `templateUrl` file (NG2008)!
            @Component({
                selector: 'app-missing-tpl',
                templateUrl: './does-not-exist.component.html',
            })
            export class MissingTemplateUrlComponent {}

            // Error 3: `@Component` missing both `template` and `templateUrl` (NG2001)!
            @Component({
                selector: 'app-no-tpl',
            })
            export class NoTemplateComponent {}
            ",
        ),
        (
            "/src/invalid_metadata.ts",
            r"
            import { Component, Directive, input } from '@angular/core';

            export class PlainHelperClass {}

            @Directive({ selector: '[appUnusedBadge]' })
            export class UnusedBadgeDirective {}

            // Error 4: Signal `input()` invoked outside class property initializer (NG8110)!
            const topLevelInput = input('illegal');

            // Error 5: Plain class in `@Component.imports` (NG2012)!
            @Component({
                selector: 'app-bad-imports',
                imports: [PlainHelperClass],
                template: '<div>oops</div>',
            })
            export class BadImportsComponent {}

            // Error 6: `imports` on a non-standalone `@Component` (NG2010)!
            @Component({
                selector: 'app-non-standalone-imports',
                standalone: false,
                imports: [UnusedBadgeDirective],
                template: '<div>invalid</div>',
            })
            export class NonStandaloneWithImportsComponent {}

            // Warning 7: Unused standalone import in template (NG8113)!
            @Component({
                selector: 'app-unused-import',
                imports: [UnusedBadgeDirective],
                template: '<div>no directive used here</div>',
            })
            export class UnusedImportHostComponent {}
            ",
        ),
    ];

    let (mut compiler, _mock_fs, _host) = setup_compiler_in_mock_fs(broken_files, options);

    let all_diags = compiler.get_diagnostics();
    let codes: Vec<i32> = all_diags.iter().map(|d| d.code).collect();

    // 1. NG6008: `NgModuleDeclarationIsStandalone`
    assert!(
        codes.contains(&ng_error_code(ErrorCode::NgModuleDeclarationIsStandalone)),
        "Expected NG6008 NgModuleDeclarationIsStandalone, got codes: {codes:?}\ndiags: {all_diags:#?}"
    );
    let mod_file_diags = compiler.get_diagnostics_for_file("/src/standalone_in_ngmodule.ts");
    assert!(
        mod_file_diags
            .iter()
            .any(|d| d.code == ng_error_code(ErrorCode::NgModuleDeclarationIsStandalone)),
        "Expected NG6008 scoped to /src/standalone_in_ngmodule.ts, got: {mod_file_diags:#?}"
    );

    // 2. NG2008: `ComponentResourceNotFound` (missing `./does-not-exist.component.html`)
    assert!(
        codes.contains(&ng_error_code(ErrorCode::ComponentResourceNotFound)),
        "Expected NG2008 ComponentResourceNotFound, got codes: {codes:?}\ndiags: {all_diags:#?}"
    );

    // 3. NG2001: `ComponentMissingTemplate`
    assert!(
        codes.contains(&ng_error_code(ErrorCode::ComponentMissingTemplate)),
        "Expected NG2001 ComponentMissingTemplate, got codes: {codes:?}\ndiags: {all_diags:#?}"
    );

    // 4. NG2012: `ComponentUnknownImport`
    assert!(
        codes.contains(&ng_error_code(ErrorCode::ComponentUnknownImport)),
        "Expected NG2012 ComponentUnknownImport, got codes: {codes:?}\ndiags: {all_diags:#?}"
    );

    // 5. NG2010: `ComponentNotStandalone` (`imports` on `standalone: false`)
    assert!(
        codes.contains(&ng_error_code(ErrorCode::ComponentNotStandalone)),
        "Expected NG2010 ComponentNotStandalone, got codes: {codes:?}\ndiags: {all_diags:#?}"
    );

    // 6. NG8110: `UnsupportedInitializerApiUsage`
    assert!(
        codes.contains(&ng_error_code(ErrorCode::UnsupportedInitializerApiUsage)),
        "Expected NG8110 UnsupportedInitializerApiUsage, got codes: {codes:?}\ndiags: {all_diags:#?}"
    );

    // 7. NG8113: `UnusedStandaloneImports` (reported as Warning)
    let unused_warning = all_diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::UnusedStandaloneImports))
        .expect("Expected NG8113 UnusedStandaloneImports warning");
    assert_eq!(unused_warning.category, NgDiagnosticCategory::Warning);
}

// ============================================================================
// Test 4: Incremental Rebuild & External Resource Change Re-Emission
// ============================================================================

#[test]
fn test_4_incremental_compilation_skips_unchanged_and_recompiles_modified_template() {
    let options = NgCompilerOptions::with_ts_options(make_ts_options(false));
    let (mut compiler1, mock_fs, host) =
        setup_compiler_in_mock_fs(&realistic_project_files(), options.clone());

    assert!(compiler1.get_diagnostics().is_empty());
    let emit1 = compiler1.emit();
    assert_eq!(emit1.len(), 6);
    assert!(
        emit1
            .get("/src/card.component.js")
            .unwrap()
            .contains("card-tag")
    );

    // 1. Incremental rebuild with zero changes skips re-emitting all 6 unchanged `.ts` files!
    let program = compiler1.program();
    let adapter2 = host.create_adapter(program, &options);
    let ticket2 =
        incremental_from_compiler_ticket(&compiler1, program, Box::new(adapter2), None, None);
    let mut compiler2 = NgCompiler::from_ticket(ticket2, options.clone());
    assert!(compiler2.get_diagnostics().is_empty());
    let emit2 = compiler2.emit();
    assert_eq!(
        emit2.len(),
        0,
        "Expected 0 re-emitted files when nothing changed, got: {:?}",
        emit2.emitted_files.keys().collect::<Vec<_>>()
    );

    // 2. Modify external `/src/card.component.html` in `MockFileSystemPosix` and trigger a
    //    `CompilationTicket::ResourceChange` incremental build!
    let updated_html = r#"
    <article class="card-v2">
      @if (visible) {
        <h3 [appBadge]="title()">{{ title() | shout }}</h3>
      }
    </article>
    "#;
    let html_path = mock_fs.resolve(&["/src/card.component.html"]);
    mock_fs
        .write_file(&html_path, updated_html.as_bytes(), false)
        .expect("overwrite card.component.html");

    let mut modified_resources = IndexSet::new();
    modified_resources.insert(html_path);
    let adapter3 = host.create_adapter(program, &options);
    let ticket3 = CompilationTicket::ResourceChange {
        program,
        old_state: compiler2.incremental_state(),
        adapter: Box::new(adapter3),
        modified_resource_files: modified_resources,
    };
    let mut compiler3 = NgCompiler::from_ticket(ticket3, options);
    assert!(compiler3.get_diagnostics().is_empty());
    let emit3 = compiler3.emit();
    let updated_card_js = emit3
        .get("/src/card.component.js")
        .expect("Expected /src/card.component.js to be re-emitted after template HTML change");
    assert!(
        updated_card_js.contains("card-v2"),
        "Expected updated template class `card-v2` in re-emitted JS:\n{updated_card_js}"
    );
    assert!(
        !updated_card_js.contains("ɵɵrepeaterCreate"),
        "Expected old `@for` repeater instruction to be gone:\n{updated_card_js}"
    );
}
