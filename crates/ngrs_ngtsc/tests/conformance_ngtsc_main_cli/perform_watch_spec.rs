//! 1:1 Conformance tests for `@angular/compiler-cli/test/perform_watch_spec.ts`.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{NgDiagnostic, NgDiagnosticCategory};
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, set_file_system};
use ngrs_ngtsc::perform_compile::{EmitFlags, ParsedConfiguration};
use ngrs_ngtsc::perform_watch::{
    FileChangeEvent, PerformWatchHost, WatchSubscription, perform_watch_compilation,
};
use pretty_assertions::assert_eq;
use rustc_hash::FxHashSet;
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate};

use crate::env::seed_standard_test_files;

struct WatchTestSupport {
    fs: Arc<dyn FileSystem>,
    base_path: String,
    out_dir: String,
}

impl WatchTestSupport {
    fn setup() -> Self {
        let fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
        set_file_system(Arc::clone(&fs));
        let base = fs.resolve(&["/project"]);
        let out = fs.resolve(&["/project/outDir"]);
        let _ = fs.ensure_dir(&base);
        let _ = fs.ensure_dir(&out);
        seed_standard_test_files(&fs, base.as_str());
        Self {
            fs,
            base_path: base.into_string(),
            out_dir: out.into_string(),
        }
    }

    fn resolve(&self, rel: &str) -> AbsoluteFsPath {
        self.fs.resolve(&[&self.base_path, rel])
    }

    fn write(&self, path: &str, content: &str) {
        let abs = self.resolve(path);
        let parent = AbsoluteFsPath::new_unchecked(self.fs.dirname_str(abs.as_str()));
        let _ = self.fs.ensure_dir(&parent);
        let _ = self.fs.write_file(&abs, content.as_bytes(), false);
    }

    fn write_files(&self, files: &[(&str, &str)]) {
        for &(p, c) in files {
            self.write(p, c);
        }
    }

    fn create_config(&self) -> ParsedConfiguration {
        let ts_options = CompilerOptions {
            target: ScriptTarget::ES2015,
            module: ModuleKind::ES2015,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            skip_lib_check: Tristate::True,
            declaration: Tristate::True,
            root_dir: self.base_path.clone(),
            out_dir: self.out_dir.clone(),
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        };
        let ng_options = NgCompilerOptions::with_ts_options(P::new(ts_options.clone()));
        ParsedConfiguration {
            project: self.resolve("src/tsconfig.json"),
            root_names: vec![
                self.resolve("__minimal_lib__.d.ts").into_string(),
                self.resolve("src/index.ts").into_string(),
            ],
            ts_options,
            ng_options,
            emit_flags: EmitFlags::Default,
            errors: Vec::new(),
            project_references: Vec::new(),
        }
    }
}

fn create_module_and_comp_source(prefix: &str, template: Option<&str>) -> String {
    let tpl = template.unwrap_or("main_template");
    let template_entry = if std::path::Path::new(tpl)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))
    {
        format!("templateUrl: '{tpl}'")
    } else {
        format!("template: `{tpl}`")
    };
    format!(
        r"
    import {{Component, NgModule}} from '@angular/core';

    @Component({{selector: '{prefix}', {template_entry}, standalone: false}})
    export class {prefix}Comp {{}}

    @NgModule({{declarations: [{prefix}Comp]}})
    export class {prefix}Module {{}}
  "
    )
}

fn expect_no_error_diagnostics(diags: &[NgDiagnostic]) {
    let errs: Vec<&NgDiagnostic> = diags
        .iter()
        .filter(|d| d.category == NgDiagnosticCategory::Error)
        .collect();
    assert!(errs.is_empty(), "Expected no error diagnostics, got: {errs:#?}");
}

struct MockWatchSubscription;
impl WatchSubscription for MockWatchSubscription {
    fn close(&mut self) {}
}

struct MockWatchHost {
    config: ParsedConfiguration,
    fs: Arc<dyn FileSystem>,
    diagnostics: Mutex<Vec<NgDiagnostic>>,
    listener: Mutex<Option<Arc<dyn Fn(FileChangeEvent, String) + Send + Sync>>>,
    uncached_sf_reads: Mutex<FxHashSet<String>>,
    uncached_exists_checks: Mutex<FxHashSet<String>>,
    cycle_done: (Mutex<usize>, Condvar),
}

impl MockWatchHost {
    fn new(config: ParsedConfiguration, fs: Arc<dyn FileSystem>) -> Arc<Self> {
        Arc::new(Self {
            config,
            fs,
            diagnostics: Mutex::new(Vec::new()),
            listener: Mutex::new(None),
            uncached_sf_reads: Mutex::new(FxHashSet::default()),
            uncached_exists_checks: Mutex::new(FxHashSet::default()),
            cycle_done: (Mutex::new(0), Condvar::new()),
        })
    }

    fn clear_spies(&self) {
        self.uncached_sf_reads.lock().unwrap().clear();
        self.uncached_exists_checks.lock().unwrap().clear();
    }

    fn clear_diagnostics(&self) {
        self.diagnostics.lock().unwrap().clear();
    }

    fn current_diagnostics(&self) -> Vec<NgDiagnostic> {
        self.diagnostics.lock().unwrap().clone()
    }

    fn trigger_file_change(&self, event: FileChangeEvent, file_name: &str) {
        let prev_cycles = *self.cycle_done.0.lock().unwrap();
        let cb = self
            .listener
            .lock()
            .unwrap()
            .clone()
            .expect("watcher listener registered");
        cb(event, file_name.to_owned());

        // Wait synchronously until the watch loop reports `"Watching for file changes."`
        let (lock, cvar) = &self.cycle_done;
        let mut count = lock.lock().unwrap();
        while *count <= prev_cycles {
            let (next_guard, timeout) = cvar
                .wait_timeout(count, Duration::from_secs(5))
                .unwrap();
            count = next_guard;
            assert!(
                !timeout.timed_out(),
                "Timed out waiting for incremental watch compilation"
            );
        }
    }
}

impl PerformWatchHost for MockWatchHost {
    fn report_diagnostics(&self, diagnostics: &[NgDiagnostic]) {
        let mut finish_signal = false;
        {
            let mut guard = self.diagnostics.lock().unwrap();
            for d in diagnostics {
                if d.flatten_message().contains("Watching for file changes.") {
                    finish_signal = true;
                }
                guard.push(d.clone());
            }
        }
        if finish_signal {
            let (lock, cvar) = &self.cycle_done;
            *lock.lock().unwrap() += 1;
            cvar.notify_all();
        }
    }

    fn read_configuration(&self) -> ParsedConfiguration {
        self.config.clone()
    }

    fn file_system(&self) -> Arc<dyn FileSystem> {
        Arc::clone(&self.fs)
    }

    fn debounce_duration(&self) -> Duration {
        Duration::from_millis(5)
    }

    fn on_uncached_source_file_read(&self, file_name: &str) {
        self.uncached_sf_reads
            .lock()
            .unwrap()
            .insert(file_name.to_owned());
    }

    fn on_uncached_file_exists(&self, file_name: &str) {
        self.uncached_exists_checks
            .lock()
            .unwrap()
            .insert(file_name.to_owned());
    }

    fn watch_directory(
        &self,
        _root_dir: &AbsoluteFsPath,
        _out_dir: Option<&AbsoluteFsPath>,
        listener: Box<dyn Fn(FileChangeEvent, String) + Send + Sync>,
    ) -> Result<Box<dyn WatchSubscription>, String> {
        *self.listener.lock().unwrap() = Some(Arc::from(listener));
        Ok(Box::new(MockWatchSubscription))
    }
}

#[test]
fn perform_watch_should_compile_files_during_the_initial_run() {
    let support = WatchTestSupport::setup();
    let config = support.create_config();
    let host = MockWatchHost::new(config, Arc::clone(&support.fs));

    support.write_files(&[
        ("src/main.ts", &create_module_and_comp_source("main", None)),
        ("src/index.ts", "export * from './main';"),
    ]);

    let host_dyn: Arc<dyn PerformWatchHost> = host;
    let watch_result = perform_watch_compilation(&host_dyn);
    expect_no_error_diagnostics(watch_result.first_compile_result());

    let out_main_js = support
        .fs
        .resolve(&[&support.out_dir, "src/main.js"]);
    assert!(support.fs.exists(&out_main_js));
    watch_result.close();
}

#[test]
fn perform_watch_should_recompile_components_when_its_template_changes() {
    let support = WatchTestSupport::setup();
    let config = support.create_config();
    let host = MockWatchHost::new(config, Arc::clone(&support.fs));

    support.write_files(&[
        (
            "src/main.ts",
            &create_module_and_comp_source("main", Some("./main.html")),
        ),
        ("src/main.html", "initial"),
        ("src/index.ts", "export * from './main';"),
    ]);

    let host_dyn: Arc<dyn PerformWatchHost> = Arc::clone(&host) as Arc<dyn PerformWatchHost>;
    let watch_result = perform_watch_compilation(&host_dyn);
    expect_no_error_diagnostics(watch_result.first_compile_result());

    let html_path = support.resolve("src/main.html");
    let gen_path = support.fs.resolve(&[&support.out_dir, "src/main.js"]);

    let initial = support.fs.read_file(&gen_path).unwrap();
    assert!(initial.contains("\"initial\""), "got: {initial}");

    support.write("src/main.html", "updated");
    host.trigger_file_change(FileChangeEvent::Change, html_path.as_str());

    let updated = support.fs.read_file(&gen_path).unwrap();
    assert!(updated.contains("\"updated\""), "got: {updated}");
    watch_result.close();
}

#[test]
fn perform_watch_should_cache_files_on_subsequent_runs() {
    let support = WatchTestSupport::setup();
    let config = support.create_config();
    let host = MockWatchHost::new(config, Arc::clone(&support.fs));

    support.write_files(&[
        ("src/main.ts", &create_module_and_comp_source("main", None)),
        ("src/util.ts", "export const x = 1;"),
        (
            "src/index.ts",
            "export * from './main';\nexport * from './util';",
        ),
    ]);

    let main_ts_path = support.resolve("src/main.ts").into_string();
    let util_ts_path = support.resolve("src/util.ts").into_string();
    let gen_path = support.fs.resolve(&[&support.out_dir, "src/main.js"]);

    let host_dyn: Arc<dyn PerformWatchHost> = Arc::clone(&host) as Arc<dyn PerformWatchHost>;
    let watch_result = perform_watch_compilation(&host_dyn);
    assert!(support.fs.exists(&gen_path));
    assert!(
        host.uncached_exists_checks
            .lock()
            .unwrap()
            .contains(&main_ts_path)
    );
    assert!(
        host.uncached_exists_checks
            .lock()
            .unwrap()
            .contains(&util_ts_path)
    );
    assert!(
        host.uncached_sf_reads
            .lock()
            .unwrap()
            .contains(&main_ts_path)
    );
    assert!(
        host.uncached_sf_reads
            .lock()
            .unwrap()
            .contains(&util_ts_path)
    );

    host.clear_spies();
    host.clear_diagnostics();

    // Trigger a single file change -> all other files should be cached!
    host.trigger_file_change(FileChangeEvent::Change, &util_ts_path);
    expect_no_error_diagnostics(&host.current_diagnostics());

    assert!(
        !host
            .uncached_exists_checks
            .lock()
            .unwrap()
            .contains(&main_ts_path)
    );
    assert!(
        !host
            .uncached_sf_reads
            .lock()
            .unwrap()
            .contains(&main_ts_path)
    );
    assert!(
        host.uncached_sf_reads
            .lock()
            .unwrap()
            .contains(&util_ts_path)
    );

    host.clear_spies();
    host.clear_diagnostics();

    // Trigger a folder change -> nothing should be cached!
    host.trigger_file_change(
        FileChangeEvent::CreateDeleteDir,
        support.resolve("src").as_str(),
    );
    expect_no_error_diagnostics(&host.current_diagnostics());

    assert!(
        host.uncached_exists_checks
            .lock()
            .unwrap()
            .contains(&main_ts_path)
    );
    assert!(
        host.uncached_exists_checks
            .lock()
            .unwrap()
            .contains(&util_ts_path)
    );
    assert!(
        host.uncached_sf_reads
            .lock()
            .unwrap()
            .contains(&main_ts_path)
    );
    assert!(
        host.uncached_sf_reads
            .lock()
            .unwrap()
            .contains(&util_ts_path)
    );
    watch_result.close();
}

#[test]
fn perform_watch_should_handle_redirected_source_files() {
    let support = WatchTestSupport::setup();
    let config = support.create_config();
    let host = MockWatchHost::new(config, Arc::clone(&support.fs));

    support.write_files(&[
        ("node_modules/a/index.js", "export class ServiceA {}"),
        ("node_modules/a/index.d.ts", "export declare class ServiceA {}"),
        ("node_modules/a/package.json", r#"{"name": "a", "version": "1.0"}"#),
        (
            "node_modules/b/node_modules/a/index.js",
            "export class ServiceA {}",
        ),
        (
            "node_modules/b/node_modules/a/index.d.ts",
            "export declare class ServiceA {}",
        ),
        (
            "node_modules/b/node_modules/a/package.json",
            r#"{"name": "a", "version": "1.0"}"#,
        ),
        (
            "node_modules/b/index.js",
            "export {ServiceA as ServiceB} from 'a';",
        ),
        (
            "node_modules/b/index.d.ts",
            "export {ServiceA as ServiceB} from 'a';",
        ),
        (
            "src/index.ts",
            r"
        import {ServiceA} from 'a';
        import {ServiceB} from 'b';
        export const services = [ServiceA, ServiceB];
      ",
        ),
    ]);

    let index_ts_path = support.resolve("src/index.ts").into_string();

    let host_dyn: Arc<dyn PerformWatchHost> = Arc::clone(&host) as Arc<dyn PerformWatchHost>;
    let watch_result = perform_watch_compilation(&host_dyn);
    expect_no_error_diagnostics(watch_result.first_compile_result());

    host.clear_diagnostics();
    host.trigger_file_change(FileChangeEvent::Change, &index_ts_path);
    expect_no_error_diagnostics(&host.current_diagnostics());
    watch_result.close();
}

#[test]
fn perform_watch_should_recover_from_static_analysis_errors() {
    let support = WatchTestSupport::setup();
    let config = support.create_config();
    let host = MockWatchHost::new(config, Arc::clone(&support.fs));

    let ok_file_content = r"
      import {NgModule} from '@angular/core';

      @NgModule()
      export class MyModule {}
    ";
    let error_file_content = r"
      import {NgModule} from '@angular/core';

      @NgModule((() => (1===1 ? null as any : null as any)) as any)
      export class MyModule {}
    ";
    let index_ts_path = support.resolve("src/index.ts").into_string();

    support.write("src/index.ts", ok_file_content);

    let host_dyn: Arc<dyn PerformWatchHost> = Arc::clone(&host) as Arc<dyn PerformWatchHost>;
    let watch_result = perform_watch_compilation(&host_dyn);
    expect_no_error_diagnostics(watch_result.first_compile_result());

    for _ in 0..3 {
        host.clear_diagnostics();
        support.write("src/index.ts", ok_file_content);
        host.trigger_file_change(FileChangeEvent::Change, &index_ts_path);
        expect_no_error_diagnostics(&host.current_diagnostics());

        host.clear_diagnostics();
        support.write("src/index.ts", error_file_content);
        host.trigger_file_change(FileChangeEvent::Change, &index_ts_path);

        let diags = host.current_diagnostics();
        let err_diags: Vec<&NgDiagnostic> = diags
            .iter()
            .filter(|d| d.category == NgDiagnosticCategory::Error)
            .collect();
        assert_eq!(err_diags.len(), 1);
        assert!(
            err_diags[0]
                .flatten_message()
                .contains("@NgModule argument must be an object literal"),
            "got: {}",
            err_diags[0].flatten_message()
        );
    }
    watch_result.close();
}
