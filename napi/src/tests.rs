    use std::fmt::Write as _;
    use std::time::{SystemTime, UNIX_EPOCH};

    use ngrs_ngtsc::sourcemaps::RawSourceMap;
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn version_returns_cargo_pkg_version() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
        assert!(!version().is_empty());
    }

    #[test]
    fn shim_styles_scopes_selectors_host_and_keyframes() {
        let css = r"
            :host { display: block; }
            :host(.active) .label { font-weight: bold; }
            .btn { color: royalblue; animation: pulse 1s infinite; }
            @keyframes pulse { from { opacity: 1; } to { opacity: 0.5; } }
        ";
        let shimmed = shim_styles(
            css.to_owned(),
            "_ngcontent-ng-c42".to_owned(),
            "_nghost-ng-c42".to_owned(),
        );

        assert!(
            shimmed.contains("[_nghost-ng-c42]"),
            "expected shimmed :host attribute in:\n{shimmed}"
        );
        assert!(
            shimmed.contains(".btn[_ngcontent-ng-c42]"),
            "expected shimmed .btn selector in:\n{shimmed}"
        );
        assert!(
            shimmed.contains("_ngcontent-ng-c42_pulse"),
            "expected scoped @keyframes identifier in:\n{shimmed}"
        );
    }

    #[test]
    fn compile_template_supports_full_partial_local_encapsulation_and_diagnostics() {
        // 1. Full Ivy compilation with control flow, @defer, bindings, and emulated styles
        let res = compile_template(
            r#"
            @if (visible) {
                <button class="cta" (click)="increment()">Count: {{ count }}</button>
            }
            @defer {
                <p>Lazy details</p>
            }
            <ng-content select="[footer]"></ng-content>
            "#
            .to_owned(),
            "CounterComponent".to_owned(),
            "app-counter".to_owned(),
            Some(TemplateOptions {
                preserve_whitespaces: Some(false),
                encapsulation: Some("Emulated".to_owned()),
                styles: Some(vec![":host { display: inline-block; } .cta { color: red; }".to_owned()]),
                is_standalone: Some(true),
                compilation_mode: Some("full".to_owned()),
                ..TemplateOptions::default()
            }),
        );

        assert!(
            res.diagnostics.is_empty(),
            "expected zero diagnostics, got: {:#?}",
            res.diagnostics
        );
        assert!(res.js_code.contains("import * as i0 from '@angular/core';"));
        assert!(res.js_code.contains("CounterComponent.ɵcmp ="));
        assert!(res.js_code.contains("ɵɵdefineComponent"));
        assert!(res.js_code.contains("ɵɵconditional"));
        assert!(res.js_code.contains("ɵɵdefer"));
        assert!(res.js_code.contains("ngContentSelectors"));
        assert_eq!(res.styles.len(), 1);
        assert!(res.styles[0].contains("[_nghost-%COMP%]"));
        assert!(res.styles[0].contains(".cta[_ngcontent-%COMP%]"));

        // 2. Partial compilation mode (`ɵɵngDeclareComponent`) + ViewEncapsulation.None
        let partial_res = compile_template(
            "<span>{{ title }}</span>".to_owned(),
            "BadgeComponent".to_owned(),
            "lib-badge".to_owned(),
            Some(TemplateOptions {
                preserve_whitespaces: Some(true),
                encapsulation: Some("None".to_owned()),
                styles: Some(vec![".badge { padding: 4px; }".to_owned()]),
                is_standalone: Some(false),
                compilation_mode: Some("partial".to_owned()),
                ..TemplateOptions::default()
            }),
        );
        assert!(partial_res.diagnostics.is_empty());
        assert!(partial_res.js_code.contains("ɵɵngDeclareComponent"));
        assert!(partial_res.js_code.contains("preserveWhitespaces: true"));
        assert!(partial_res.js_code.contains("ViewEncapsulation.None"));
        assert_eq!(partial_res.styles, vec![".badge { padding: 4px; }".to_owned()]);

        // 3. Experimental-local mode (`ɵɵgetComponentDepsFactory`)
        let local_res = compile_template(
            "<custom-card></custom-card>".to_owned(),
            "ShellComponent".to_owned(),
            "app-shell".to_owned(),
            Some(TemplateOptions {
                compilation_mode: Some("experimental-local".to_owned()),
                ..TemplateOptions::default()
            }),
        );
        assert!(local_res.diagnostics.is_empty());
        assert!(local_res.js_code.contains("ɵɵdefineComponent"));
        assert!(local_res.js_code.contains("ɵɵgetComponentDepsFactory"));

        // 4. Malformed HTML template reports structured diagnostics with line/column
        let broken_res = compile_template(
            "<div>\n  <span>unclosed\n</div>".to_owned(),
            "BrokenComponent".to_owned(),
            "app-broken".to_owned(),
            None,
        );
        assert!(broken_res.js_code.is_empty());
        assert!(!broken_res.diagnostics.is_empty());
        let first = &broken_res.diagnostics[0];
        assert_eq!(first.category, "error");
        assert_eq!(first.code, ng_error_code(ErrorCode::TemplateParseError));
        assert_eq!(first.file.as_deref(), Some("BrokenComponent.html"));
        assert!(first.line.unwrap_or(0) >= 1);
        assert!(first.column.unwrap_or(0) >= 1);
    }

    #[test]
    fn transform_angular_files_in_full_partial_and_experimental_local_modes() {
        // 1. Full mode with multi-file component + pipe + external HTML/CSS via `additional_files`
        let full_res = transform_angular_files(
            vec![
                VirtualFile {
                    path: "/src/shout.pipe.ts".to_owned(),
                    content: r"
                        import { Pipe, PipeTransform } from '@angular/core';
                        @Pipe({ name: 'shout' })
                        export class ShoutPipe implements PipeTransform {
                            transform(v: string): string { return v.toUpperCase() + '!'; }
                        }
                    "
                    .to_owned(),
                },
                VirtualFile {
                    path: "/src/hero.component.ts".to_owned(),
                    content: r"
                        import { Component } from '@angular/core';
                        import { ShoutPipe } from './shout.pipe';
                        @Component({
                            selector: 'app-hero',
                            imports: [ShoutPipe],
                            templateUrl: './hero.component.html',
                            styleUrls: ['./hero.component.css'],
                        })
                        export class HeroComponent {
                            heading = 'Welcome';
                        }
                    "
                    .to_owned(),
                },
            ],
            Some(TransformOptions {
                compilation_mode: Some("full".to_owned()),
                source_map: Some(false),
                strict_templates: Some(true),
                additional_files: Some(vec![
                    VirtualFile {
                        path: "/src/hero.component.html".to_owned(),
                        content: "<h1>{{ heading | shout }}</h1>".to_owned(),
                    },
                    VirtualFile {
                        path: "/src/hero.component.css".to_owned(),
                        content: "h1 { color: teal; }".to_owned(),
                    },
                ]),
                ..TransformOptions::default()
            }),
        );

        assert_eq!(
            full_res.exit_code, 0,
            "unexpected diagnostics: {:#?}",
            full_res.diagnostics
        );
        assert!(full_res.diagnostics.is_empty());
        let hero_out = full_res
            .files
            .iter()
            .find(|f| f.path == "/src/hero.component.js")
            .expect("expected /src/hero.component.js");
        assert!(hero_out.js.contains("ɵɵdefineComponent"));
        assert!(hero_out.js.contains("dependencies: [ShoutPipe]"));
        assert!(hero_out.js.contains("h1[_ngcontent-%COMP%] { color: teal; }"));
        let hero_dts = hero_out.dts.as_deref().expect("expected .d.ts in full mode");
        assert!(hero_dts.contains("ɵɵComponentDeclaration<HeroComponent, \"app-hero\""));

        // 2. Partial linker mode (`ɵɵngDeclareComponent` + `ɵɵngDeclareFactory` + `.d.ts`)
        let partial_res = transform_angular_files(
            vec![VirtualFile {
                path: "/lib/card.component.ts".to_owned(),
                content: r"
                    import { Component, input } from '@angular/core';
                    @Component({
                        selector: 'ui-card',
                        template: '<article><h2>{{ title() }}</h2><ng-content/></article>',
                    })
                    export class UiCardComponent {
                        title = input.required<string>();
                    }
                "
                .to_owned(),
            }],
            Some(TransformOptions {
                compilation_mode: Some("partial".to_owned()),
                source_map: None,
                strict_templates: Some(true),
                additional_files: None,
                ..TransformOptions::default()
            }),
        );

        assert_eq!(
            partial_res.exit_code, 0,
            "unexpected partial diagnostics: {:#?}",
            partial_res.diagnostics
        );
        assert_eq!(partial_res.files.len(), 1);
        assert!(partial_res.files[0].js.contains("ɵɵngDeclareFactory"));
        assert!(partial_res.files[0].js.contains("ɵɵngDeclareComponent"));
        assert!(
            partial_res.files[0]
                .dts
                .as_deref()
                .unwrap_or_default()
                .contains("ɵɵComponentDeclaration<UiCardComponent, \"ui-card\"")
        );

        // 3. Experimental-local mode (single-file fast transform with unresolved external imports!)
        let local_res = transform_angular_files(
            vec![VirtualFile {
                path: "/app/fast.component.ts".to_owned(),
                content: r"
                    import { Component } from '@angular/core';
                    import { ExternalWidget } from './non-existent-on-vfs';
                    @Component({
                        selector: 'app-fast',
                        imports: [ExternalWidget],
                        template: '<external-widget [value]=count></external-widget>',
                    })
                    export class FastComponent {
                        count = 1;
                    }
                "
                .to_owned(),
            }],
            Some(TransformOptions {
                compilation_mode: Some("experimental-local".to_owned()),
                source_map: Some(true),
                strict_templates: Some(false),
                additional_files: None,
                ..TransformOptions::default()
            }),
        );

        assert_eq!(
            local_res.exit_code, 0,
            "local mode should not fail on unresolved cross-file imports: {:#?}",
            local_res.diagnostics
        );
        assert_eq!(local_res.files.len(), 1);
        assert!(local_res.files[0].js.contains("ɵɵdefineComponent"));
        assert!(local_res.files[0].js.contains("ɵɵgetComponentDepsFactory"));
        assert!(local_res.files[0].dts.is_none());
    }

    #[test]
    fn transform_angular_files_reports_template_type_errors() {
        let res = transform_angular_files(
            vec![
                VirtualFile {
                    path: "/src/counter.component.ts".to_owned(),
                    content: r"
                        import { Component, Input } from '@angular/core';
                        @Component({
                            selector: 'app-counter',
                            template: '<span>{{ count }}</span>',
                        })
                        export class CounterComponent {
                            @Input() count: number = 0;
                        }
                    "
                    .to_owned(),
                },
                VirtualFile {
                    path: "/src/parent.component.ts".to_owned(),
                    content: r#"
                        import { Component } from '@angular/core';
                        import { CounterComponent } from './counter.component';
                        @Component({
                            selector: 'app-parent',
                            imports: [CounterComponent],
                            template: '<app-counter [count]="wrongType"></app-counter><div>{{ doesNotExist }}</div>',
                        })
                        export class ParentComponent {
                            wrongType: string = 'oops';
                        }
                    "#
                    .to_owned(),
                },
            ],
            Some(TransformOptions {
                compilation_mode: Some("full".to_owned()),
                source_map: None,
                strict_templates: Some(true),
                additional_files: None,
                ..TransformOptions::default()
            }),
        );

        assert_eq!(res.exit_code, 1);
        let codes: Vec<i32> = res.diagnostics.iter().map(|d| d.code).collect();
        // TS2322 (`string` not assignable to `number` on `[count]="wrongType"`)
        assert!(
            codes.contains(&2322),
            "expected TS2322 input type error, got diagnostics: {:#?}",
            res.diagnostics
        );
        // TS2339 (`Property 'doesNotExist' does not exist on type 'ParentComponent'`)
        assert!(
            codes.contains(&2339),
            "expected TS2339 missing property error, got diagnostics: {:#?}",
            res.diagnostics
        );
        for diag in &res.diagnostics {
            assert_eq!(diag.category, "error");
            assert_eq!(diag.file.as_deref(), Some("/src/parent.component.ts"));
            assert!(diag.line.is_some());
            assert!(diag.column.is_some());
        }
    }

    #[test]
    fn compile_project_on_disk_compiles_tsconfig_project_and_handles_missing_file() {
        // 1. Missing tsconfig returns exit_code == 1
        let missing = compile_project_on_disk("/nonexistent/path/to/tsconfig.json".to_owned());
        assert_eq!(missing.exit_code, 1);
        assert_eq!(missing.diagnostics.len(), 1);
        assert_eq!(missing.diagnostics[0].category, "error");

        // 2. Real project on disk (with JSONC comments + angularCompilerOptions)
        let os_fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let tmp_base = std::env::temp_dir().to_string_lossy().into_owned();
        let sub_dir = format!("ngrs_napi_disk_test_{}_{stamp}", std::process::id());
        let project_dir = os_fs.resolve(&[tmp_base.as_str(), sub_dir.as_str()]);
        let _ = os_fs.remove_deep(&project_dir);

        let core_dir = os_fs.resolve(&[project_dir.as_str(), "node_modules/@angular/core"]);
        let src_dir = os_fs.resolve(&[project_dir.as_str(), "src"]);
        os_fs.ensure_dir(&core_dir).unwrap();
        os_fs.ensure_dir(&src_dir).unwrap();

        os_fs
            .write_file(
                &os_fs.resolve(&[core_dir.as_str(), "index.d.ts"]),
                DEFAULT_ANGULAR_CORE_DTS.as_bytes(),
                false,
            )
            .unwrap();

        os_fs
            .write_file(
                &os_fs.resolve(&[src_dir.as_str(), "app.component.html"]),
                b"<main class=\"box\">Hello {{ name }}</main>",
                false,
            )
            .unwrap();

        os_fs
            .write_file(
                &os_fs.resolve(&[src_dir.as_str(), "app.component.ts"]),
                br"
                import { Component } from '@angular/core';

                @Component({
                    selector: 'app-disk',
                    templateUrl: './app.component.html',
                })
                export class DiskAppComponent {
                    name = 'DiskProject';
                }
                ",
                false,
            )
            .unwrap();

        let tsconfig_path = os_fs.resolve(&[project_dir.as_str(), "tsconfig.json"]);
        os_fs
            .write_file(
                &tsconfig_path,
                br#"{
                    // JSONC comment in tsconfig.json
                    "compilerOptions": {
                        "target": "es2022",
                        "module": "es2022",
                        "moduleResolution": "bundler",
                        "experimentalDecorators": true,
                        "declaration": true,
                        "strict": true,
                        "noLib": true,
                        "rootDir": "./src",
                        "outDir": "./dist",
                    },
                    "files": ["src/app.component.ts"],
                    "angularCompilerOptions": {
                        "strictTemplates": true,
                        "compilationMode": "full",
                    },
                }"#,
                false,
            )
            .unwrap();

        let res = compile_project_on_disk(tsconfig_path.as_str().to_owned());
        let dist_js_path = os_fs.resolve(&[project_dir.as_str(), "dist/app.component.js"]);
        let dist_js_exists = os_fs.exists(&dist_js_path);
        let _ = os_fs.remove_deep(&project_dir);

        assert_eq!(
            res.exit_code, 0,
            "expected disk project to compile cleanly, got diagnostics: {:#?}",
            res.diagnostics
        );
        assert!(res.diagnostics.is_empty());
        assert_eq!(res.files.len(), 1);
        assert!(res.files[0].js.contains("ɵɵdefineComponent"));
        assert!(res.files[0].js.contains("DiskAppComponent"));
        assert!(
            res.files[0]
                .dts
                .as_deref()
                .unwrap_or_default()
                .contains("ɵɵComponentDeclaration<DiskAppComponent, \"app-disk\"")
        );
        assert!(dist_js_exists, "expected emitted JS file written to dist/");
    }

    #[test]
    fn extract_i18n_from_template_supports_xlf_xlf2_and_xmb_formats() {
        let html = r#"
            <h1 i18n="site header|Welcome heading@@welcomeHeader">Welcome, {{ user }}!</h1>
            <img src="logo.png" i18n-alt="logo alt@@logoAlt" alt="Company logo" />
            <p i18n>{count, plural, =0 {no items} =1 {one item} other {{{count}} items}}</p>
        "#;

        // 1. XLIFF 1.2 (`xlf` / default)
        let xlf = extract_i18n_from_template(
            html.to_owned(),
            Some("xlf".to_owned()),
            Some("fr".to_owned()),
        );
        assert!(
            xlf.diagnostics.is_empty(),
            "unexpected xlf diagnostics: {:#?}",
            xlf.diagnostics
        );
        assert_eq!(xlf.message_count, 3);
        assert!(xlf.bundle_content.contains("version=\"1.2\""));
        assert!(xlf.bundle_content.contains("source-language=\"fr\""));
        assert!(xlf.bundle_content.contains("trans-unit id=\"welcomeHeader\""));
        assert!(xlf.bundle_content.contains("trans-unit id=\"logoAlt\""));

        // 2. XLIFF 2.0 (`xlf2`)
        let xlf2 = extract_i18n_from_template(
            html.to_owned(),
            Some("xlf2".to_owned()),
            Some("de".to_owned()),
        );
        assert!(xlf2.diagnostics.is_empty());
        assert_eq!(xlf2.message_count, 3);
        assert!(xlf2.bundle_content.contains("version=\"2.0\""));
        assert!(xlf2.bundle_content.contains("srcLang=\"de\""));
        assert!(xlf2.bundle_content.contains("<unit id=\"welcomeHeader\">"));
        assert!(xlf2.bundle_content.contains("<unit id=\"logoAlt\">"));

        // 3. XMB (`xmb`)
        let xmb = extract_i18n_from_template(html.to_owned(), Some("xmb".to_owned()), None);
        assert!(xmb.diagnostics.is_empty());
        assert_eq!(xmb.message_count, 3);
        assert!(xmb.bundle_content.contains("<messagebundle handler=\"angular\">"));
        assert!(xmb.bundle_content.contains("<msg id=\"welcomeHeader\""));
        assert!(xmb.bundle_content.contains("<msg id=\"logoAlt\""));

        // 4. Unsupported format & malformed HTML diagnostics
        let bad_fmt =
            extract_i18n_from_template(html.to_owned(), Some("invalid-fmt".to_owned()), None);
        assert_eq!(bad_fmt.message_count, 0);
        assert!(bad_fmt.bundle_content.is_empty());
        assert_eq!(bad_fmt.diagnostics.len(), 1);
        assert_eq!(bad_fmt.diagnostics[0].category, "error");

        let bad_html =
            extract_i18n_from_template("<div i18n><span>unclosed</div>".to_owned(), None, None);
        assert_eq!(bad_html.message_count, 0);
        assert!(bad_html.bundle_content.is_empty());
        assert!(!bad_html.diagnostics.is_empty());
        assert_eq!(bad_html.diagnostics[0].category, "error");
    }

    #[test]
    fn needs_linking_and_link_file_handle_component_directive_pipe_injectable_and_non_angular_js() {
        // 1. Non-Angular JS / MJS files
        let plain_mjs = "export function add(a, b) {\n  const note = 'ngDeclareComponent';\n  return a + b;\n}\n";
        assert!(!needs_linking(
            "/node_modules/pkg/math.mjs".to_owned(),
            plain_mjs.to_owned()
        ));
        let plain_res = link_file(
            "/node_modules/pkg/math.mjs".to_owned(),
            plain_mjs.to_owned(),
            None,
        );
        assert!(!plain_res.linked);
        assert_eq!(plain_res.code, plain_mjs);
        assert!(plain_res.source_map.is_none());
        assert!(plain_res.diagnostics.is_empty());

        // 2. Partial `ɵɵngDeclareComponent` (+ `ɵɵngDeclareFactory`) with sourcemap generation
        let partial_cmp = r#"import * as i0 from '@angular/core';
export class AlertCardComponent {
    constructor() {
        this.heading = 'Ready';
        this.open = true;
    }
}
AlertCardComponent.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "19.0.0", ngImport: i0, type: AlertCardComponent, deps: [], target: i0.ɵɵFactoryTarget.Component });
AlertCardComponent.ɵcmp = i0.ɵɵngDeclareComponent({
    minVersion: "17.0.0",
    version: "19.0.0",
    type: AlertCardComponent,
    isStandalone: true,
    selector: "ui-alert-card",
    ngImport: i0,
    template: "@if (open) { <section class=\"alert\"><h2>{{ heading }}</h2></section> }",
    isInline: true,
    styles: [".alert { border: 1px solid crimson; }"],
    encapsulation: i0.ViewEncapsulation.Emulated
});
"#;
        assert!(needs_linking(
            "/node_modules/@ui/alert/fesm2022/alert.mjs".to_owned(),
            partial_cmp.to_owned()
        ));
        let cmp_res = link_file(
            "/node_modules/@ui/alert/fesm2022/alert.mjs".to_owned(),
            partial_cmp.to_owned(),
            Some(LinkerOptions {
                source_mapping: Some(true),
                linker_jit_mode: Some(false),
                unknown_declaration_version_handling: Some("error".to_owned()),
                ..LinkerOptions::default()
            }),
        );
        assert!(cmp_res.linked);
        assert!(
            cmp_res.diagnostics.is_empty(),
            "unexpected component linker diagnostics: {:#?}",
            cmp_res.diagnostics
        );
        assert!(cmp_res.code.contains("ɵɵdefineComponent"));
        assert!(cmp_res.code.contains("ɵɵconditional"));
        assert!(cmp_res.code.contains(".alert[_ngcontent-%COMP%]"));
        assert!(!cmp_res.code.contains("ɵɵngDeclareComponent"));
        assert!(!cmp_res.code.contains("ɵɵngDeclareFactory"));
        let sm_json = cmp_res
            .source_map
            .as_deref()
            .expect("expected Source Map v3 JSON when source_mapping is true");
        assert!(sm_json.contains("\"version\":3"));
        assert!(sm_json.contains("alert.mjs"));

        // 3. Partial `ɵɵngDeclareDirective` with `source_mapping: Some(false)`
        let partial_dir = r#"import * as i0 from '@angular/core';
export class TooltipDirective {}
TooltipDirective.ɵdir = i0.ɵɵngDeclareDirective({
    minVersion: "14.0.0",
    version: "19.0.0",
    type: TooltipDirective,
    isStandalone: true,
    selector: "[uiTooltip]",
    inputs: { text: ["uiTooltip", "text"] },
    outputs: { shown: "shown" },
    host: { listeners: { "mouseenter": "onEnter()" }, properties: { "attr.aria-label": "text" } },
    exportAs: ["uiTooltip"],
    ngImport: i0
});
"#;
        assert!(needs_linking(
            "/node_modules/@ui/tooltip/index.mjs".to_owned(),
            partial_dir.to_owned()
        ));
        let dir_res = link_file(
            "/node_modules/@ui/tooltip/index.mjs".to_owned(),
            partial_dir.to_owned(),
            Some(LinkerOptions {
                source_mapping: Some(false),
                ..LinkerOptions::default()
            }),
        );
        assert!(dir_res.linked);
        assert!(dir_res.diagnostics.is_empty());
        assert!(dir_res.code.contains("ɵɵdefineDirective"));
        assert!(dir_res.code.contains("uiTooltip"));
        assert!(!dir_res.code.contains("ɵɵngDeclareDirective"));
        assert!(dir_res.source_map.is_none());

        // 4. Partial `ɵɵngDeclarePipe`
        let partial_pipe = r#"import * as i0 from '@angular/core';
export class TruncatePipe {
    transform(v, max) { return v.slice(0, max); }
}
TruncatePipe.ɵpipe = i0.ɵɵngDeclarePipe({
    minVersion: "14.0.0",
    version: "19.0.0",
    ngImport: i0,
    type: TruncatePipe,
    name: "truncate",
    pure: true,
    isStandalone: true
});
"#;
        assert!(needs_linking(
            "/node_modules/@ui/pipes/truncate.mjs".to_owned(),
            partial_pipe.to_owned()
        ));
        let pipe_res = link_file(
            "/node_modules/@ui/pipes/truncate.mjs".to_owned(),
            partial_pipe.to_owned(),
            None,
        );
        assert!(pipe_res.linked);
        assert!(pipe_res.diagnostics.is_empty());
        assert!(pipe_res.code.contains("ɵɵdefinePipe"));
        assert!(pipe_res.code.contains("\"truncate\""));
        assert!(!pipe_res.code.contains("ɵɵngDeclarePipe"));

        // 5. Partial `ɵɵngDeclareInjectable`
        let partial_inj = r#"import * as i0 from '@angular/core';
export class AuthService {}
AuthService.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "19.0.0", ngImport: i0, type: AuthService, deps: [], target: i0.ɵɵFactoryTarget.Injectable });
AuthService.ɵprov = i0.ɵɵngDeclareInjectable({
    minVersion: "12.0.0",
    version: "19.0.0",
    ngImport: i0,
    type: AuthService,
    providedIn: "root"
});
"#;
        assert!(needs_linking(
            "/node_modules/@ui/auth/auth.service.mjs".to_owned(),
            partial_inj.to_owned()
        ));
        let inj_res = link_file(
            "/node_modules/@ui/auth/auth.service.mjs".to_owned(),
            partial_inj.to_owned(),
            None,
        );
        assert!(inj_res.linked);
        assert!(inj_res.diagnostics.is_empty());
        assert!(inj_res.code.contains("ɵɵdefineInjectable"));
        assert!(inj_res.code.contains("providedIn: \"root\""));
        assert!(!inj_res.code.contains("ɵɵngDeclareInjectable"));

        // 6. End-to-end round-trip: `transform_angular_files` (partial) -> `link_file` (full Ivy)
        let partial_build = transform_angular_files(
            vec![VirtualFile {
                path: "/pkg/badge.component.ts".to_owned(),
                content: r"
                    import { Component, Input } from '@angular/core';
                    @Component({
                        selector: 'pkg-badge',
                        template: '<span class=pill>{{ label }}</span>',
                        styles: ['.pill { padding: 2px 6px; }'],
                    })
                    export class BadgeComponent {
                        @Input() label: string = 'NEW';
                    }
                "
                .to_owned(),
            }],
            Some(TransformOptions {
                compilation_mode: Some("partial".to_owned()),
                source_map: Some(false),
                strict_templates: Some(true),
                additional_files: None,
                ..TransformOptions::default()
            }),
        );
        assert_eq!(partial_build.exit_code, 0);
        let emitted_partial_js = &partial_build.files[0].js;
        assert!(needs_linking(
            "/pkg/badge.component.js".to_owned(),
            emitted_partial_js.clone()
        ));
        let linked_roundtrip = link_file(
            "/pkg/badge.component.js".to_owned(),
            emitted_partial_js.clone(),
            None,
        );
        assert!(linked_roundtrip.linked);
        assert!(linked_roundtrip.diagnostics.is_empty());
        assert!(linked_roundtrip.code.contains("ɵɵdefineComponent"));
        assert!(!linked_roundtrip.code.contains("ɵɵngDeclareComponent"));

        // 7. `unknown_declaration_version_handling` ("warn" vs "error" vs invalid option)
        let future_ver_pipe = partial_pipe.replace("\"14.0.0\"", "\"99.0.0\"");
        let warn_res = link_file(
            "/node_modules/@ui/pipes/future.mjs".to_owned(),
            future_ver_pipe.clone(),
            Some(LinkerOptions {
                source_mapping: Some(false),
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("warn".to_owned()),
                ..LinkerOptions::default()
            }),
        );
        assert!(warn_res.linked);
        assert_eq!(warn_res.diagnostics.len(), 1);
        assert_eq!(warn_res.diagnostics[0].category, "warning");

        let err_res = link_file(
            "/node_modules/@ui/pipes/future.mjs".to_owned(),
            future_ver_pipe,
            Some(LinkerOptions {
                source_mapping: Some(false),
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("error".to_owned()),
                ..LinkerOptions::default()
            }),
        );
        assert!(!err_res.linked);
        assert_eq!(err_res.diagnostics.len(), 1);
        assert_eq!(err_res.diagnostics[0].category, "error");
        assert!(err_res.diagnostics[0].line.is_some());
        assert!(err_res.diagnostics[0].column.is_some());

        let invalid_opt_res = link_file(
            "/node_modules/@ui/pipes/truncate.mjs".to_owned(),
            partial_pipe.to_owned(),
            Some(LinkerOptions {
                source_mapping: None,
                linker_jit_mode: None,
                unknown_declaration_version_handling: Some("bogus".to_owned()),
                ..LinkerOptions::default()
            }),
        );
        assert!(!invalid_opt_res.linked);
        assert_eq!(invalid_opt_res.diagnostics.len(), 1);
        assert_eq!(invalid_opt_res.diagnostics[0].category, "error");
    }

    struct TempProjectGuard {
        os_fs: Arc<OsFileSystem>,
        dir: AbsoluteFsPath,
    }

    impl TempProjectGuard {
        fn new(tag: &str) -> Self {
            let os_fs = Arc::new(OsFileSystem::new());
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let tmp_base = std::env::temp_dir().to_string_lossy().into_owned();
            let sub = format!("ngrs_napi_proj_{tag}_{}_{stamp}", std::process::id());
            let dir = os_fs.resolve(&[tmp_base.as_str(), sub.as_str()]);
            let _ = os_fs.remove_deep(&dir);
            os_fs.ensure_dir(&dir).unwrap();

            let core_dir = os_fs.resolve(&[dir.as_str(), "node_modules/@angular/core"]);
            os_fs.ensure_dir(&core_dir).unwrap();
            os_fs
                .write_file(
                    &os_fs.resolve(&[core_dir.as_str(), "index.d.ts"]),
                    DEFAULT_ANGULAR_CORE_DTS.as_bytes(),
                    false,
                )
                .unwrap();

            Self { os_fs, dir }
        }

        fn path(&self, rel: &str) -> AbsoluteFsPath {
            self.os_fs.resolve(&[self.dir.as_str(), rel])
        }

        fn write(&self, rel: &str, content: &str) -> AbsoluteFsPath {
            let full = self.path(rel);
            let parent = AbsoluteFsPath::new_unchecked(self.os_fs.dirname_str(full.as_str()));
            self.os_fs.ensure_dir(&parent).unwrap();
            self.os_fs
                .write_file(&full, content.as_bytes(), false)
                .unwrap();
            full
        }
    }

    impl Drop for TempProjectGuard {
        fn drop(&mut self) {
            let _ = self.os_fs.remove_deep(&self.dir);
        }
    }

    #[test]
    fn ngrs_program_open_validates_missing_tsconfig_and_missing_file_replacement() {
        let missing_err = NgrsProgram::open(
            "/nonexistent/ngrs/project/tsconfig.json".to_owned(),
            None,
        )
        .err()
        .expect("expected error on missing tsconfig.json");
        assert!(
            missing_err.reason.contains("Cannot read tsconfig file"),
            "unexpected error reason: {}",
            missing_err.reason
        );

        let proj = TempProjectGuard::new("bad_replacement");
        proj.write("src/env.ts", "export const ENV = 'dev';\n");
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
                "compilerOptions": {
                    "target": "es2022",
                    "module": "es2022",
                    "moduleResolution": "bundler",
                    "experimentalDecorators": true,
                    "strict": true,
                    "noLib": true
                },
                "files": ["src/env.ts"]
            }"#,
        );

        let rep_err = NgrsProgram::open(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                file_replacements: Some(vec![FileReplacement {
                    replace: "src/env.ts".to_owned(),
                    with: "src/env.missing.ts".to_owned(),
                }]),
                ..NgrsProgramOptions::default()
            }),
        )
        .err()
        .expect("expected error when fileReplacements `with` target is missing");
        assert!(
            rep_err.reason.contains("file replacements does not exist"),
            "unexpected replacement error: {}",
            rep_err.reason
        );
    }

    #[test]
    fn ngrs_program_supports_file_replacements_resources_hmr_symlinks_and_incremental_rebuild() {
        let proj = TempProjectGuard::new("incremental_full");

        // 1. Seed environments (`environment.ts` vs `environment.prod.ts`)
        let env_dev = proj.write(
            "src/environments/environment.ts",
            "export const environment = { production: false, apiBase: 'http://localhost:4200' };\n",
        );
        let env_prod = proj.write(
            "src/environments/environment.prod.ts",
            "export const environment = { production: true, apiBase: 'https://prod.example.com' };\n",
        );

        // 2. Seed pipe + standalone component with external `.html` and `.css`
        let badge_pipe = proj.write(
            "src/app/badge.pipe.ts",
            r"
            import { Pipe, PipeTransform } from '@angular/core';
            @Pipe({ name: 'badgeLabel' })
            export class BadgePipe implements PipeTransform {
                transform(v: string): string { return '[' + v + ']'; }
            }
            ",
        );
        let app_html = proj.write(
            "src/app/app.component.html",
            "<section class=\"banner\"><h1>{{ title | badgeLabel }}</h1><p>{{ apiUrl }}</p></section>",
        );
        let app_css = proj.write(
            "src/app/app.component.css",
            ".banner { background: navy; color: white; }",
        );
        let app_ts = proj.write(
            "src/app/app.component.ts",
            r"
            import { Component } from '@angular/core';
            import { environment } from '../environments/environment';
            import { BadgePipe } from './badge.pipe';

            @Component({
                selector: 'app-root',
                imports: [BadgePipe],
                templateUrl: './app.component.html',
                styleUrls: ['./app.component.css'],
            })
            export class AppComponent {
                title = 'Dashboard';
                isProd = environment.production;
                apiUrl = environment.apiBase;
            }
            ",
        );

        // Include `"noEmit": true` and `"outDir": "./dist"` to verify `NgrsProgram` still
        // emits JS in-memory and never pollutes disk!
        let tsconfig = proj.write(
            "tsconfig.app.json",
            r#"{
                "compilerOptions": {
                    "target": "es2022",
                    "module": "es2022",
                    "moduleResolution": "bundler",
                    "experimentalDecorators": true,
                    "declaration": true,
                    "noEmit": true,
                    "strict": true,
                    "noLib": true,
                    "rootDir": "./src",
                    "outDir": "./dist"
                },
                "files": ["src/app/app.component.ts"],
                "angularCompilerOptions": {
                    "strictTemplates": true
                }
            }"#,
        );

        let mut compiler = NgrsProgram::open(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                file_replacements: Some(vec![FileReplacement {
                    replace: "src/environments/environment.ts".to_owned(),
                    with: "src/environments/environment.prod.ts".to_owned(),
                }]),
                hmr: Some(true),
                source_map: Some(true),
                compilation_mode: Some("full".to_owned()),
                resource_overrides: None,
                single_threaded: None,
                ..NgrsProgramOptions::default()
            }),
        )
        .expect("NgrsProgram::open should succeed");

        // Initial diagnostics must be empty, and disk `dist/` must NOT be polluted!
        assert!(
            compiler.get_diagnostics().is_empty(),
            "expected zero initial diagnostics, got: {:#?}",
            compiler.get_diagnostics()
        );
        assert!(
            !proj.os_fs.exists(&proj.path("dist")),
            "NgrsProgram should keep emitted JS in-memory without writing dist/ to disk"
        );

        // Verify `fileReplacements` overlay: `environment.ts` emitted JS has `production: true` & prod URL!
        let env_js = compiler
            .get_emitted_js(env_dev.as_str().to_owned())
            .expect("expected emitted JS for replaced environment.ts");
        assert!(
            env_js.contains("https://prod.example.com"),
            "expected prod replacement content in environment.ts JS:\n{env_js}"
        );
        assert!(!env_js.contains("http://localhost:4200"));

        // Verify `get_emitted_js` works across `.ts` path, canonical `realpath`, relative path, and Vite `?import` query!
        let app_js = compiler
            .get_emitted_js(app_ts.as_str().to_owned())
            .expect("expected emitted JS for app.component.ts");
        assert!(app_js.contains("ɵɵdefineComponent"));
        assert!(app_js.contains("ɵɵreplaceMetadata"), "expected HMR initializer in:\n{app_js}");
        assert!(app_js.contains(".banner[_ngcontent-%COMP%] { background: navy; color: white; }"));
        assert!(app_js.contains("sourceMappingURL="));

        let real_app_ts = proj.os_fs.realpath(&app_ts).unwrap();
        assert_eq!(
            compiler.get_emitted_js(real_app_ts.as_str().to_owned()).as_deref(),
            Some(app_js.as_str())
        );
        assert_eq!(
            compiler
                .get_emitted_js("src/app/app.component.ts?import&v=42".to_owned())
                .as_deref(),
            Some(app_js.as_str())
        );
        assert_eq!(compiler.get_all_emitted_files().len(), 3);

        // Verify `get_resource_dependencies` & `get_owners_for_resource` (and alias `get_affected_components_for_resource`)
        let res_deps = compiler.get_resource_dependencies(app_ts.as_str().to_owned());
        assert_eq!(res_deps.len(), 2);
        assert!(res_deps.iter().any(|p| p.ends_with("src/app/app.component.html")));
        assert!(res_deps.iter().any(|p| p.ends_with("src/app/app.component.css")));

        let html_owners = compiler.get_owners_for_resource(app_html.as_str().to_owned());
        assert_eq!(html_owners.len(), 1);
        assert!(html_owners[0].ends_with("src/app/app.component.ts"));
        let real_html = proj.os_fs.realpath(&app_html).unwrap();
        assert_eq!(
            compiler.get_affected_components_for_resource(real_html.as_str().to_owned()),
            html_owners
        );
        let css_owners = compiler.get_owners_for_resource(app_css.as_str().to_owned());
        assert_eq!(css_owners, html_owners);

        // 3. Incremental rebuild #1: modify ONLY external `app.component.html` + `app.component.css`!
        proj.write(
            "src/app/app.component.html",
            "<section class=\"banner updated\"><h2>Updated: {{ title | badgeLabel }}</h2></section>",
        );
        proj.write(
            "src/app/app.component.css",
            ".banner.updated { background: darkgreen; }",
        );

        let rebuild_res_1 = compiler.rebuild(vec![
            app_html.as_str().to_owned(),
            app_css.as_str().to_owned(),
        ]);
        assert_eq!(
            rebuild_res_1.exit_code, 0,
            "unexpected resource rebuild diagnostics: {:#?}",
            rebuild_res_1.diagnostics
        );
        assert!(rebuild_res_1.diagnostics.is_empty());
        // Incremental emit MUST only re-emit the affected `app.component.js` (not unchanged `badge.pipe.js` or `environment.js`)!
        assert_eq!(
            rebuild_res_1.emitted_files.len(),
            1,
            "expected only affected component to re-emit on resource change, got: {:#?}",
            rebuild_res_1
                .emitted_files
                .iter()
                .map(|f| &f.path)
                .collect::<Vec<_>>()
        );
        let updated_app_js = compiler
            .get_emitted_js(app_ts.as_str().to_owned())
            .expect("updated app JS");
        assert!(updated_app_js.contains("Updated: "));
        assert!(updated_app_js.contains(".banner.updated[_ngcontent-%COMP%] { background: darkgreen; }"));
        // Unchanged `badge.pipe.ts` MUST still remain in `get_emitted_js` & `get_all_emitted_files`!
        assert!(compiler.get_emitted_js(badge_pipe.as_str().to_owned()).is_some());
        assert_eq!(compiler.get_all_emitted_files().len(), 3);

        // 4. Incremental rebuild #2: edit `environment.prod.ts` (the `with` target of `fileReplacements`)!
        proj.write(
            "src/environments/environment.prod.ts",
            "export const environment = { production: true, apiBase: 'https://v2.prod.example.com' };\n",
        );
        let rebuild_res_2 = compiler.rebuild(vec![env_prod.as_str().to_owned()]);
        assert_eq!(rebuild_res_2.exit_code, 0);
        let env_js_v2 = compiler
            .get_emitted_js(env_dev.as_str().to_owned())
            .expect("env JS after prod replacement edit");
        assert!(
            env_js_v2.contains("https://v2.prod.example.com"),
            "expected updated prod URL in environment.ts JS:\n{env_js_v2}"
        );

        // 5. Incremental rebuild #3: introduce a strict template type error, then fix it in rebuild #4!
        proj.write(
            "src/app/app.component.html",
            "<div>{{ nonExistentProperty }}</div>",
        );
        let rebuild_err = compiler.rebuild(vec![app_html.as_str().to_owned()]);
        assert_eq!(rebuild_err.exit_code, 1);
        assert!(rebuild_err.emitted_files.is_empty());
        assert!(!compiler.get_diagnostics().is_empty());
        assert!(
            compiler.get_diagnostics().iter().any(|d| d.code == 2339),
            "expected TS2339 template diagnostic, got: {:#?}",
            compiler.get_diagnostics()
        );

        // Fix the template error and verify full recovery!
        proj.write(
            "src/app/app.component.html",
            "<main class=\"recovered\">Recovered {{ title | badgeLabel }}</main>",
        );
        let rebuild_recovered = compiler.rebuild(vec![app_html.as_str().to_owned()]);
        assert_eq!(
            rebuild_recovered.exit_code, 0,
            "expected clean recovery, got: {:#?}",
            rebuild_recovered.diagnostics
        );
        assert!(compiler.get_diagnostics().is_empty());
        assert_eq!(rebuild_recovered.emitted_files.len(), 1);
        let recovered_js = compiler
            .get_emitted_js(app_ts.as_str().to_owned())
            .expect("recovered app JS");
        assert!(recovered_js.contains("Recovered "));
    }

    #[test]
    fn ngrs_program_handles_angular21_outdir_without_rootdir_and_inline_scss() {
        let proj = TempProjectGuard::new("ng21_inline_scss");
        proj.write(
            "src/styles/_tokens.scss",
            "$card-bg: #1e293b;\n@mixin rounded { border-radius: 12px; }\n",
        );
        let card_ts = proj.write(
            "src/app/card.component.ts",
            r"
            import { Component } from '@angular/core';

            @Component({
                selector: 'app-card',
                template: '<div class=card>Ready</div>',
                styles: `@use '../styles/tokens' as t; .card { @include t.rounded; background: t.$card-bg; }`,
            })
            export class CardComponent {}
            ",
        );
        let tsconfig = proj.write(
            "tsconfig.app.json",
            r#"{
                "compilerOptions": {
                    "target": "ES2022",
                    "module": "preserve",
                    "experimentalDecorators": true,
                    "strict": true,
                    "noLib": true,
                    "outDir": "./out-tsc/app"
                },
                "include": ["src/**/*.ts"]
            }"#,
        );

        let mut compiler = NgrsProgram::open(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                inline_style_language: Some("scss".to_owned()),
                ..NgrsProgramOptions::default()
            }),
        )
        .expect("NgrsProgram::open should succeed");

        let diags = compiler.get_diagnostics();
        assert!(
            diags.is_empty(),
            "expected zero TS5011 or Angular diagnostics, got: {diags:#?}"
        );
        let card_js = compiler
            .get_emitted_js(card_ts.as_str().to_owned())
            .expect("expected emitted JS for card.component.ts");
        assert!(card_js.contains("border-radius: 12px"));
        assert!(card_js.contains("#1e293b"));
        assert!(card_js.contains(".card[_ngcontent-%COMP%]"));
    }

    #[test]
    fn ngrs_program_one_shot_deferred_typecheck_fast_path() {
        let proj = TempProjectGuard::new("oneshot_deferred");
        proj.write(
            "src/styles/_tokens.scss",
            "$accent: #0b57d0;\n",
        );
        proj.write(
            "src/app/hero.component.scss",
            "@use '../styles/tokens' as *;\n.hero { color: $accent; }\n",
        );
        proj.write(
            "src/app/hero.component.html",
            "<header class=\"hero\">{{ heading }}</header>",
        );
        let hero_ts = proj.write(
            "src/app/hero.component.ts",
            r"
            import { Component } from '@angular/core';
            @Component({
                selector: 'app-hero',
                templateUrl: './hero.component.html',
                styleUrl: './hero.component.scss',
            })
            export class HeroComponent {
                heading = 'Fast Build';
            }
            ",
        );
        let tsconfig = proj.write(
            "tsconfig.app.json",
            r#"{
                "compilerOptions": {
                    "target": "ES2022",
                    "module": "ES2022",
                    "moduleResolution": "bundler",
                    "experimentalDecorators": true,
                    "strict": true,
                    "noLib": true
                },
                "files": ["src/app/hero.component.ts"],
                "angularCompilerOptions": {
                    "strictTemplates": true
                }
            }"#,
        );

        let mut compiler = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(false),
                source_map: Some(false),
                emit_dts: Some(false),
                defer_typecheck: Some(true),
                one_shot: Some(true),
                track_resources: Some(false),
                ..NgrsProgramOptions::default()
            }),
            true,
        )
        .expect("one_shot open_internal should succeed");

        let emitted = compiler
            .get_emitted_module(hero_ts.as_str().to_owned())
            .expect("expected emitted module in one_shot mode");
        assert!(emitted.code.contains("ɵɵdefineComponent"));
        assert!(emitted.code.contains(".hero[_ngcontent-%COMP%]"));
        assert!(emitted.code.contains("#0b57d0"));
        assert!(emitted.map.is_none());

        let real_hero_ts = proj.os_fs.realpath(&hero_ts).unwrap();
        assert_eq!(
            compiler
                .get_emitted_module(real_hero_ts.as_str().to_owned())
                .map(|m| m.code),
            Some(emitted.code)
        );

        let diags = compiler
            .finish_deferred_typecheck()
            .expect("finish_deferred_typecheck should succeed");
        assert!(diags.is_empty(), "expected zero diagnostics, got: {diags:#?}");

        // Also verify strict template errors still surface accurately in one_shot + defer_typecheck!
        proj.write(
            "src/app/hero.component.html",
            "<header class=\"hero\">{{ missingProp }}</header>",
        );
        let mut bad_compiler = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(false),
                source_map: Some(false),
                emit_dts: Some(false),
                defer_typecheck: Some(true),
                one_shot: Some(true),
                track_resources: Some(false),
                ..NgrsProgramOptions::default()
            }),
            true,
        )
        .expect("one_shot open_internal should succeed");
        let bad_diags = bad_compiler
            .finish_deferred_typecheck()
            .expect("finish_deferred_typecheck should return diagnostics");
        assert!(
            bad_diags.iter().any(|d| d.code == 2339),
            "expected TS2339 in one_shot deferred diagnostics, got: {bad_diags:#?}"
        );
    }

    #[test]
    fn compile_sass_source_with_deps_supports_node_modules_tilde_and_url_rebasing() {
        let proj = TempProjectGuard::new("sass_source_deps_rebase");
        proj.write(
            "node_modules/@acme/design-tokens/_index.scss",
            "$brand-color: #6366f1;\n",
        );
        proj.write(
            "node_modules/legacy-ui/_vars.scss",
            "$legacy-border: #10b981;\n",
        );
        proj.write("src/styles/fonts/Inter.woff2", "FAKEFONT");
        let fonts_partial = proj.write(
            "src/styles/fonts/_typography.scss",
            r"
            @font-face {
                font-family: 'Inter';
                src: url('./Inter.woff2?v=4#iefix') format('woff2'),
                     url('/static/abs.woff2') format('woff2'),
                     url('data:font/woff2;base64,AAAA') format('woff2');
            }
            ",
        );
        let styles_entry = proj.os_fs.join_str(proj.dir.as_str(), &["src/styles.scss"]);

        let source = r"
            @use '@acme/design-tokens' as dt;
            @use './styles/fonts/typography';
            $injected: 16px;
            @import '~legacy-ui/vars';

            body {
                font-size: $injected;
                color: dt.$brand-color;
                border-color: $legacy-border;
            }
        ";

        let res = compile_sass_source_with_deps(
            source.to_owned(),
            styles_entry.as_str().to_owned(),
            None,
            Some(false),
            Some(false),
        )
        .expect("compile_sass_source_with_deps should succeed without JS sass");

        assert!(res.css.contains("#6366f1"), "expected @acme/design-tokens color in CSS: {}", res.css);
        assert!(res.css.contains("#10b981"), "expected ~legacy-ui/vars color in CSS: {}", res.css);
        assert!(res.css.contains("font-size: 16px"), "expected in-memory source variable: {}", res.css);
        assert!(
            res.css.contains("./styles/fonts/Inter.woff2?v=4#iefix")
                || res.css.contains("styles/fonts/Inter.woff2?v=4#iefix"),
            "expected subdirectory relative url() to be rebased to src/styles.scss root, got:\n{}",
            res.css
        );
        assert!(res.css.contains("/static/abs.woff2"));
        assert!(res.css.contains("data:font/woff2;base64,AAAA"));

        let canon_fonts = normalize_forward_slashes(
            &std::fs::canonicalize(fonts_partial.as_str())
                .unwrap()
                .to_string_lossy(),
        );
        assert!(
            res.loaded_files.contains(&canon_fonts),
            "expected _typography.scss in loaded_files, got: {:?}",
            res.loaded_files
        );
        assert!(
            !res.loaded_files.iter().any(|f| f.ends_with("/src/styles.scss")),
            "in-memory entry_override should not duplicate entry path in loaded_files: {:?}",
            res.loaded_files
        );
    }

    #[test]
    fn compile_sass_source_with_deps_resolves_explicit_css_and_scss_extensions_via_load_paths() {
        let proj = TempProjectGuard::new("sass_explicit_ext_load_paths");
        proj.write("node_modules/primeicons/fonts/primeicons.woff2", "FAKEWOFF2");
        let primeicons_css = proj.write(
            "node_modules/primeicons/primeicons.css",
            "@font-face { font-family: 'primeicons'; src: url('./fonts/primeicons.woff2?v=7') format('woff2'); }\n.pi { speak: none; }\n",
        );
        proj.write(
            "node_modules/primeflex/src/_variables.scss",
            "$pf-gap: 12px;\n",
        );
        let primeflex_scss = proj.write(
            "node_modules/primeflex/primeflex.scss",
            "@import './src/variables';\n.flex-gap { gap: $pf-gap; }\n",
        );
        let ckeditor_css = proj.write(
            "node_modules/ckeditor5/dist/ckeditor5.css",
            ".ck-editor__editable { min-height: 120px; }\n",
        );
        let local_ck_scss = proj.write(
            "src/app/shared/ui/ck-editor/ck-editor.scss",
            ".ck-wrapper { border-radius: 6px; }\n",
        );
        let styles_entry = proj.os_fs.join_str(proj.dir.as_str(), &["src/styles.scss"]);

        let source = r"
            @use 'primeicons/primeicons.css';
            @use 'primeflex/primeflex.scss';
            @use 'node_modules/ckeditor5/dist/ckeditor5.css';
            @use 'src/app/shared/ui/ck-editor/ck-editor.scss';
        ";

        let res = compile_sass_source_with_deps(
            source.to_owned(),
            styles_entry.as_str().to_owned(),
            Some(vec![proj.dir.as_str().to_owned()]),
            Some(false),
            Some(false),
        )
        .expect("compile_sass_source_with_deps should resolve explicit .css/.scss via load_paths");

        assert!(res.css.contains(".pi"), "expected primeicons CSS: {}", res.css);
        assert!(
            res.css.contains("../node_modules/primeicons/fonts/primeicons.woff2?v=7"),
            "expected primeicons.woff2 url() rebased relative to src/styles.scss: {}",
            res.css
        );
        assert!(res.css.contains("gap: 12px"), "expected primeflex SCSS: {}", res.css);
        assert!(res.css.contains(".ck-editor__editable"), "expected ckeditor5 CSS: {}", res.css);
        assert!(res.css.contains(".ck-wrapper"), "expected workspace-relative SCSS: {}", res.css);

        for expected_file in [primeicons_css, primeflex_scss, ckeditor_css, local_ck_scss] {
            let canon = normalize_forward_slashes(
                &std::fs::canonicalize(expected_file.as_str())
                    .unwrap()
                    .to_string_lossy(),
            );
            assert!(
                res.loaded_files.contains(&canon),
                "expected {canon} in loaded_files, got: {:?}",
                res.loaded_files
            );
        }
    }

    #[test]
    fn ngrs_program_auto_detects_angular_19_and_supports_emit_on_error_for_dev_server() {
        let proj = TempProjectGuard::new("ng19_compat_and_emit_on_error");
        let core_v19_dts = DEFAULT_ANGULAR_CORE_DTS.replace(
            "export declare function ɵassertType<T>(value: unknown): asserts value is T;",
            "",
        );
        proj.write("node_modules/@angular/core/index.d.ts", &core_v19_dts);
        proj.write(
            "node_modules/@angular/core/package.json",
            r#"{"name": "@angular/core", "version": "19.2.21", "typings": "./index.d.ts"}"#,
        );
        proj.write(
            "__dom_stub.d.ts",
            r"
            interface Event { target: EventTarget | null; }
            interface EventTarget {}
            interface KeyboardEvent extends Event { key: string; }
            interface HTMLElementEventMap { input: Event; keyup: KeyboardEvent; }
            interface HTMLElement extends EventTarget {
                addEventListener<K extends keyof HTMLElementEventMap>(type: K, listener: (ev: HTMLElementEventMap[K]) => any): void;
                addEventListener(type: string, listener: (ev: Event) => void): void;
            }
            interface HTMLInputElement extends HTMLElement { value: string; }
            interface HTMLElementTagNameMap { input: HTMLInputElement; }
            declare var document: { createElement<K extends keyof HTMLElementTagNameMap>(tag: K): HTMLElementTagNameMap[K]; createElement(tag: string): HTMLElement; };
            ",
        );
        let app_ts = proj.write(
            "src/app/app.component.ts",
            r#"
            import { Component, Directive, HostListener } from '@angular/core';

            @Directive({ selector: '[appEnter]' })
            export class EnterDirective {
                @HostListener('keyup.enter', ['$event'])
                onEnter(event: KeyboardEvent) {}
            }

            @Component({
                selector: 'app-root',
                imports: [EnterDirective],
                template: `<input appEnter (input)="onInput($event)" />`,
            })
            export class AppComponent {
                onInput(_ev: Event) {}
            }
            "#,
        );
        let broken_svc_ts = proj.write(
            "src/app/broken.service.ts",
            r"
            import { Injectable } from '@angular/core';

            @Injectable({ providedIn: 'root' })
            export class BrokenService {
                getItem<T>(): T {
                    return 'not-assignable-to-T';
                }
            }
            ",
        );
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
                "compilerOptions": {
                    "target": "ES2022",
                    "module": "ES2022",
                    "moduleResolution": "bundler",
                    "strict": true,
                    "noLib": true,
                    "experimentalDecorators": true
                },
                "angularCompilerOptions": {
                    "strictTemplates": true
                },
                "files": ["__dom_stub.d.ts", "src/app/app.component.ts", "src/app/broken.service.ts"]
            }"#,
        );

        let mut compiler = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(true),
                emit_dts: Some(false),
                emit_on_error: Some(true),
                single_threaded: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal should succeed on Angular 19 project");

        let diags = compiler.get_diagnostics();
        // Zero false-positive `ɵassertType` or `@HostListener('keyup.enter')` diagnostics!
        assert!(
            !diags.iter().any(|d| d.message.contains("ɵassertType")),
            "Angular 19 project must NOT emit ɵassertType errors, got: {diags:#?}"
        );
        assert!(
            !diags.iter().any(|d| d.message.contains("KeyboardEvent")),
            "Angular 19 project must NOT type-check host bindings by default, got: {diags:#?}"
        );
        // Real user TS2322 error in `broken.service.ts` IS still reported!
        assert!(
            diags.iter().any(|d| d.code == 2322),
            "expected TS2322 from BrokenService, got: {diags:#?}"
        );

        // And with `emit_on_error: Some(true)`, Ivy JS IS still emitted for dev-server!
        let app_js = compiler
            .get_emitted_js(app_ts.as_str().to_owned())
            .expect("AppComponent Ivy JS should still be emitted when emit_on_error is true");
        assert!(app_js.contains("ɵcmp"), "expected compiled Ivy ɵcmp in AppComponent JS:\n{app_js}");
        let svc_js = compiler
            .get_emitted_js(broken_svc_ts.as_str().to_owned())
            .expect("BrokenService Ivy JS should still be emitted when emit_on_error is true");
        assert!(svc_js.contains("ɵprov"), "expected compiled Ivy ɵprov in BrokenService JS:\n{svc_js}");
    }

    #[test]
    fn two_way_binding_with_safe_navigation_emits_valid_lhs_for_ng19_and_ng22() {
        for (version, expect_legacy) in [("19.2.21", true), ("22.0.0", false)] {
            let proj = TempProjectGuard::new(&format!("safe_twoway_{version}"));
            proj.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
            proj.write(
                "node_modules/@angular/core/package.json",
                &format!(
                    r#"{{"name": "@angular/core", "version": "{version}", "typings": "./index.d.ts"}}"#
                ),
            );
            proj.write(
                "__dom_stub.d.ts",
                r"
                interface Event {}
                interface HTMLElement {}
                ",
            );
            let step_ts = proj.write(
                "src/app/step.component.ts",
                r#"
                import { Component, Directive, EventEmitter, Input, Output } from '@angular/core';

                @Directive({ selector: '[appModel]' })
                export class ModelDirective {
                    @Input() appModel: string = '';
                    @Output() appModelChange = new EventEmitter<string>();
                }

                export interface StepModel {
                    restApiInfo?: { _headers: string; _body: string };
                }

                @Component({
                    selector: 'app-step',
                    imports: [ModelDirective],
                    template: `
                        @if (step) {
                            <input [(appModel)]="step?.restApiInfo!._headers" (click)="step?.restApiInfo!._body = 'x'" />
                        }
                    `,
                })
                export class StepComponent {
                    step?: StepModel;
                }
                "#,
            );
            let tsconfig = proj.write(
                "tsconfig.json",
                r#"{
                    "compilerOptions": {
                        "target": "ES2022",
                        "module": "ES2022",
                        "moduleResolution": "bundler",
                        "strict": true,
                        "noLib": true,
                        "experimentalDecorators": true
                    },
                    "angularCompilerOptions": {
                        "strictTemplates": true
                    },
                    "files": ["__dom_stub.d.ts", "src/app/step.component.ts"]
                }"#,
            );

            let compiler = NgrsProgram::open_internal(
                tsconfig.as_str().to_owned(),
                Some(NgrsProgramOptions {
                    hmr: Some(false),
                    emit_dts: Some(false),
                    emit_on_error: Some(true),
                    single_threaded: Some(true),
                    ..NgrsProgramOptions::default()
                }),
                false,
            )
            .expect("NgrsProgram::open_internal should succeed");

            let step_js = compiler
                .get_emitted_js(step_ts.as_str().to_owned())
                .expect("StepComponent JS should be emitted");

            // Must NEVER emit invalid JS optional chain on assignment LHS (`?.restApiInfo._headers =`)!
            assert!(
                !step_js.contains("?.restApiInfo._headers =")
                    && !step_js.contains("?.restApiInfo._body ="),
                "must never emit unparenthesized optional chain on assignment LHS:\n{step_js}"
            );
            if expect_legacy {
                assert!(
                    step_js.contains("== null ? null :") && step_js.contains(")._headers = $event)"),
                    "expected legacy null-safe ternary parenthesized receiver on Ng 19:\n{step_js}"
                );
                assert!(
                    step_js.contains(")._body = \"x\""),
                    "expected parenthesized legacy receiver for click assignment on Ng 19:\n{step_js}"
                );
            } else {
                assert!(
                    step_js.contains("?.restApiInfo)._headers = $event)"),
                    "expected parenthesized optional-chain receiver `(x?.restApiInfo)._headers = $event` on Ng 22:\n{step_js}"
                );
                assert!(
                    step_js.contains("?.restApiInfo)._body = \"x\""),
                    "expected parenthesized optional-chain receiver `(x?.restApiInfo)._body = \"x\"` on Ng 22:\n{step_js}"
                );
            }
        }
    }

    #[test]
    fn multi_threaded_watch_rebuild_stress_never_dangles_scratch_arenas() {
        let proj = TempProjectGuard::new("mt_watch_rebuild_scratch_stress");
        proj.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
        proj.write(
            "node_modules/@angular/core/package.json",
            r#"{"name": "@angular/core", "version": "19.2.21", "typings": "./index.d.ts"}"#,
        );
        proj.write(
            "__dom_stub.d.ts",
            r"
            interface Event {}
            interface HTMLElement {}
            ",
        );

        // Shared generic directive exercising `SharedTcbAdapterCache` + `TransplantedType` + `temp_print`
        // across parallel worker chunks (`jobs.len() > 2`).
        proj.write(
            "src/app/shared.directive.ts",
            r"
            import { Directive, Input } from '@angular/core';

            export interface BadgeConfig<T> {
                label: string;
                payload: T;
            }

            @Directive({ selector: '[appBadge]' })
            export class BadgeDirective<T = number> {
                @Input() appBadge!: BadgeConfig<T>;
            }
            ",
        );

        let broken_svc = proj.write(
            "src/app/broken.service.ts",
            r"
            import { Injectable } from '@angular/core';

            @Injectable({ providedIn: 'root' })
            export class BrokenService {
                read<T>(): T {
                    return 'broken-initial-return';
                }
            }
            ",
        );

        let mut comp_ts_paths = Vec::new();
        let mut comp_html_paths = Vec::new();
        let mut files_json = vec![
            "\"__dom_stub.d.ts\"".to_owned(),
            "\"src/app/shared.directive.ts\"".to_owned(),
            "\"src/app/broken.service.ts\"".to_owned(),
        ];

        for idx in 0..12 {
            let rel_html = format!("src/app/cmp_{idx}.component.html");
            let rel_ts = format!("src/app/cmp_{idx}.component.ts");
            let abs_html = proj.write(
                &rel_html,
                &format!(
                    r#"<div [appBadge]="{{ label: title, payload: {idx} }}">{{{{ title }}}}</div>"#
                ),
            );
            let abs_ts = proj.write(
                &rel_ts,
                &format!(
                    r"
                    import {{ Component }} from '@angular/core';
                    import {{ BadgeDirective }} from './shared.directive';

                    @Component({{
                        selector: 'app-cmp-{idx}',
                        imports: [BadgeDirective],
                        templateUrl: './cmp_{idx}.component.html',
                    }})
                    export class Cmp{idx}Component {{
                        title = 'init-{idx}';
                    }}
                    "
                ),
            );
            comp_html_paths.push(abs_html);
            comp_ts_paths.push(abs_ts);
            files_json.push(format!("\"{rel_ts}\""));
        }

        let tsconfig = proj.write(
            "tsconfig.json",
            &format!(
                r#"{{
                    "compilerOptions": {{
                        "target": "ES2022",
                        "module": "ES2022",
                        "moduleResolution": "bundler",
                        "strict": true,
                        "noLib": true,
                        "experimentalDecorators": true
                    }},
                    "angularCompilerOptions": {{
                        "strictTemplates": true
                    }},
                    "files": [{}]
                }}"#,
                files_json.join(", ")
            ),
        );

        let mut compiler = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(true),
                emit_dts: Some(false),
                emit_on_error: Some(true),
                single_threaded: Some(false),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("initial multi-threaded open should succeed");

        assert!(
            compiler.get_diagnostics().iter().any(|d| d.code == 2322),
            "expected initial TS2322 from BrokenService"
        );

        // Hammer 10 consecutive multi-threaded incremental rebuilds across `.ts` and `.html` edits!
        for round in 0..10 {
            let idx = round % comp_ts_paths.len();
            if round % 2 == 0 {
                std::fs::write(
                    comp_ts_paths[idx].as_str(),
                    format!(
                        r"
                        import {{ Component }} from '@angular/core';
                        import {{ BadgeDirective }} from './shared.directive';

                        @Component({{
                            selector: 'app-cmp-{idx}',
                            imports: [BadgeDirective],
                            templateUrl: './cmp_{idx}.component.html',
                        }})
                        export class Cmp{idx}Component {{
                            title = 'round-{round}';
                        }}
                        "
                    ),
                )
                .unwrap();
                let res = compiler.rebuild(vec![comp_ts_paths[idx].as_str().to_owned()]);
                assert!(
                    compiler
                        .get_emitted_js(comp_ts_paths[idx].as_str().to_owned())
                        .is_some_and(|js| js.contains(&format!("round-{round}"))),
                    "round {round}: expected updated JS for Cmp{idx}Component, diags={:?}",
                    res.diagnostics
                );
            } else {
                std::fs::write(
                    comp_html_paths[idx].as_str(),
                    format!(
                        r#"<div [appBadge]="{{ label: title, payload: {round} }}">round-{round}: {{{{ title }}}}</div>"#
                    ),
                )
                .unwrap();
                let res = compiler.rebuild(vec![comp_html_paths[idx].as_str().to_owned()]);
                assert!(
                    compiler
                        .get_emitted_js(comp_ts_paths[idx].as_str().to_owned())
                        .is_some_and(|js| js.contains(&format!("round-{round}:"))),
                    "round {round}: expected updated template JS for Cmp{idx}Component, diags={:?}",
                    res.diagnostics
                );
            }
        }

        // Finally fix `broken.service.ts` and verify clean `exit_code == 0` recovery!
        std::fs::write(
            broken_svc.as_str(),
            r"
            import { Injectable } from '@angular/core';

            @Injectable({ providedIn: 'root' })
            export class BrokenService {
                read<T>(fallback: T): T {
                    return fallback;
                }
            }
            ",
        )
        .unwrap();
        let recovered = compiler.rebuild(vec![broken_svc.as_str().to_owned()]);
        assert_eq!(
            recovered.exit_code, 0,
            "expected clean recovery after fixing BrokenService, got: {:#?}",
            recovered.diagnostics
        );
    }

    #[test]
    fn napi_diagnostics_expose_related_info_source_line_text_and_sass_deprecation_warnings() {
        let dir = TempProjectGuard::new("napi-rich-diags");
        dir.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
        dir.write(
            "node_modules/@angular/core/package.json",
            r#"{ "name": "@angular/core", "version": "19.2.15", "typings": "./index.d.ts" }"#,
        );
        let tsconfig = dir.write(
            "tsconfig.json",
            r#"{
                "compilerOptions": {
                    "target": "ES2022",
                    "module": "ES2022",
                    "moduleResolution": "bundler",
                    "experimentalDecorators": true,
                    "strict": true
                },
                "angularCompilerOptions": {
                    "strictTemplates": true
                },
                "files": ["src/app.ts"]
            }"#,
        );
        dir.write(
            "src/app.html",
            "<div><used-cmp></used-cmp>{{ selectedImage?.id }}</div>\n",
        );
        dir.write(
            "src/app.scss",
            "$primary: #0252c6;\n.btn {\n  background: darken($primary, 8%);\n}\n",
        );
        dir.write(
            "src/app.ts",
            r"import { Component } from '@angular/core';

@Component({
  selector: 'used-cmp',
  standalone: true,
  template: '<span>ok</span>',
})
export class UsedCmp {}

@Component({
  selector: 'unused-cmp',
  standalone: true,
  template: '<span>unused</span>',
})
export class UnusedCmp {}

@Component({
  selector: 'app-root',
  standalone: true,
  imports: [UsedCmp, UnusedCmp],
  templateUrl: './app.html',
  styleUrl: './app.scss',
})
export class AppComponent {
  selectedImage!: { id: string };
}
",
        );

        let mut prog = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                hmr: Some(true),
                track_resources: Some(true),
                emit_on_error: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal succeeded");

        let diags = prog.get_diagnostics();

        // 1. TS-998113 (`source != "ngtsc"`)
        let unused = diags
            .iter()
            .find(|d| d.code == -998113)
            .expect("expected -998113 UnusedStandaloneImports");
        assert_ne!(unused.source.as_deref(), Some("ngtsc"));
        assert!(
            unused
                .line_text
                .as_deref()
                .is_some_and(|l| l.contains("UnusedCmp"))
        );

        // 2. NG8107 (`source == "ngtsc"`, with `relatedInformation` pointing to `templateUrl: './app.html'`)
        let opt_chain = diags
            .iter()
            .find(|d| d.code == -998107)
            .expect("expected -998107 OptionalChainNotNullable");
        assert_eq!(opt_chain.source.as_deref(), Some("ngtsc"));
        let rel = opt_chain
            .related_information
            .as_ref()
            .expect("expected relatedInformation on external template NG8107");
        assert!(
            rel.iter()
                .any(|r| r.message.contains("occurs in the template of component AppComponent.")),
            "expected template relatedInformation, got: {rel:#?}"
        );

        // 3. Two `[plugin angular-sass]` Deprecation warnings on `darken($primary, 8%)`
        let sass_warns: Vec<_> = diags
            .iter()
            .filter(|d| d.plugin.as_deref() == Some("angular-sass"))
            .collect();
        assert_eq!(sass_warns.len(), 2, "expected 2 sass deprecation warnings, got: {diags:#?}");
        assert_eq!(sass_warns[0].message, "Deprecation");
        assert_eq!(sass_warns[0].line, Some(3));
        assert_eq!(sass_warns[0].character, Some(14));
    }

    #[test]
    fn ngrs_program_emits_ast_accurate_source_maps_after_typescript_erasure() {
        let proj = TempProjectGuard::new("ngrs_ast_sourcemap");
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "sourceMap": true
  },
  "files": ["src/sample.spec.ts"]
}"#,
        );
        proj.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);
        // Put 25 lines of erased TypeScript interfaces at the top so generated JS line != TS line!
        let mut spec_src = String::new();
        spec_src.push_str("export interface DummyConfig {\n");
        for i in 0..22 {
            let _ = writeln!(spec_src, "  field{i}: string;");
        }
        spec_src.push_str("}\n");
        // Line 25 (0-indexed 24) is blank, line 26 (0-indexed 25) has `export function runSpecCheck()`
        spec_src.push('\n');
        spec_src.push_str("export function runSpecCheck(input: DummyConfig): number {\n");
        spec_src.push_str("  const failingAssertionLine = input.field0.length + 1;\n");
        spec_src.push_str("  return failingAssertionLine;\n");
        spec_src.push_str("}\n");
        let spec_path = proj.write("src/sample.spec.ts", &spec_src);

        let prog = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                source_map: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal succeeded");

        let emitted = prog
            .get_emitted_module(spec_path.as_str().to_owned())
            .expect("expected emitted module for sample.spec.ts");
        let map_json = emitted
            .map
            .as_deref()
            .expect("expected VLQ source map JSON");
        let raw_map = RawSourceMap::from_json(map_json).expect("valid Source Map v3 JSON");
        let decoded = raw_map.decode_mappings().expect("valid VLQ mappings");

        let gen_lines: Vec<&str> = emitted.code.lines().collect();
        let gen_line_idx = gen_lines
            .iter()
            .position(|l| l.contains("failingAssertionLine ="))
            .expect("expected failingAssertionLine in emitted JS");
        // Because 24 lines of `interface DummyConfig` were erased, `gen_line_idx` is ~1 while TS line is 26 (0-indexed)!
        assert!(
            gen_line_idx < 5,
            "expected interface erasure to place statement near top of JS, got line {gen_line_idx}:\n{}",
            emitted.code
        );
        let expected_orig_line = spec_src
            .lines()
            .position(|l| l.contains("failingAssertionLine ="))
            .unwrap();
        let segs_on_line = &decoded[gen_line_idx];
        assert!(
            segs_on_line
                .iter()
                .any(|seg| seg.source_line == Some(expected_orig_line)),
            "expected generated line {gen_line_idx} to map to TS line {expected_orig_line}, got segments: {segs_on_line:?}"
        );
    }

    #[test]
    fn ngrs_program_separates_external_template_sourcemap_and_excludes_decorator_and_comment_lines() {
        let proj = TempProjectGuard::new("ngrs_coverage_sourcemap_parity");
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "useDefineForClassFields": false,
    "sourceMap": true
  },
  "files": ["src/layout.component.ts"]
}"#,
        );
        proj.write("node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS);

        let mut html_src = String::from(
            "<div class=\"wrap\">\n  <button (click)=\"onAction()\">One</button>\n  <button (click)=\"onOther()\">Two</button>\n",
        );
        for i in 0..35 {
            let _ = writeln!(
                html_src,
                "  <p class=\"row-{i}\">Long template line {i} exceeding TypeScript file length</p>"
            );
        }
        html_src.push_str("</div>\n");
        proj.write("src/layout.component.html", &html_src);

        let ts_src = [
            "// 1: header comment",
            "import { Component } from '@angular/core';",
            "",
            "@Component({",
            "  selector: 'app-layout',",
            "  standalone: true,",
            "  templateUrl: './layout.component.html',",
            "})",
            "export class LayoutComponent {",
            "  count = 0;",
            "  // 11: comment inside class body",
            "  onAction() {",
            "    this.count += 1;",
            "  }",
            "  /* 15: block comment */",
            "  onOther() {",
            "    return this.count;",
            "  }",
            "}",
            "",
        ]
        .join("\n");
        let ts_path = proj.write("src/layout.component.ts", &ts_src);

        let prog = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                source_map: Some(true),
                support_test_bed: Some(true),
                support_jit_mode: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal succeeded");

        let emitted = prog
            .get_emitted_module(ts_path.as_str().to_owned())
            .expect("expected emitted module for layout.component.ts");
        let map_json = emitted.map.as_deref().expect("expected source map JSON");
        let raw_map = RawSourceMap::from_json(map_json).expect("valid Source Map v3 JSON");
        assert_eq!(
            raw_map.sources,
            vec![
                "layout.component.ts".to_owned(),
                "layout.component.html".to_owned()
            ],
            "expected both .ts and external .html in sources"
        );

        let decoded = raw_map.decode_mappings().expect("valid VLQ mappings");
        let gen_lines: Vec<&str> = emitted.code.lines().collect();

        // Template listener functions MUST map to source_idx == 1 (`layout.component.html`), never 0 (`layout.component.ts`)
        let listener_lines: Vec<usize> = gen_lines
            .iter()
            .enumerate()
            .filter_map(|(idx, l)| l.contains("_listener(").then_some(idx))
            .collect();
        assert_eq!(listener_lines.len(), 2, "expected 2 template click listeners");
        for l_idx in listener_lines {
            assert!(
                decoded[l_idx].iter().all(|seg| seg.source_index != Some(0)),
                "template listener line {l_idx} must not map to .ts: {:?}",
                decoded[l_idx]
            );
            assert!(
                decoded[l_idx].iter().any(|seg| seg.source_index == Some(1)),
                "template listener line {l_idx} must map to .html: {:?}",
                decoded[l_idx]
            );
        }

        // Collect all 1-based `.ts` lines referenced by `source_index == Some(0)`
        let mut ts_lines_1based: Vec<usize> = decoded
            .iter()
            .flat_map(|row| row.iter())
            .filter(|seg| seg.source_index == Some(0))
            .filter_map(|seg| seg.source_line.map(|l| l + 1))
            .collect();
        ts_lines_1based.sort_unstable();
        ts_lines_1based.dedup();

        // Decorator lines 4..=8, comment/blank lines 1, 3, 11, 15, and post-EOF line 20 must have ZERO mappings!
        for forbidden in [1usize, 3, 4, 5, 6, 7, 8, 11, 15, 20] {
            assert!(
                !ts_lines_1based.contains(&forbidden),
                "forbidden non-code/decorator .ts line {forbidden} received source-map segment! mapped lines: {ts_lines_1based:?}"
            );
        }
    }

    #[test]
    fn ngrs_program_wraps_circular_ng_module_imports_in_forward_ref() {
        let proj = TempProjectGuard::new("ngrs_circular_ngmodule");
        let tsconfig = proj.write(
            "tsconfig.json",
            r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true
  },
  "files": ["src/index.ts", "src/direct-a.ts", "src/direct-b.ts", "src/acyclic.ts"]
}"#,
        );
        proj.write(
            "node_modules/@angular/core/index.d.ts",
            &format!(
                "{DEFAULT_ANGULAR_CORE_DTS}\n\
export interface NgModule {{ declarations?: any[]; imports?: any[]; exports?: any[]; providers?: any[]; }}\n\
export declare function NgModule(meta?: NgModule): ClassDecorator;\n\
export declare function forwardRef(fn: () => any): any;\n\
export declare function ɵɵdefineNgModule(def: any): any;\n\
export declare function ɵɵdefineInjector(def: any): any;\n\
export declare function ɵɵsetNgModuleScope(type: any, scope: any): void;\n"
            ),
        );

        // 1. Barrel-mediated cycle: index.ts re-exports mod-a & mod-b; mod-a imports ModuleB via ./index
        let mod_a = proj.write(
            "src/mod-a.ts",
            r"import { NgModule } from '@angular/core';
import { ModuleB } from './index';

@NgModule({ imports: [ModuleB] })
export class ModuleA {}
",
        );
        proj.write(
            "src/mod-b.ts",
            r"import { NgModule } from '@angular/core';
@NgModule({})
export class ModuleB {}
",
        );
        proj.write(
            "src/index.ts",
            r"export * from './mod-a';
export * from './mod-b';
",
        );

        // 2. Direct non-barrel cycle: direct-a <-> direct-b
        let direct_a = proj.write(
            "src/direct-a.ts",
            r"import { NgModule } from '@angular/core';
import { DirectB } from './direct-b';

@NgModule({ imports: [DirectB] })
export class DirectA {}
",
        );
        proj.write(
            "src/direct-b.ts",
            r"import { NgModule } from '@angular/core';
import { DirectA } from './direct-a';

export const DIRECT_REF = () => DirectA;

@NgModule({})
export class DirectB {}
",
        );

        // 3. Acyclic module: should NOT wrap in forwardRef
        proj.write(
            "src/leaf.ts",
            r"import { NgModule } from '@angular/core';
@NgModule({})
export class LeafModule {}
",
        );
        let acyclic = proj.write(
            "src/acyclic.ts",
            r"import { NgModule } from '@angular/core';
import { LeafModule } from './leaf';

@NgModule({ imports: [LeafModule] })
export class AcyclicModule {}
",
        );

        let prog = NgrsProgram::open_internal(
            tsconfig.as_str().to_owned(),
            Some(NgrsProgramOptions {
                support_jit_mode: Some(true),
                support_test_bed: Some(true),
                ..NgrsProgramOptions::default()
            }),
            false,
        )
        .expect("NgrsProgram::open_internal succeeded");

        let mod_a_js = prog
            .get_emitted_module(mod_a.as_str().to_owned())
            .expect("emitted mod-a.ts")
            .code;
        assert!(
            mod_a_js.contains("forwardRef(() => ModuleB)"),
            "expected barrel-cyclic ModuleA ɵinj.imports to use forwardRef, got:\n{mod_a_js}"
        );
        assert!(
            mod_a_js.contains("imports: () => [ModuleB]"),
            "expected barrel-cyclic ModuleA ɵɵsetNgModuleScope to use lazy getter, got:\n{mod_a_js}"
        );

        let direct_a_js = prog
            .get_emitted_module(direct_a.as_str().to_owned())
            .expect("emitted direct-a.ts")
            .code;
        assert!(
            direct_a_js.contains("forwardRef(() => DirectB)"),
            "expected direct-cyclic DirectA ɵinj.imports to use forwardRef, got:\n{direct_a_js}"
        );
        assert!(
            direct_a_js.contains("imports: () => [DirectB]"),
            "expected direct-cyclic DirectA ɵɵsetNgModuleScope to use lazy getter, got:\n{direct_a_js}"
        );

        let acyclic_js = prog
            .get_emitted_module(acyclic.as_str().to_owned())
            .expect("emitted acyclic.ts")
            .code;
        assert!(
            !acyclic_js.contains("forwardRef"),
            "acyclic module should NOT wrap imports in forwardRef, got:\n{acyclic_js}"
        );
    }

    #[test]
    fn transform_angular_files_handles_stub_classes_without_nameresolver_panic() {
        let out = transform_angular_files(
            vec![VirtualFile {
                path: "/src/stub.spec.ts".to_owned(),
                content: r"
import { Component, Input } from '@angular/core';
class BaseStub {}

@Component({ selector: 'stub-cmp', standalone: true, template: '' })
class StubCmp extends BaseStub {
  @Input() label = 'hi';
  constructor(public name: string) { super(); }
  greet() { return this.name + this.label; }
}

const mockProvider = {
  provide: 'SVC',
  useClass: class MockSvc<T> {
    val!: T;
    run(x: T) { return x; }
  }
};
export { StubCmp, mockProvider };
"
                .to_owned(),
            }],
            None,
        );
        assert_eq!(out.files.len(), 1);
        assert!(out.files[0].js.contains("StubCmp"));
        assert!(out.files[0].js.contains("MockSvc"));
    }


    #[test]
    fn rust_core_consolidation_exports_work_end_to_end() {
        // 1. wrap_pure_decorated_classes
        let raw_dec = "export class UnusedService {\n  run() { return 1; }\n}\nUnusedService = __decorate([Injectable()], UnusedService);\n";
        let wrapped = wrap_pure_decorated_classes(raw_dec.to_owned());
        assert!(wrapped.contains("/*#__PURE__*/ (() => {"), "got:\n{wrapped}");
        assert!(wrapped.contains("return UnusedService;"));

        // 2. strip_jsonc preserves /* inside strings while stripping comments & trailing commas
        let jsonc = r#"{
          // line comment
          "paths": { "@app/*": ["src/app/*"], }, /* block */
        }"#;
        let stripped = strip_jsonc(jsonc.to_owned());
        let parsed_json: serde_json::Value = serde_json::from_str(&stripped).expect("valid json");
        assert_eq!(parsed_json["paths"]["@app/*"][0], "src/app/*");

        // 3. rollup_apf_entry_point_dts & group_apf_entry_points_by_topo_wave
        let waves = group_apf_entry_points_by_topo_wave(vec![
            apf_package_napi::NapiApfEntryPointDep {
                module_name: "@my/ui/card".to_owned(),
                deps: vec!["@my/ui".to_owned()],
            },
            apf_package_napi::NapiApfEntryPointDep {
                module_name: "@my/ui".to_owned(),
                deps: vec![],
            },
        ])
        .expect("acyclic waves");
        assert_eq!(waves, vec![vec!["@my/ui"], vec!["@my/ui/card"]]);

        let rolled = rollup_apf_entry_point_dts(
            "public-api.d.ts".to_owned(),
            vec![
                EmittedDtsFile {
                    path: "public-api.d.ts".to_owned(),
                    dts: "export * from './lib/button.component';\n".to_owned(),
                },
                EmittedDtsFile {
                    path: "lib/button.component.d.ts".to_owned(),
                    dts: "import * as i0 from '@angular/core';\nexport declare class ButtonComponent {\n  static ɵcmp: i0.ɵɵComponentDeclaration<ButtonComponent, 'ui-btn', never, {}, {}, never, never, true, never>;\n}\n".to_owned(),
                },
            ],
        )
        .expect("rolled dts");
        assert!(rolled.contains("import * as i0 from '@angular/core';"), "got:\n{rolled}");
        assert!(rolled.contains("export declare class ButtonComponent"), "got:\n{rolled}");

        // 4. format_esbuild_diagnostics & format_diagnostics_summary
        let diag = NgrsDiagnostic {
            code: -998001,
            category: "error".to_owned(),
            message: "Unknown property 'bad'.".to_owned(),
            file: Some("/workspace/src/app.component.html".to_owned()),
            start: Some(5),
            length: Some(3),
            line: Some(1),
            column: Some(6),
            character: Some(5),
            line_text: Some("<div [bad]=\"1\"></div>".to_owned()),
            source: Some("ngtsc".to_owned()),
            plugin: Some("angular-compiler".to_owned()),
            related_information: None,
        };
        let esb = format_esbuild_diagnostics(
            vec![diag.clone()],
            Some(diagnostics_format_napi::NapiFormatDiagnosticsOptions {
                root_dir: Some("/workspace".to_owned()),
                colors: Some(false),
            }),
        );
        assert_eq!(esb.errors.len(), 1);
        assert!(esb.errors[0].contains("✘ [ERROR] NG8001: Unknown property 'bad'."));
        assert!(esb.errors[0].contains("src/app.component.html:1:5:"));

        let summary = format_diagnostics_summary(vec![diag], Some("/workspace".to_owned()));
        assert_eq!(summary.errors.len(), 1);
        assert!(summary.errors[0].contains("NG998001"));

        // 5. discover_angular_static_routes & extract_third_party_licenses
        let tmp_dir = std::env::temp_dir().join(format!(
            "ngrs-consolidation-test-{}",
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let app_dir = tmp_dir.join("src/app");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::write(
            app_dir.join("app.routes.ts"),
            "export const routes = [{ path: '', pathMatch: 'full', redirectTo: 'home' }, { path: 'home' }, { path: 'users/:id' }];\n",
        )
        .unwrap();
        let discovered = discover_angular_static_routes(tmp_dir.join("src").to_string_lossy().into_owned());
        assert!(discovered.discovered.contains(&"/".to_owned()));
        assert!(discovered.discovered.contains(&"/home".to_owned()));
        assert!(
            discovered
                .static_redirects
                .iter()
                .any(|r| r.from == "/" && r.to == "/home")
        );

        let pkg_dir = tmp_dir.join("node_modules/demo-lib");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(
            pkg_dir.join("package.json"),
            r#"{"name":"demo-lib","version":"1.0.0","license":"MIT"}"#,
        )
        .unwrap();
        std::fs::write(pkg_dir.join("LICENSE"), "MIT License Body").unwrap();
        let licenses = extract_third_party_licenses(
            vec![pkg_dir.join("fesm2022/demo-lib.mjs").to_string_lossy().into_owned()],
            tmp_dir.to_string_lossy().into_owned(),
        );
        assert!(licenses.contains("Package: demo-lib"));
        assert!(licenses.contains("MIT License Body"));

        let model_json = build_bundle_analysis_model_json(
            analyzer_licenses_napi::NapiBundleAnalysisInput {
                project_name: Some("demo".to_owned()),
                workspace_root: Some(tmp_dir.to_string_lossy().into_owned()),
                chunks: vec![analyzer_licenses_napi::NapiBundleChunkInput {
                    path: "main.js".to_owned(),
                    name: Some("main".to_owned()),
                    initial: Some(true),
                    size: 26,
                    contents: Some("console.log('hello ngrs');".to_owned()),
                    brotli_size: Some(20),
                    modules: None,
                }],
            },
        );
        let model: serde_json::Value = serde_json::from_str(&model_json).unwrap();
        assert_eq!(model["projectName"], "demo");
        assert_eq!(model["totals"]["bundleCount"], 1);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
