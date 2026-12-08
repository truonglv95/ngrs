//! Port of `@angular/compiler-cli/src/ngtsc/core/` (`NgCompiler`, `NgCompilerOptions`,
//! `NgCompilerAdapter`, `NgCompilerHost`, and `core_version_supports_feature`).
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/core/`

pub mod adapter;
pub mod compiler;
mod emit_postprocess;
pub mod feature_detection;
pub mod host;
pub mod options;
pub mod typescript_support;
pub mod version_helpers;

pub use adapter::{
    FileNameToModuleNameFn, NgCompilerAdapter, NgtscCompilerAdapter, NgtscResourceHostAdapter,
    ResourceTransformFn, SourceFileTypeIdentifier, WriteFileCallbackFn,
};
pub use compiler::{
    CompilationTicket, CompiledClassMetadata, CustomTsTransformer, DEFAULT_ANGULAR_CORE_DTS,
    NgCompiler, NgCustomTransformers, NgEmitResult, NgIncrementalState, fresh_compilation_ticket,
    incremental_from_compiler_ticket, incremental_from_state_ticket, resource_change_ticket,
};
pub use feature_detection::{PLACEHOLDER_CORE_VERSION, core_version_supports_feature};
pub use host::NgCompilerHost;
pub use options::{
    DiagnosticCategoryLabel, ExtendedDiagnosticsChecks, ExtendedDiagnosticsConfig,
    I18nTranslationAction, NgCompilerOptions,
};
pub use typescript_support::{
    DEFAULT_TS_VERSION, MAX_TS_VERSION, MIN_TS_VERSION, check_version,
    current_type_script_version, restore_type_script_version_for_testing,
    set_type_script_version_for_testing, verify_supported_type_script_version,
};
pub use version_helpers::{compare_numbers, compare_versions, is_version_between, to_numbers};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pretty_assertions::assert_eq;
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    };

    use super::*;
    use crate::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
    use crate::file_system::FileSystem;
    use crate::file_system::testing::MockFileSystemPosix;
    use crate::reflection::ClassDeclaration;
    use crate::transform::CompilationMode;

    fn test_ts_options(declaration: bool) -> P<CompilerOptions> {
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

    #[test]
    fn feature_detection_compares_semver_and_placeholder() {
        assert!(core_version_supports_feature("0.0.0-PLACEHOLDER", "19.2.0"));
        assert!(core_version_supports_feature("19.2.0", "19.0.0"));
        assert!(core_version_supports_feature("19.2.0", "19.2.0"));
        assert!(!core_version_supports_feature("18.2.9", "19.0.0"));
        assert!(!core_version_supports_feature("19.2.0-rc.0", "19.2.0"));
        assert!(core_version_supports_feature("19.2.0-rc.2", "19.2.0-rc.1"));
    }

    #[test]
    fn compiles_full_application_and_emits_js_and_dts_for_all_decorator_handlers() {
        let mut options = NgCompilerOptions::with_ts_options(test_ts_options(true));
        options.strict_templates = true;
        options.strict_injection_parameters = true;

        let files = &[
            (
                "/src/greeter.service.ts",
                r"
                import { Injectable, Service } from '@angular/core';

                @Injectable({ providedIn: 'root' })
                export class GreeterService {
                    greet(name: string): string {
                        return 'Hello ' + name;
                    }
                }

                @Service()
                export class LightweightLogger {}
                ",
            ),
            (
                "/src/upper.pipe.ts",
                r"
                import { Pipe, PipeTransform } from '@angular/core';
                import { GreeterService } from './greeter.service';

                @Pipe({ name: 'greetUpper' })
                export class GreetUpperPipe implements PipeTransform {
                    constructor(private svc: GreeterService) {}
                    transform(value: string): string {
                        return this.svc.greet(value).toUpperCase();
                    }
                }
                ",
            ),
            (
                "/src/highlight.directive.ts",
                r"
                import { Directive, input, output } from '@angular/core';

                @Directive({
                    selector: '[appHighlight]',
                    host: { '[class.highlighted]': 'active()' },
                })
                export class HighlightDirective {
                    active = input<boolean>(true);
                    clicked = output<void>();
                }
                ",
            ),
            ("/src/app.component.html", r#"<div appHighlight [active]="true">{{ user | greetUpper }}</div>"#),
            ("/src/app.component.css", ".highlighted { color: gold; }"),
            (
                "/src/app.component.ts",
                r"
                import { Component } from '@angular/core';
                import { GreeterService } from './greeter.service';
                import { GreetUpperPipe } from './upper.pipe';
                import { HighlightDirective } from './highlight.directive';

                @Component({
                    selector: 'app-root',
                    imports: [HighlightDirective, GreetUpperPipe],
                    templateUrl: './app.component.html',
                    styleUrls: ['./app.component.css'],
                })
                export class AppComponent {
                    user = 'Angular';
                    constructor(public greeter: GreeterService) {}
                }
                ",
            ),
            (
                "/src/legacy.module.ts",
                r"
                import { Component, NgModule } from '@angular/core';

                @Component({
                    selector: 'legacy-card',
                    standalone: false,
                    template: '<section><ng-content></ng-content></section>',
                })
                export class LegacyCardComponent {}

                @NgModule({
                    declarations: [LegacyCardComponent],
                    exports: [LegacyCardComponent],
                })
                export class LegacyCardModule {}
                ",
            ),
        ];

        let (mut compiler, fs) = NgCompiler::from_files_in_memory(files, options);

        // 1. Zero diagnostics on valid multi-file Angular app!
        let diagnostics = compiler.get_diagnostics();
        assert!(
            diagnostics.is_empty(),
            "Expected zero diagnostics, got: {diagnostics:#?}"
        );

        // 2. Resource dependency tracking works for external template & styles!
        let app_res_deps = compiler.get_resource_dependencies("/src/app.component.ts");
        assert!(app_res_deps.contains(&"/src/app.component.html".to_owned()));
        assert!(app_res_deps.contains(&"/src/app.component.css".to_owned()));
        assert_eq!(
            compiler
                .get_components_with_template_file("/src/app.component.html")
                .len(),
            1
        );
        assert_eq!(
            compiler
                .get_components_with_style_file("/src/app.component.css")
                .len(),
            1
        );

        // 3. Emit JS + .d.ts to FileSystem and return emitted file map!
        let emit_res = compiler.emit();
        assert!(!emit_res.emit_skipped);
        assert!(
            emit_res.diagnostics.is_empty(),
            "Expected zero emit diagnostics, got: {:#?}",
            emit_res.diagnostics
        );

        // Verify `.js` emissions for all 5 source files:
        let svc_js = emit_res.get("/src/greeter.service.js").expect("svc js");
        assert!(svc_js.contains("import * as i0 from \"@angular/core\";"));
        assert!(svc_js.contains("static ɵfac ="));
        assert!(svc_js.contains("static ɵprov =") && svc_js.contains("i0.ɵɵdefineInjectable"));
        assert!(svc_js.contains("i0.ɵɵdefineService"));
        assert!(!svc_js.contains("@Injectable"));
        assert!(!svc_js.contains("@Service"));

        let pipe_js = emit_res.get("/src/upper.pipe.js").expect("pipe js");
        assert!(pipe_js.contains("static ɵpipe =") && pipe_js.contains("i0.ɵɵdefinePipe"));
        assert!(pipe_js.contains("\"greetUpper\""));
        assert!(!pipe_js.contains("@Pipe"));

        let dir_js = emit_res.get("/src/highlight.directive.js").expect("dir js");
        assert!(dir_js.contains("static ɵdir =") && dir_js.contains("i0.ɵɵdefineDirective"));
        assert!(!dir_js.contains("@Directive"));

        let cmp_js = emit_res.get("/src/app.component.js").expect("cmp js");
        assert!(cmp_js.contains("static ɵfac ="));
        assert!(cmp_js.contains("static ɵcmp =") && cmp_js.contains("i0.ɵɵdefineComponent"));
        assert!(cmp_js.contains(".highlighted { color: gold; }"));
        assert!(cmp_js.contains("dependencies: [HighlightDirective, GreetUpperPipe]"));
        assert!(cmp_js.contains("ɵsetClassMetadata"));
        assert!(!cmp_js.contains("@Component"));
        // Verify TS type annotations were stripped (`user = 'Angular'` not `user: string`):
        assert!(!cmp_js.contains("public greeter: GreeterService"));

        let mod_js = emit_res.get("/src/legacy.module.js").expect("mod js");
        assert!(mod_js.contains("static ɵmod =") && mod_js.contains("i0.ɵɵdefineNgModule"));
        assert!(mod_js.contains("static ɵinj =") && mod_js.contains("i0.ɵɵdefineInjector"));
        assert!(!mod_js.contains("@NgModule"));

        // Verify `.d.ts` emissions with Ivy static type declarations!
        let cmp_dts = emit_res.get("/src/app.component.d.ts").expect("cmp dts");
        assert!(cmp_dts.contains("import * as i0 from \"@angular/core\";"), "dts:\n{cmp_dts}");
        assert!(cmp_dts.contains("static ɵfac: i0.ɵɵFactoryDeclaration<AppComponent"), "dts:\n{cmp_dts}");
        assert!(cmp_dts.contains("static ɵcmp: i0.ɵɵComponentDeclaration<AppComponent, \"app-root\""), "dts:\n{cmp_dts}");

        let dir_dts = emit_res
            .get("/src/highlight.directive.d.ts")
            .expect("dir dts");
        assert!(dir_dts.contains("static ɵdir: i0.ɵɵDirectiveDeclaration<HighlightDirective, \"[appHighlight]\""));

        let pipe_dts = emit_res.get("/src/upper.pipe.d.ts").expect("pipe dts");
        assert!(pipe_dts.contains("static ɵpipe: i0.ɵɵPipeDeclaration<GreetUpperPipe, \"greetUpper\", true>"));

        let svc_dts = emit_res
            .get("/src/greeter.service.d.ts")
            .expect("svc dts");
        assert!(svc_dts.contains("static ɵfac: i0.ɵɵFactoryDeclaration<GreeterService"));
        assert!(svc_dts.contains("static ɵprov: i0.ɵɵInjectableDeclaration<"));

        let mod_dts = emit_res.get("/src/legacy.module.d.ts").expect("mod dts");
        assert!(mod_dts.contains("static ɵmod: i0.ɵɵNgModuleDeclaration<LegacyCardModule"));
        assert!(mod_dts.contains("static ɵinj: i0.ɵɵInjectorDeclaration<LegacyCardModule>"));

        // Verify files were ALSO persisted to the host `FileSystem`!
        let disk_cmp_js = fs
            .read_file(&fs.resolve(&["/src/app.component.js"]))
            .expect("written to fs");
        assert_eq!(disk_cmp_js, cmp_js);
        let disk_cmp_dts = fs
            .read_file(&fs.resolve(&["/src/app.component.d.ts"]))
            .expect("dts written to fs");
        assert_eq!(disk_cmp_dts, cmp_dts);
    }

    #[test]
    fn reports_combined_typescript_angular_and_source_file_validator_diagnostics() {
        let mut options = NgCompilerOptions::with_ts_options(test_ts_options(false));
        options.strict_templates = true;

        let files = &[
            (
                "/src/unused.directive.ts",
                r"
                import { Directive } from '@angular/core';

                @Directive({ selector: '[appUnused]' })
                export class UnusedDirective {}
                ",
            ),
            (
                "/src/broken.ts",
                r"
                import { Component, input } from '@angular/core';
                import { UnusedDirective } from './unused.directive';

                // 1. SourceFileValidator error: signal `input()` outside class property initializer!
                const illegalSignalInput = input(42);

                // 2. TypeScript semantic error: assigning string to number!
                export const badNumber: number = 'not-a-number';

                // 3. Angular component import diagnostic (`NotAnAngularDecl`) + UnusedStandaloneImports warning!
                export class NotAnAngularDecl {}

                @Component({
                    selector: 'app-broken',
                    imports: [UnusedDirective],
                    template: '<div>hello</div>',
                })
                export class UnusedImportComponent {}

                @Component({
                    selector: 'app-unknown-import',
                    imports: [NotAnAngularDecl],
                    template: '<span>oops</span>',
                })
                export class UnknownImportComponent {}
                ",
            ),
        ];

        let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, options);

        let diags = compiler.get_diagnostics();
        let codes: Vec<i32> = diags.iter().map(|d| d.code).collect();

        // TS2322: Type 'string' is not assignable to type 'number'
        assert!(
            codes.contains(&2322),
            "Expected TS2322 semantic error, got codes: {codes:?}\ndiags: {diags:#?}"
        );
        // NG2012: `ComponentUnknownImport` ('NotAnAngularDecl' appears in @Component.imports, but could not be resolved...)
        assert!(
            codes.contains(&ng_error_code(ErrorCode::ComponentUnknownImport)),
            "Expected NG2012 ComponentUnknownImport error, got codes: {codes:?}\ndiags: {diags:#?}"
        );
        // NG8110: `UnsupportedInitializerApiUsage`
        assert!(
            codes.contains(&ng_error_code(ErrorCode::UnsupportedInitializerApiUsage)),
            "Expected InitializerApiUsageRule diagnostic, got codes: {codes:?}"
        );
        // NG8113: UnusedStandaloneImports warning on `UnusedImportComponent`!
        let unused_diag = diags
            .iter()
            .find(|d| d.code == ng_error_code(ErrorCode::UnusedStandaloneImports))
            .expect("Expected NG8113 UnusedStandaloneImports diagnostic");
        assert_eq!(unused_diag.category, NgDiagnosticCategory::Warning);
        assert!(
            unused_diag.flatten_message().to_lowercase().contains("unused"),
            "msg: {}",
            unused_diag.flatten_message()
        );

        // Verify per-file diagnostics filtering: `/src/unused.directive.ts` is completely clean!
        assert!(
            compiler
                .get_diagnostics_for_file("/src/unused.directive.ts")
                .is_empty()
        );
        assert_eq!(
            compiler.get_diagnostics_for_file("/src/broken.ts").len(),
            diags.len()
        );
    }

    #[test]
    fn supports_partial_local_hmr_flat_module_and_incremental_compilation() {
        // 1. Partial linker mode (`ɵɵngDeclareComponent` + `ɵɵngDeclareFactory`)
        let mut partial_opts = NgCompilerOptions::with_ts_options(test_ts_options(true));
        partial_opts.compilation_mode = CompilationMode::Partial;
        let (mut partial_compiler, _) = NgCompiler::from_files_in_memory(
            &[(
                "/lib/button.ts",
                r"
                import { Component } from '@angular/core';
                @Component({ selector: 'lib-btn', template: '<button><ng-content/></button>' })
                export class LibButton {}
                ",
            )],
            partial_opts,
        );
        let partial_emit = partial_compiler.emit();
        let partial_js = partial_emit.get("/lib/button.js").unwrap();
        assert!(partial_js.contains("ɵɵngDeclareFactory"));
        assert!(partial_js.contains("ɵɵngDeclareComponent"));
        let partial_dts = partial_emit.get("/lib/button.d.ts").unwrap();
        assert!(partial_dts.contains("ɵɵComponentDeclaration<LibButton, \"lib-btn\""));

        // 2. Local compilation mode + HMR update module emission
        let mut local_hmr_opts = NgCompilerOptions::with_ts_options(test_ts_options(false));
        local_hmr_opts.compilation_mode = CompilationMode::Local;
        local_hmr_opts.enable_hmr = true;
        let (mut hmr_compiler, _) = NgCompiler::from_files_in_memory(
            &[(
                "/app/counter.ts",
                r"
                import { Component } from '@angular/core';
                @Component({ selector: 'app-counter', template: '<span>{{ count }}</span>' })
                export class CounterComponent { count = 0; }
                ",
            )],
            local_hmr_opts,
        );
        let hmr_emit = hmr_compiler.emit();
        let hmr_js = hmr_emit.get("/app/counter.js").unwrap();
        assert!(hmr_js.contains("ɵɵreplaceMetadata"));

        let sf = hmr_compiler.program().get_source_file("/app/counter.ts").unwrap();
        let counter_cls = sf
            .statements()
            .nodes()
            .iter()
            .find_map(|&s| ClassDeclaration::try_from_node(s))
            .unwrap();
        let hmr_module = hmr_compiler
            .emit_hmr_update_module(&counter_cls)
            .expect("HMR update module");
        assert!(hmr_module.contains("CounterComponent_UpdateMetadata"));

        // 3. Flat module entry point (`flatModuleOutFile`) + incremental rebuild
        let fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
        let core_dir = fs.resolve(&["/pkg/node_modules/@angular/core"]);
        fs.ensure_dir(&core_dir).unwrap();
        fs.write_file(
            &fs.resolve(&["/pkg/node_modules/@angular/core/index.d.ts"]),
            DEFAULT_ANGULAR_CORE_DTS.as_bytes(),
            false,
        )
        .unwrap();
        let src_dir = fs.resolve(&["/pkg/src"]);
        fs.ensure_dir(&src_dir).unwrap();
        fs.write_file(
            &fs.resolve(&["/pkg/src/index.ts"]),
            br"
            import { Component } from '@angular/core';
            @Component({ selector: 'pkg-badge', template: '<b>Badge</b>' })
            export class BadgeComponent {}
            ",
            false,
        )
        .unwrap();

        let mut flat_opts = NgCompilerOptions::with_ts_options(test_ts_options(true));
        flat_opts.flat_module_out_file = Some("flat_bundle.js".to_owned());
        flat_opts.flat_module_id = Some("@my/pkg".to_owned());

        let host1 = NgCompilerHost::wrap(
            Arc::clone(&fs),
            vec!["/pkg/src/index.ts".to_owned()],
            &flat_opts,
        );
        assert!(host1.flat_index_generator().is_some());
        let mut compiler1 = NgCompiler::from_host(&host1, flat_opts.clone());
        assert!(compiler1.get_diagnostics().is_empty());
        let res1 = compiler1.emit();
        assert!(res1.get("/pkg/src/flat_bundle.js").is_some());
        assert!(res1.get("/pkg/src/flat_bundle.d.ts").is_some());

        // Incremental rebuild with reused program `SourceFile`s skips re-emitting unchanged JS!
        let inc_opts = NgCompilerOptions::with_ts_options(test_ts_options(false));
        let host_inc1 = NgCompilerHost::wrap(
            Arc::clone(&fs),
            vec!["/pkg/src/index.ts".to_owned()],
            &inc_opts,
        );
        let prog_inc = host_inc1.create_single_threaded_program(inc_opts.ts_options);
        let adapter_inc1 = host_inc1.create_adapter(prog_inc, &inc_opts);
        let mut inc_compiler1 = NgCompiler::new(prog_inc, Box::new(adapter_inc1), inc_opts.clone());
        assert_eq!(inc_compiler1.emit().len(), 1);

        let adapter2 = host_inc1.create_adapter(prog_inc, &inc_opts);
        let ticket2 = incremental_from_compiler_ticket(
            &inc_compiler1,
            prog_inc,
            Box::new(adapter2),
            None,
            None,
        );
        let mut inc_compiler2 = NgCompiler::from_ticket(ticket2, inc_opts);
        inc_compiler2.analyze_sync();
        // Unchanged file is safely skipped during incremental JS emit!
        let inc_emit2 = inc_compiler2.emit();
        assert_eq!(inc_emit2.len(), 0);
    }

    #[test]
    fn css_var_namespacing_is_disabled_on_angular_21_and_linker_and_enabled_on_angular_22_4() {
        use crate::file_system::PathManipulation;
        use crate::linker::{LinkerPluginOptions, link_file};
        use crate::logging::MockLogger;

        let fs = Arc::new(MockFileSystemPosix::new(true));
        fs.ensure_dir(&fs.resolve(&["/node_modules/@angular/core"]))
            .unwrap();
        fs.write_file(
            &fs.resolve(&["/node_modules/@angular/core/index.d.ts"]),
            DEFAULT_ANGULAR_CORE_DTS.as_bytes(),
            false,
        )
        .unwrap();
        fs.write_file(
            &fs.resolve(&["/node_modules/@angular/core/package.json"]),
            br#"{"name":"@angular/core","version":"21.2.0"}"#,
            false,
        )
        .unwrap();
        fs.ensure_dir(&fs.resolve(&["/node_modules/@angular/platform-browser"]))
            .unwrap();
        fs.write_file(
            &fs.resolve(&["/node_modules/@angular/platform-browser/package.json"]),
            br#"{"name":"@angular/platform-browser","version":"21.2.0"}"#,
            false,
        )
        .unwrap();
        fs.ensure_dir(&fs.resolve(&["/src"])).unwrap();
        fs.write_file(
            &fs.resolve(&["/src/header.component.ts"]),
            br#"
            import { Component } from '@angular/core';

            @Component({
                selector: 'tcb-website-header-profile',
                standalone: true,
                host: { '[style.--host-gap]': 'gap' },
                template: `<div class="tcb-website-header-profile" [style.--item-color]="color"></div>`,
                styles: [`.tcb-website-header-profile { gap: var(--comp-website-header-size-gap-horizontal-1, 8px); color: var(--comp-website-header-color-icon-primary); }`],
            })
            export class TcbWebsiteHeaderProfileComponent {
                gap = '8px';
                color = '#1a1a1a';
            }
            "#,
            false,
        )
        .unwrap();

        // 1. Angular 21 AOT compilation -> zero `%NS%`
        let mut opts_21 = NgCompilerOptions::with_ts_options(test_ts_options(false));
        opts_21.angular_core_version = Some("21.2.0".to_owned());
        let fs_ro: Arc<dyn FileSystem> = fs.clone();
        let host_21 = NgCompilerHost::wrap(
            Arc::clone(&fs_ro),
            vec!["/src/header.component.ts".to_owned()],
            &opts_21,
        );
        let mut compiler_21 = NgCompiler::from_host(&host_21, opts_21);
        assert!(compiler_21.get_diagnostics().is_empty());
        let js_21 = compiler_21
            .emit()
            .get("/src/header.component.js")
            .unwrap()
            .to_owned();
        assert!(!js_21.contains("%NS%"), "Angular 21 must not emit %NS%:\n{js_21}");
        assert!(js_21.contains("var(--comp-website-header-size-gap-horizontal-1, 8px)"));
        assert!(js_21.contains("\"--item-color\"") || js_21.contains("'--item-color'"));
        assert!(js_21.contains("\"--host-gap\"") || js_21.contains("'--host-gap'"));

        // 2. Partial-Ivy compilation + Ivy Linker against Angular 21 workspace -> zero `%NS%`
        let mut partial_opts = NgCompilerOptions::with_ts_options(test_ts_options(false));
        partial_opts.compilation_mode = CompilationMode::Partial;
        partial_opts.angular_core_version = Some("21.2.0".to_owned());
        let host_partial = NgCompilerHost::wrap(
            Arc::clone(&fs_ro),
            vec!["/src/header.component.ts".to_owned()],
            &partial_opts,
        );
        let mut compiler_partial = NgCompiler::from_host(&host_partial, partial_opts);
        let partial_js = compiler_partial
            .emit()
            .get("/src/header.component.js")
            .unwrap()
            .to_owned();
        assert!(partial_js.contains("ɵɵngDeclareComponent"));

        let logger = Arc::new(MockLogger::new());
        let linker_opts_auto = LinkerPluginOptions::new(fs.clone(), logger.clone());
        let linked_21 = link_file(
            "/node_modules/@tcb/ui/fesm2022/ui.mjs",
            &partial_js,
            &linker_opts_auto,
        )
        .expect("linker should succeed");
        assert!(linked_21.has_linked_declarations);
        assert!(
            !linked_21.code.contains("%NS%"),
            "Linked Partial-Ivy library in Angular 21 workspace must not contain %NS%:\n{}",
            linked_21.code
        );
        assert!(
            linked_21
                .code
                .contains("var(--comp-website-header-size-gap-horizontal-1, 8px)")
        );

        // 3. Upgrade workspace `@angular/platform-browser` to 22.4.0 with `provideCssVarNamespacing` -> auto-enables `%NS%`!
        fs.write_file(
            &fs.resolve(&["/node_modules/@angular/platform-browser/package.json"]),
            br#"{"name":"@angular/platform-browser","version":"22.4.0"}"#,
            false,
        )
        .unwrap();
        fs.write_file(
            &fs.resolve(&["/node_modules/@angular/platform-browser/index.d.ts"]),
            b"export declare function provideCssVarNamespacing(ns?: string): unknown;\n",
            false,
        )
        .unwrap();
        let linked_22 = link_file(
            "/node_modules/@tcb/ui/fesm2022/ui.mjs",
            &partial_js,
            &linker_opts_auto,
        )
        .expect("linker should succeed on Angular 22.4");
        assert!(
            linked_22
                .code
                .contains("var(--%NS%comp-website-header-size-gap-horizontal-1, 8px)"),
            "Angular 22.4 workspace with provideCssVarNamespacing should emit %NS%:\n{}",
            linked_22.code
        );
    }
}
