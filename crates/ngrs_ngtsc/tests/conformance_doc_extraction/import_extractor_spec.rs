//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/import_extractor_spec.ts`.


use crate::test_support::DocExtractionEnv;

mod ngtsc_import_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_imported_symbols_from_other_angular_packages() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {ApplicationRef} from '@angular/core';
        import {FormGroup} from '@angular/forms';

        export function getApp(): ApplicationRef {
        }

        export function getForm(): FormGroup {
        } 
      "#,
        );

        let symbols = env.drive_docs_extraction_for_symbols("index.ts");

        assert_eq!(symbols.len(), 2);
        assert_eq!(
            symbols.get("ApplicationRef").map(String::as_str),
            Some("@angular/core")
        );
        assert_eq!(
            symbols.get("FormGroup").map(String::as_str),
            Some("@angular/forms")
        );
    }

    #[test]
    fn should_not_extract_imported_symbols_from_non_angular_packages() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
          import {ApplicationRef} from '@not-angular/core';
          import {FormGroup} from '@angular/forms';
  
          export function getApp(): ApplicationRef {
          }
  
          export function getForm(): FormGroup {
          } 
        "#,
        );

        let symbols = env.drive_docs_extraction_for_symbols("index.ts");

        assert_eq!(symbols.len(), 1);
        assert_eq!(
            symbols.get("FormGroup").map(String::as_str),
            Some("@angular/forms")
        );
    }

    #[test]
    fn should_not_extract_private_symbols() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
          import {ɵSafeHtml} from '@angular/core';
          import {FormGroup} from '@angular/forms';
  
          export function getApp(): ApplicationRef {
          }
  
          export function getForm(): FormGroup {
          } 
        "#,
        );

        let symbols = env.drive_docs_extraction_for_symbols("index.ts");

        assert_eq!(symbols.len(), 1);
        assert_eq!(
            symbols.get("FormGroup").map(String::as_str),
            Some("@angular/forms")
        );
    }

    #[test]
    fn should_not_extract_symbols_from_private_packages() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
          import {REACTIVE_NODE} from '@core/primitives/signals';
          import {FormGroup} from '@angular/forms';
  
          export function getApp(): ApplicationRef {
          }
  
          export function getForm(): FormGroup {
          } 
        "#,
        );

        let symbols = env.drive_docs_extraction_for_symbols("index.ts");

        assert_eq!(symbols.len(), 1);
        assert_eq!(
            symbols.get("FormGroup").map(String::as_str),
            Some("@angular/forms")
        );
    }
}
