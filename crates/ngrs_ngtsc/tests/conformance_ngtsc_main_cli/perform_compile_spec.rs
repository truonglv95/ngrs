//! 1:1 Conformance tests for `@angular/compiler-cli/test/perform_compile_spec.ts`.

use std::sync::Arc;

use ngrs_ngtsc::core::DiagnosticCategoryLabel;
use ngrs_ngtsc::diagnostics::ExtendedTemplateDiagnosticName;
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, FileSystem, set_file_system};
use ngrs_ngtsc::perform_compile::{
    ExtendedConfigCache, read_configuration_with_cache, read_configuration_with_cache_and_overrides,
    read_configuration_with_fs,
};
use pretty_assertions::assert_eq;
use serde_json::{Map as JsonMap, Value as JsonValue};
use tsrs_core::{CompilerOptions, ModuleKind, ScriptTarget, Tristate};

struct TestSupport {
    fs: Arc<dyn FileSystem>,
    base_path: String,
}

impl TestSupport {
    fn setup() -> Self {
        let fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
        set_file_system(Arc::clone(&fs));
        let base = fs.resolve(&["/project"]);
        let _ = fs.ensure_dir(&base);
        Self {
            fs,
            base_path: base.into_string(),
        }
    }

    fn resolve(&self, rel: &str) -> AbsoluteFsPath {
        self.fs.resolve(&[&self.base_path, rel])
    }

    fn write_files(&self, files: &[(&str, &str)]) {
        for &(rel, content) in files {
            let abs = self.resolve(rel);
            let parent = AbsoluteFsPath::new_unchecked(self.fs.dirname_str(abs.as_str()));
            let _ = self.fs.ensure_dir(&parent);
            let _ = self.fs.write_file(&abs, content.as_bytes(), false);
        }
    }
}

fn write_some_configs(support: &TestSupport) {
    support.write_files(&[
        (
            "tsconfig-level-1.json",
            r#"{
          "extends": "./tsconfig-level-2.json",
          "angularCompilerOptions": {
            "annotateForClosureCompiler": true
          }
        }"#,
        ),
        (
            "tsconfig-level-2.json",
            r#"{
          "extends": "./tsconfig-level-3.json",
          "angularCompilerOptions": {
            "skipMetadataEmit": true
          }
        }"#,
        ),
        (
            "tsconfig-level-3.json",
            r#"{
          "angularCompilerOptions": {
            "annotateForClosureCompiler": false,
            "annotationsAs": "decorators"
          }
        }"#,
        ),
    ]);
}

#[test]
fn should_merge_tsconfig_angular_compiler_options() {
    let support = TestSupport::setup();
    write_some_configs(&support);
    let cfg = read_configuration_with_fs(
        support.resolve("tsconfig-level-1.json").as_str(),
        None,
        None,
        &support.fs,
    );
    assert!(cfg.ng_options.annotate_for_closure_compiler);
    assert_eq!(
        cfg.ng_options.annotations_as.as_deref(),
        Some("decorators")
    );
    assert!(cfg.ng_options.skip_metadata_emit);
}

#[test]
fn should_return_undefined_when_debug_is_not_defined_in_angular_compiler_options() {
    let support = TestSupport::setup();
    write_some_configs(&support);
    let cfg = read_configuration_with_fs(
        support.resolve("tsconfig-level-1.json").as_str(),
        None,
        None,
        &support.fs,
    );
    assert_eq!(cfg.ng_options.debug, None);
}

#[test]
fn should_return_debug_false_when_debug_is_disabled_in_angular_compiler_options() {
    let support = TestSupport::setup();
    write_some_configs(&support);
    support.write_files(&[(
        "tsconfig-level-3.json",
        r#"{
          "angularCompilerOptions": {
            "debug": false
          }
        }"#,
    )]);

    let cfg = read_configuration_with_fs(
        support.resolve("tsconfig-level-1.json").as_str(),
        None,
        None,
        &support.fs,
    );
    assert_eq!(cfg.ng_options.debug, Some(false));
}

#[test]
fn should_override_options_defined_in_tsconfig_with_those_defined_in_existing_options() {
    let support = TestSupport::setup();
    support.write_files(&[(
        "tsconfig-level-1.json",
        r#"{
          "compilerOptions": {
            "target": "es2020"
          },
          "angularCompilerOptions": {
            "annotateForClosureCompiler": true
          }
        }"#,
    )]);

    let existing_ts = CompilerOptions {
        target: ScriptTarget::ES2015,
        ..CompilerOptions::default()
    };
    let mut existing_json = JsonMap::new();
    existing_json.insert(
        "annotateForClosureCompiler".to_owned(),
        JsonValue::Bool(false),
    );
    existing_json.insert("debug".to_owned(), JsonValue::Bool(false));

    let cfg = read_configuration_with_cache_and_overrides(
        support.resolve("tsconfig-level-1.json").as_str(),
        Some(&existing_ts),
        None,
        Some(&existing_json),
        &support.fs,
        None,
    );

    assert_eq!(cfg.ng_options.debug, Some(false));
    assert_eq!(cfg.ts_options.target, ScriptTarget::ES2015);
    assert!(!cfg.ng_options.annotate_for_closure_compiler);
}

#[test]
fn should_merge_tsconfig_angular_compiler_options_when_extends_points_to_node_package() {
    let support = TestSupport::setup();
    support.write_files(&[
        (
            "tsconfig-level-1.json",
            r#"{
          "extends": "@angular-ru/tsconfig",
          "angularCompilerOptions": {
            "debug": false
          }
        }"#,
        ),
        (
            "node_modules/@angular-ru/tsconfig/tsconfig.json",
            r#"{
          "compilerOptions": {
            "strict": true
          },
          "angularCompilerOptions": {
            "skipMetadataEmit": true
          }
        }"#,
        ),
        (
            "node_modules/@angular-ru/tsconfig/package.json",
            r#"{
        "name": "@angular-ru/tsconfig",
        "version": "0.0.0",
        "main": "./tsconfig.json"
      }"#,
        ),
    ]);

    let cfg = read_configuration_with_fs(
        support.resolve("tsconfig-level-1.json").as_str(),
        None,
        None,
        &support.fs,
    );
    assert_eq!(cfg.ts_options.strict, Tristate::True);
    assert!(cfg.ng_options.skip_metadata_emit);
    assert_eq!(cfg.ng_options.debug, Some(false));
}

#[test]
fn should_merge_tsconfig_angular_compiler_options_when_extends_points_to_an_extension_less_non_rooted_file()
{
    let support = TestSupport::setup();
    support.write_files(&[
        (
            "tsconfig-level-1.json",
            r#"{
            "extends": "@1stg/tsconfig/angular",
            "angularCompilerOptions": {
              "debug": false
            }
          }"#,
        ),
        (
            "node_modules/@1stg/tsconfig/angular.json",
            r#"{
            "compilerOptions": {
              "strict": true
            },
            "angularCompilerOptions": {
              "skipMetadataEmit": true
            }
          }"#,
        ),
        (
            "node_modules/@1stg/tsconfig/package.json",
            r#"{
            "name": "@1stg/tsconfig",
            "version": "0.0.0"
          }"#,
        ),
    ]);

    let cfg = read_configuration_with_fs(
        support.resolve("tsconfig-level-1.json").as_str(),
        None,
        None,
        &support.fs,
    );
    assert_eq!(cfg.ts_options.strict, Tristate::True);
    assert!(cfg.ng_options.skip_metadata_emit);
    assert_eq!(cfg.ng_options.debug, Some(false));
}

#[test]
fn should_merge_tsconfig_angular_compiler_options_when_extends_points_to_a_non_rooted_file_without_json_extension()
{
    let support = TestSupport::setup();
    support.write_files(&[
        (
            "tsconfig-level-1.json",
            r#"{
            "extends": "./tsconfig.app",
            "angularCompilerOptions": {
              "debug": false
            }
          }"#,
        ),
        (
            "tsconfig.app.json",
            r#"{
            "compilerOptions": {
              "strict": true
            },
            "angularCompilerOptions": {
              "skipMetadataEmit": true
            }
          }"#,
        ),
    ]);

    let cfg = read_configuration_with_fs(
        support.resolve("tsconfig-level-1.json").as_str(),
        None,
        None,
        &support.fs,
    );
    assert_eq!(cfg.ts_options.strict, Tristate::True);
    assert!(cfg.ng_options.skip_metadata_emit);
    assert_eq!(cfg.ng_options.debug, Some(false));
}

#[test]
fn should_merge_tsconfig_angular_compiler_options_when_extends_is_array() {
    let support = TestSupport::setup();
    support.write_files(&[
        (
            "tsconfig-level-1.json",
            r#"{
        "extends": [
          "./tsconfig-level-2.json",
          "./tsconfig-level-3.json",
        ],
        "compilerOptions": {
          "target": "es2020"
        },
        "angularCompilerOptions": {
          "annotateForClosureCompiler": false,
          "debug": false
        }
      }"#,
        ),
        (
            "tsconfig-level-2.json",
            r#"{
        "compilerOptions": {
          "target": "es2015",
          "module": "es2015"
        },
        "angularCompilerOptions": {
          "skipMetadataEmit": true,
          "annotationsAs": "decorators"
        }
      }"#,
        ),
        (
            "tsconfig-level-3.json",
            r#"{
        "compilerOptions": {
          "target": "esnext",
          "module": "esnext"
        },
        "angularCompilerOptions": {
          "annotateForClosureCompiler": true,
          "skipMetadataEmit": false
        }
      }"#,
        ),
    ]);

    let cfg = read_configuration_with_fs(
        support.resolve("tsconfig-level-1.json").as_str(),
        None,
        None,
        &support.fs,
    );
    assert_eq!(cfg.ts_options.target, ScriptTarget::ES2020);
    assert_eq!(cfg.ts_options.module, ModuleKind::ES_NEXT);
    assert_eq!(cfg.ng_options.debug, Some(false));
    assert_eq!(
        cfg.ng_options.annotations_as.as_deref(),
        Some("decorators")
    );
    assert!(!cfg.ng_options.annotate_for_closure_compiler);
    assert!(!cfg.ng_options.skip_metadata_emit);
}

#[test]
fn should_not_deep_merge_objects_ex_paths_and_extended_diagnostics() {
    let support = TestSupport::setup();
    support.write_files(&[
        (
            "tsconfig-level-1.json",
            r#"{
          "extends": "./tsconfig-level-2.json",
          "compilerOptions": {
            "paths": {
              "@angular/core": ["/*"]
            }
          },
          "angularCompilerOptions": {
            "extendedDiagnostics": {
              "checks": {
                "textAttributeNotBinding": "suppress"
              }
            }
          }
        }"#,
        ),
        (
            "tsconfig-level-2.json",
            r#"{
          "compilerOptions": {
            "strict": false,
            "paths": {
              "@angular/common": ["/*"]
            }
          },
          "angularCompilerOptions": {
            "skipMetadataEmit": true,
            "extendedDiagnostics": {
              "checks": {
                "nullishCoalescingNotNullable": "suppress"
              }
            }
          }
        }"#,
        ),
    ]);

    let cfg = read_configuration_with_fs(
        support.resolve("tsconfig-level-1.json").as_str(),
        None,
        None,
        &support.fs,
    );
    assert_eq!(cfg.ts_options.strict, Tristate::False);
    assert!(cfg.ng_options.skip_metadata_emit);

    let ext = cfg
        .ng_options
        .extended_diagnostics
        .as_ref()
        .expect("extendedDiagnostics present");
    assert_eq!(
        ext.checks.text_attribute_not_binding,
        Some(DiagnosticCategoryLabel::Suppress)
    );
    assert_eq!(
        ext.checks.nullish_coalescing_not_nullable,
        None,
        "extendedDiagnostics object should be shallow-replaced, not deep-merged"
    );
    assert_eq!(
        ext.get_check_category(ExtendedTemplateDiagnosticName::TextAttributeNotBinding),
        DiagnosticCategoryLabel::Suppress
    );

    let paths = cfg.ts_options.paths.as_ref().expect("paths present");
    assert!(paths.contains_key("@angular/core"));
    assert!(!paths.contains_key("@angular/common"));
}

#[test]
fn should_reuse_cached_configuration_populated_by_extended_config_cache_across_calls() {
    let support = TestSupport::setup();
    write_some_configs(&support);

    let extended_config_cache = ExtendedConfigCache::new();
    let level1 = support.resolve("tsconfig-level-1.json");
    let first_cfg = read_configuration_with_cache(
        level1.as_str(),
        None,
        None,
        &support.fs,
        Some(&extended_config_cache),
    );

    assert!(first_cfg.ng_options.annotate_for_closure_compiler);
    assert!(first_cfg.ng_options.skip_metadata_emit);
    assert!(!extended_config_cache.is_empty());

    // Overwrite `tsconfig-level-2.json` with invalid JSON on disk; cached entry should still win
    // for `angularCompilerOptions` when re-reading `tsconfig-level-1.json` (after keeping valid TS JSON).
    support.write_files(&[(
        "tsconfig-level-2.json",
        r#"{
          "angularCompilerOptions": {
            "skipMetadataEmit": false
          }
        }"#,
    )]);

    let second_cfg = read_configuration_with_cache(
        level1.as_str(),
        None,
        None,
        &support.fs,
        Some(&extended_config_cache),
    );

    assert!(second_cfg.ng_options.annotate_for_closure_compiler);
    assert!(
        second_cfg.ng_options.skip_metadata_emit,
        "Expected cached skipMetadataEmit=true from extendedConfigCache"
    );
}

#[test]
fn should_honor_changed_angular_compiler_options_in_an_extended_tsconfig_across_calls_when_cache_is_invalidated()
{
    let support = TestSupport::setup();
    write_some_configs(&support);

    let extended_config_cache = ExtendedConfigCache::new();
    let level1_path = support.resolve("tsconfig-level-1.json");
    let level2_path = support.resolve("tsconfig-level-2.json");

    let first_cfg = read_configuration_with_cache(
        level1_path.as_str(),
        None,
        None,
        &support.fs,
        Some(&extended_config_cache),
    );
    assert!(first_cfg.ng_options.skip_metadata_emit);

    support.write_files(&[(
        "tsconfig-level-2.json",
        r#"{
        "extends": "./tsconfig-level-3.json",
        "angularCompilerOptions": {
          "skipMetadataEmit": false
        }
      }"#,
    )]);

    extended_config_cache.invalidate(&level2_path);

    let second_cfg = read_configuration_with_cache(
        level1_path.as_str(),
        None,
        None,
        &support.fs,
        Some(&extended_config_cache),
    );
    assert!(!second_cfg.ng_options.skip_metadata_emit);
}
