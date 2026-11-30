//! Real-disk end-to-end integration tests for the compiled `ngrs` CLI binary and watch mode.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ngrs_ngtsc::core::DEFAULT_ANGULAR_CORE_DTS;
use ngrs_ngtsc::diagnostics::NgDiagnosticCategory;
use ngrs_ngtsc::file_system::{FileSystem, OsFileSystem, set_file_system};
use ngrs_ngtsc::perform_watch::{FsPerformWatchHost, PerformWatchHost, perform_watch_compilation};

static NEXT_TEMP_ID: AtomicUsize = AtomicUsize::new(1);

/// Isolated temporary project directory on real OS disk that removes itself on `Drop`.
struct TempProjectDir {
    root: PathBuf,
}

impl TempProjectDir {
    fn new(prefix: &str) -> Self {
        let seq = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir_name = format!("ngrs_cli_e2e_{prefix}_{}_{seq}_{nanos}", std::process::id());
        let raw_root = std::env::temp_dir().join(dir_name);
        let _ = fs::remove_dir_all(&raw_root);
        fs::create_dir_all(&raw_root).expect("failed to create temp project directory");
        let root = fs::canonicalize(&raw_root).unwrap_or(raw_root);

        let proj = Self { root };
        proj.write_file(
            "node_modules/@angular/core/index.d.ts",
            DEFAULT_ANGULAR_CORE_DTS,
        );
        proj
    }

    fn join(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write_file(&self, rel: &str, contents: &str) -> PathBuf {
        let full = self.root.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("failed to create parent directory");
        }
        fs::write(&full, contents).expect("failed to write test fixture file");
        full
    }

    fn read_file(&self, rel: &str) -> String {
        let full = self.root.join(rel);
        fs::read_to_string(&full)
            .unwrap_or_else(|e| panic!("failed to read '{}': {e}", full.display()))
    }
}

impl Drop for TempProjectDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn run_ngrs(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ngrs"))
        .args(args)
        .output()
        .expect("failed to spawn ngrs binary")
}

// ============================================================================
// Test 1 — `ngc`-style Full Project Build (`ngrs -p <dir>/tsconfig.json`)
// ============================================================================

#[test]
fn test_1_ngc_full_project_build_emits_ivy_js_scoped_css_and_dts_on_disk() {
    let proj = TempProjectDir::new("full_build");

    proj.write_file(
        "src/counter.component.ts",
        r"
import { Component, Input } from '@angular/core';

@Component({
    selector: 'app-counter',
    template: '<span class=badge>Count: {{ count }}</span>',
    styles: ['.badge { font-weight: bold; }'],
})
export class CounterComponent {
    @Input() count: number = 0;
}
",
    );

    proj.write_file(
        "src/dashboard.component.html",
        r#"<section class="panel">
    <h2>{{ heading }}</h2>
    <app-counter [count]="total" />
</section>"#,
    );

    proj.write_file(
        "src/dashboard.component.css",
        ":host { display: block; } .panel { border: 1px solid navy; }",
    );

    proj.write_file(
        "src/dashboard.component.ts",
        r"
import { Component } from '@angular/core';
import { CounterComponent } from './counter.component';

@Component({
    selector: 'app-dashboard',
    imports: [CounterComponent],
    templateUrl: './dashboard.component.html',
    styleUrls: ['./dashboard.component.css'],
})
export class DashboardComponent {
    heading = 'Analytics';
    total = 42;
}
",
    );

    let tsconfig = proj.write_file(
        "tsconfig.json",
        r#"{
    "compilerOptions": {
        "target": "es2022",
        "module": "es2022",
        "moduleResolution": "bundler",
        "experimentalDecorators": true,
        "strict": true,
        "declaration": true,
        "noLib": true,
        "rootDir": "./src",
        "outDir": "./dist"
    },
    "include": ["src/**/*.ts"],
    "angularCompilerOptions": {
        "strictTemplates": true
    }
}"#,
    );

    let output = run_ngrs(&["-p", tsconfig.to_str().unwrap()]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "expected exit code 0!\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(
        output.stderr.is_empty(),
        "expected empty stderr, got:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Verify emitted JS files exist on disk with Ivy definitions, scoped CSS, and stripped decorators
    assert!(proj.join("dist/counter.component.js").is_file());
    assert!(proj.join("dist/dashboard.component.js").is_file());

    let dashboard_js = proj.read_file("dist/dashboard.component.js");
    assert!(
        dashboard_js.contains("ɵɵdefineComponent"),
        "expected ɵɵdefineComponent in dashboard.component.js:\n{dashboard_js}"
    );
    assert!(
        dashboard_js.contains("[_nghost-%COMP%]") && dashboard_js.contains(".panel[_ngcontent-%COMP%]"),
        "expected emulated scoped CSS in dashboard.component.js:\n{dashboard_js}"
    );
    assert!(
        dashboard_js.contains("dependencies: [CounterComponent]"),
        "expected CounterComponent dependency in dashboard.component.js:\n{dashboard_js}"
    );
    assert!(
        !dashboard_js.contains("@Component"),
        "expected @Component decorator to be stripped in dashboard.component.js:\n{dashboard_js}"
    );

    // Verify emitted .d.ts declaration files exist on disk with `static ɵcmp`
    assert!(proj.join("dist/counter.component.d.ts").is_file());
    assert!(proj.join("dist/dashboard.component.d.ts").is_file());

    let counter_dts = proj.read_file("dist/counter.component.d.ts");
    let dashboard_dts = proj.read_file("dist/dashboard.component.d.ts");
    assert!(
        counter_dts.contains("static ɵcmp:")
            && counter_dts.contains("ɵɵComponentDeclaration<CounterComponent, \"app-counter\""),
        "expected static ɵcmp declaration in counter.component.d.ts:\n{counter_dts}"
    );
    assert!(
        dashboard_dts.contains("static ɵcmp:")
            && dashboard_dts
                .contains("ɵɵComponentDeclaration<DashboardComponent, \"app-dashboard\""),
        "expected static ɵcmp declaration in dashboard.component.d.ts:\n{dashboard_dts}"
    );
}

// ============================================================================
// Test 2 — `tsconfig.json` `"extends"` + `"partial"` & `"experimental-local"`
// ============================================================================

#[test]
fn test_2_tsconfig_extends_partial_and_experimental_local_modes() {
    let proj = TempProjectDir::new("modes_and_extends");

    proj.write_file(
        "src/button.component.ts",
        r"
import { Component, Input } from '@angular/core';

@Component({
    selector: 'ui-button',
    template: '<button class=btn>{{ label }}</button>',
    styles: ['.btn { padding: 6px 12px; }'],
})
export class UiButtonComponent {
    @Input() label: string = 'Click';
}
",
    );

    proj.write_file(
        "local/shell.component.ts",
        r"
import { Component } from '@angular/core';
import { UnresolvedExternalWidget } from './not-present-on-disk';

@Component({
    selector: 'app-local-shell',
    imports: [UnresolvedExternalWidget],
    template: '<unresolved-widget>{{ status }}</unresolved-widget>',
})
export class LocalShellComponent {
    status = 'fast-local';
}
",
    );

    // Base `tsconfig.json` with JSONC comments and strictTemplates
    proj.write_file(
        "tsconfig.json",
        r#"{
    // Base workspace configuration
    "compilerOptions": {
        "target": "es2022",
        "module": "es2022",
        "moduleResolution": "bundler",
        "experimentalDecorators": true,
        "strict": true,
        "declaration": true,
        "noLib": true,
        "rootDir": "./src",
        "outDir": "./dist"
    },
    "files": ["src/button.component.ts"],
    "angularCompilerOptions": {
        "strictTemplates": true
    }
}"#,
    );

    // 2a. `tsconfig.lib.json` extending `./tsconfig.json` with `"compilationMode": "partial"`
    let tsconfig_lib = proj.write_file(
        "tsconfig.lib.json",
        r#"{
    "extends": "./tsconfig.json",
    "compilerOptions": {
        "outDir": "./dist-lib"
    },
    "angularCompilerOptions": {
        "compilationMode": "partial"
    }
}"#,
    );

    let lib_out = run_ngrs(&["-p", tsconfig_lib.to_str().unwrap()]);
    assert_eq!(
        lib_out.status.code(),
        Some(0),
        "expected partial lib build exit code 0!\nstderr:\n{}",
        String::from_utf8_lossy(&lib_out.stderr)
    );

    assert!(proj.join("dist-lib/button.component.js").is_file());
    assert!(proj.join("dist-lib/button.component.d.ts").is_file());
    let lib_js = proj.read_file("dist-lib/button.component.js");
    assert!(
        lib_js.contains("ɵɵngDeclareComponent") && lib_js.contains("ɵɵngDeclareFactory"),
        "expected partial linker declarations in dist-lib/button.component.js:\n{lib_js}"
    );
    assert!(
        !lib_js.contains("ɵɵdefineComponent"),
        "partial mode must not emit ɵɵdefineComponent:\n{lib_js}"
    );

    // 2b. `tsconfig.local.json` with `"compilationMode": "experimental-local"` via `ngrs compile`
    let tsconfig_local = proj.write_file(
        "tsconfig.local.json",
        r#"{
    "compilerOptions": {
        "target": "es2022",
        "module": "es2022",
        "moduleResolution": "bundler",
        "experimentalDecorators": true,
        "noLib": true,
        "rootDir": "./local",
        "outDir": "./dist-local"
    },
    "files": ["local/shell.component.ts"],
    "angularCompilerOptions": {
        "compilationMode": "experimental-local"
    }
}"#,
    );

    let local_out = run_ngrs(&["compile", tsconfig_local.to_str().unwrap()]);
    assert_eq!(
        local_out.status.code(),
        Some(0),
        "expected experimental-local build exit code 0!\nstderr:\n{}",
        String::from_utf8_lossy(&local_out.stderr)
    );

    assert!(proj.join("dist-local/shell.component.js").is_file());
    let local_js = proj.read_file("dist-local/shell.component.js");
    assert!(
        local_js.contains("ɵɵdefineComponent") && local_js.contains("ɵɵgetComponentDepsFactory"),
        "expected local Ivy component + runtime deps factory in dist-local/shell.component.js:\n{local_js}"
    );
}

// ============================================================================
// Test 3 — `--noEmit` Template Type Error Exit Code & Diagnostic Formatting
// ============================================================================

#[test]
fn test_3_no_emit_template_type_error_returns_exit_code_1_and_skips_emit() {
    let proj = TempProjectDir::new("broken_no_emit");

    proj.write_file(
        "src/counter.component.ts",
        r"
import { Component, Input } from '@angular/core';

@Component({
    selector: 'app-counter',
    template: '<span>{{ count }}</span>',
})
export class CounterComponent {
    @Input() count: number = 0;
}
",
    );

    proj.write_file(
        "src/broken-host.component.html",
        r#"<div class="wrapper">
    <app-counter [count]="'wrong-type'" />
</div>"#,
    );

    proj.write_file(
        "src/broken-host.component.ts",
        r"
import { Component } from '@angular/core';
import { CounterComponent } from './counter.component';

@Component({
    selector: 'app-broken-host',
    imports: [CounterComponent],
    templateUrl: './broken-host.component.html',
})
export class BrokenHostComponent {}
",
    );

    let tsconfig_broken = proj.write_file(
        "tsconfig.broken.json",
        r#"{
    "compilerOptions": {
        "target": "es2022",
        "module": "es2022",
        "moduleResolution": "bundler",
        "experimentalDecorators": true,
        "strict": true,
        "declaration": true,
        "noLib": true,
        "rootDir": "./src",
        "outDir": "./dist"
    },
    "files": [
        "src/counter.component.ts",
        "src/broken-host.component.ts"
    ],
    "angularCompilerOptions": {
        "strictTemplates": true
    }
}"#,
    );

    let output = run_ngrs(&["-p", tsconfig_broken.to_str().unwrap(), "--noEmit"]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "expected exit code 1 on template type error!\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Type 'string' is not assignable to type 'number'"),
        "expected TS2322 type mismatch message in stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("broken-host.component.html"),
        "expected external .component.html file reference in stderr:\n{stderr}"
    );

    // Verify no JS or .d.ts artifacts were emitted into `dist/`!
    assert!(
        !proj.join("dist").exists(),
        "expected no dist/ directory to be written under --noEmit"
    );
}

// ============================================================================
// Test 4 — `ngrs xi18n` Message Extraction on Real Disk
// ============================================================================

#[test]
fn test_4_xi18n_extracts_xlf2_bundle_on_real_disk() {
    let proj = TempProjectDir::new("xi18n_xlf2");

    proj.write_file(
        "src/welcome.component.html",
        r#"<h1 i18n="site header|Welcome title@@welcomeHeader">Hello {{ name }}!</h1>"#,
    );

    proj.write_file(
        "src/welcome.component.ts",
        r"
import { Component } from '@angular/core';

@Component({
    selector: 'app-welcome',
    templateUrl: './welcome.component.html',
})
export class WelcomeComponent {
    name = 'Angular';
}
",
    );

    let tsconfig = proj.write_file(
        "tsconfig.json",
        r#"{
    "compilerOptions": {
        "target": "es2022",
        "module": "es2022",
        "moduleResolution": "bundler",
        "experimentalDecorators": true,
        "noLib": true,
        "rootDir": "./src",
        "outDir": "./dist"
    },
    "files": ["src/welcome.component.ts"]
}"#,
    );

    let out_xlf = proj.join("messages.xlf");
    let output = run_ngrs(&[
        "xi18n",
        "-p",
        tsconfig.to_str().unwrap(),
        "--i18nFormat",
        "xlf2",
        "--outFile",
        out_xlf.to_str().unwrap(),
    ]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "expected exit code 0 from ngrs xi18n!\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        out_xlf.is_file(),
        "expected extracted bundle at '{}'",
        out_xlf.display()
    );

    let xlf_content = proj.read_file("messages.xlf");
    assert!(
        xlf_content.contains("<xliff version=\"2.0\""),
        "expected XLIFF 2.0 header in messages.xlf:\n{xlf_content}"
    );
    assert!(
        xlf_content.contains("<unit id=\"welcomeHeader\""),
        "expected <unit id=\"welcomeHeader\" in messages.xlf:\n{xlf_content}"
    );
    assert!(
        xlf_content.contains("<ph"),
        "expected <ph interpolation placeholder in messages.xlf:\n{xlf_content}"
    );
    assert!(
        !proj.join("dist/welcome.component.js").exists(),
        "xi18n must not emit compiled JS files"
    );
}

// ============================================================================
// Test 5 — Watch Mode Incremental Rebuild on Real Disk
// ============================================================================

#[test]
fn test_5_watch_mode_incremental_rebuild_on_real_disk_html_change() {
    let proj = TempProjectDir::new("watch_incremental");

    proj.write_file(
        "src/live-banner.component.html",
        "<header class=\"banner\">v1: Initial Watch Output</header>",
    );

    proj.write_file(
        "src/live-banner.component.ts",
        r"
import { Component } from '@angular/core';

@Component({
    selector: 'app-live-banner',
    templateUrl: './live-banner.component.html',
})
export class LiveBannerComponent {}
",
    );

    let tsconfig = proj.write_file(
        "tsconfig.json",
        r#"{
    "compilerOptions": {
        "target": "es2022",
        "module": "es2022",
        "moduleResolution": "bundler",
        "experimentalDecorators": true,
        "noLib": true,
        "rootDir": "./src",
        "outDir": "./dist"
    },
    "files": ["src/live-banner.component.ts"]
}"#,
    );

    let os_fs: Arc<dyn FileSystem> = Arc::new(OsFileSystem::new());
    set_file_system(Arc::clone(&os_fs));

    let reported_messages: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let messages_clone = Arc::clone(&reported_messages);

    let watch_host: Arc<dyn PerformWatchHost> = Arc::new(
        FsPerformWatchHost::new(
            tsconfig.to_string_lossy().into_owned(),
            move |diags| {
                let mut guard = messages_clone.lock().unwrap();
                for d in diags {
                    guard.push(d.flatten_message());
                }
            },
            None,
            None,
        )
        .with_fs(Arc::clone(&os_fs))
        .with_debounce(Duration::from_millis(50)),
    );

    let handle = perform_watch_compilation(&watch_host);

    let init_errors: Vec<_> = handle
        .first_compile_result()
        .iter()
        .filter(|d| d.category == NgDiagnosticCategory::Error)
        .collect();
    assert!(
        init_errors.is_empty(),
        "expected 0 initial watch errors, got: {init_errors:#?}"
    );
    assert_eq!(handle.compilation_count(), 1);

    let initial_js = proj.read_file("dist/live-banner.component.js");
    assert!(
        initial_js.contains("v1: Initial Watch Output"),
        "expected initial template in dist/live-banner.component.js:\n{initial_js}"
    );

    // Modify `.component.html` on real disk and wait for `notify` + `perform_watch_compilation`!
    std::thread::sleep(Duration::from_millis(60));
    proj.write_file(
        "src/live-banner.component.html",
        "<header class=\"banner\">v2: Rebuilt Automatically By Watch</header>",
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    while handle.compilation_count() < 2 {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for watch mode incremental rebuild (count = {})",
            handle.compilation_count()
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let rebuilt_js = proj.read_file("dist/live-banner.component.js");
    assert!(
        rebuilt_js.contains("v2: Rebuilt Automatically By Watch"),
        "expected updated template in dist/live-banner.component.js:\n{rebuilt_js}"
    );

    handle.close();

    let logged = reported_messages.lock().unwrap();
    assert!(
        logged
            .iter()
            .any(|m| m.contains("File change detected. Starting incremental compilation.")),
        "expected incremental watch status message, got: {logged:#?}"
    );
}

// ============================================================================
// Test 6 — Partial Library Build (`"compilationMode": "partial"`) + `ngrs link`
// ============================================================================

#[test]
fn test_6_partial_compilation_followed_by_ngrs_link_emits_ivy_definitions_on_disk() {
    let proj = TempProjectDir::new("partial_then_link");

    proj.write_file(
        "src/format.pipe.ts",
        r"
import { Pipe, PipeTransform } from '@angular/core';

@Pipe({ name: 'caps' })
export class CapsPipe implements PipeTransform {
    transform(value: string): string {
        return value.toUpperCase();
    }
}
",
    );

    proj.write_file(
        "src/highlight.directive.ts",
        r"
import { Directive, Input } from '@angular/core';

@Directive({
    selector: '[libHighlight]',
    host: { '[style.backgroundColor]': 'color' },
})
export class HighlightDirective {
    @Input('libHighlight') color: string = 'yellow';
}
",
    );

    proj.write_file(
        "src/theme.service.ts",
        r"
import { Injectable } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class ThemeService {
    accent = 'royalblue';
}
",
    );

    proj.write_file(
        "src/banner.component.ts",
        r#"
import { Component, Input } from '@angular/core';
import { CapsPipe } from './format.pipe';
import { HighlightDirective } from './highlight.directive';

@Component({
    selector: 'lib-banner',
    imports: [CapsPipe, HighlightDirective],
    template: '@if (visible) { <div class="banner" [libHighlight]="bg">{{ title | caps }}</div> }',
    styles: ['.banner { padding: 8px 16px; border-radius: 4px; }'],
})
export class BannerComponent {
    @Input() title: string = 'Library Ready';
    @Input() bg: string = '#eef';
    visible = true;
}
"#,
    );

    let tsconfig_partial = proj.write_file(
        "tsconfig.lib.json",
        r#"{
    "compilerOptions": {
        "target": "es2022",
        "module": "es2022",
        "moduleResolution": "bundler",
        "experimentalDecorators": true,
        "strict": true,
        "declaration": true,
        "sourceMap": true,
        "noLib": true,
        "rootDir": "./src",
        "outDir": "./dist-partial"
    },
    "include": ["src/**/*.ts"],
    "angularCompilerOptions": {
        "strictTemplates": true,
        "compilationMode": "partial"
    }
}"#,
    );

    // Step 1: Compile Angular library in `"partial"` mode with `ngrs`
    let partial_out = run_ngrs(&["-p", tsconfig_partial.to_str().unwrap()]);
    assert_eq!(
        partial_out.status.code(),
        Some(0),
        "expected exit code 0 on partial compilation!\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&partial_out.stdout),
        String::from_utf8_lossy(&partial_out.stderr),
    );

    let partial_banner = proj.read_file("dist-partial/banner.component.js");
    assert!(
        partial_banner.contains("ɵɵngDeclareComponent")
            && partial_banner.contains("ɵɵngDeclareFactory")
            && !partial_banner.contains("ɵɵdefineComponent"),
        "expected partial component declarations in dist-partial/banner.component.js:\n{partial_banner}"
    );
    assert!(proj.read_file("dist-partial/highlight.directive.js").contains("ɵɵngDeclareDirective"));
    assert!(proj.read_file("dist-partial/format.pipe.js").contains("ɵɵngDeclarePipe"));
    assert!(proj.read_file("dist-partial/theme.service.js").contains("ɵɵngDeclareInjectable"));

    // Step 2: Link the entire partial output directory into `dist-linked` with `--source-map`
    let dist_partial = proj.join("dist-partial");
    let dist_linked = proj.join("dist-linked");
    let link_dir_out = run_ngrs(&[
        "link",
        dist_partial.to_str().unwrap(),
        "-o",
        dist_linked.to_str().unwrap(),
        "--source-map",
    ]);
    assert_eq!(
        link_dir_out.status.code(),
        Some(0),
        "expected exit code 0 from ngrs link <dir>!\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&link_dir_out.stdout),
        String::from_utf8_lossy(&link_dir_out.stderr),
    );
    assert!(
        link_dir_out.stderr.is_empty(),
        "expected empty stderr from ngrs link, got:\n{}",
        String::from_utf8_lossy(&link_dir_out.stderr)
    );

    let linked_banner = proj.read_file("dist-linked/banner.component.js");
    assert!(
        linked_banner.contains("ɵɵdefineComponent"),
        "expected ɵɵdefineComponent in dist-linked/banner.component.js:\n{linked_banner}"
    );
    assert!(
        linked_banner.contains("ɵɵconditional"),
        "expected compiled @if instruction in dist-linked/banner.component.js:\n{linked_banner}"
    );
    assert!(
        linked_banner.contains(".banner[_ngcontent-%COMP%]"),
        "expected scoped component CSS in dist-linked/banner.component.js:\n{linked_banner}"
    );
    assert!(
        !linked_banner.contains("ɵɵngDeclareComponent")
            && !linked_banner.contains("ɵɵngDeclareFactory"),
        "expected all ɵɵngDeclare* calls to be replaced in dist-linked/banner.component.js:\n{linked_banner}"
    );
    assert!(
        linked_banner.contains("//# sourceMappingURL=banner.component.js.map"),
        "expected sourceMappingURL trailer in dist-linked/banner.component.js:\n{linked_banner}"
    );

    // Verify linked directive, pipe, injectable, copied .d.ts files, and emitted .js.map
    let linked_dir = proj.read_file("dist-linked/highlight.directive.js");
    assert!(linked_dir.contains("ɵɵdefineDirective") && !linked_dir.contains("ɵɵngDeclareDirective"));

    let linked_pipe = proj.read_file("dist-linked/format.pipe.js");
    assert!(linked_pipe.contains("ɵɵdefinePipe") && !linked_pipe.contains("ɵɵngDeclarePipe"));

    let linked_svc = proj.read_file("dist-linked/theme.service.js");
    assert!(linked_svc.contains("ɵɵdefineInjectable") && !linked_svc.contains("ɵɵngDeclareInjectable"));

    assert!(proj.join("dist-partial/banner.component.js.map").is_file());
    assert!(proj.join("dist-linked/banner.component.d.ts").is_file());
    assert!(proj.join("dist-linked/banner.component.js.map").is_file());
    let banner_map = proj.read_file("dist-linked/banner.component.js.map");
    assert!(
        banner_map.contains("\"version\":3")
            && banner_map.contains("\"file\":\"banner.component.js\"")
            && banner_map.contains("\"sources\":[\"../src/banner.component.ts\"]")
            && !banner_map.contains("\"mappings\":\"\""),
        "expected valid flattened Source Map v3 in banner.component.js.map:\n{banner_map}"
    );

    // Step 3: Link a single partial `.js` file directly to `-o single-linked.js`
    let single_in = proj.join("dist-partial/banner.component.js");
    let single_out = proj.join("single-linked.js");
    let link_file_out = run_ngrs(&[
        "link",
        single_in.to_str().unwrap(),
        "-o",
        single_out.to_str().unwrap(),
    ]);
    assert_eq!(
        link_file_out.status.code(),
        Some(0),
        "expected exit code 0 from single-file ngrs link!\nstderr:\n{}",
        String::from_utf8_lossy(&link_file_out.stderr)
    );
    let single_js = proj.read_file("single-linked.js");
    assert!(single_js.contains("ɵɵdefineComponent"));
    assert!(!single_js.contains("ɵɵngDeclareComponent"));
}
