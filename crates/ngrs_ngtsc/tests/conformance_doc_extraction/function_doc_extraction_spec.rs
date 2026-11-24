//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/function_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::EntryType;

use crate::test_support::DocExtractionEnv;

mod ngtsc_function_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_functions() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export function getInjector() { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::Function);
        let function_entry = docs[0].as_function().unwrap();
        assert_eq!(function_entry.name, "getInjector");
        assert_eq!(function_entry.implementation.params.len(), 0);
        assert_eq!(function_entry.implementation.return_type, "void");
    }

    #[test]
    fn should_extract_function_with_parameters() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export function go(num: string, intl = 1, area?: string): boolean {
          return false;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::Function);
        let function_entry = docs[0].as_function().unwrap();
        assert_eq!(function_entry.implementation.return_type, "boolean");

        assert_eq!(function_entry.implementation.params.len(), 3);

        let num_param = &function_entry.implementation.params[0];
        let intl_param = &function_entry.implementation.params[1];
        let area_param = &function_entry.implementation.params[2];

        assert_eq!(num_param.name, "num");
        assert!(!num_param.is_optional);
        assert_eq!(num_param.r#type, "string");

        assert_eq!(intl_param.name, "intl");
        assert!(intl_param.is_optional);
        assert_eq!(intl_param.r#type, "number");

        assert_eq!(area_param.name, "area");
        assert!(area_param.is_optional);
        assert_eq!(area_param.r#type, "string | undefined");
    }

    #[test]
    fn should_extract_a_function_with_a_rest_parameter() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export function getNames(prefix: string, ...ids: string[]): string[] {
          return [];
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let function_entry = docs[0].as_function().unwrap();
        let prefix_param_entry = &function_entry.implementation.params[0];
        let ids_param_entry = &function_entry.implementation.params[1];

        assert_eq!(prefix_param_entry.name, "prefix");
        assert_eq!(prefix_param_entry.r#type, "string");
        assert!(!prefix_param_entry.is_rest_param);

        assert_eq!(ids_param_entry.name, "ids");
        assert_eq!(ids_param_entry.r#type, "string[]");
        assert!(ids_param_entry.is_rest_param);
    }

    #[test]
    fn should_extract_overloaded_functions() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export function ident(value: boolean): boolean
        export function ident(value: number): number
        export function ident(value: number|boolean): number|boolean {
          return value;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let fn_entry = docs[0].as_function().unwrap();
        assert_eq!(fn_entry.signatures.len(), 2);

        let boolean_overload_entry = &fn_entry.signatures[0];
        let number_overload_entry = &fn_entry.signatures[1];

        assert_eq!(boolean_overload_entry.name, "ident");
        assert_eq!(boolean_overload_entry.params.len(), 1);
        assert_eq!(boolean_overload_entry.params[0].r#type, "boolean");
        assert_eq!(boolean_overload_entry.return_type, "boolean");

        assert_eq!(number_overload_entry.name, "ident");
        assert_eq!(number_overload_entry.params.len(), 1);
        assert_eq!(number_overload_entry.params[0].r#type, "number");
        assert_eq!(number_overload_entry.return_type, "number");
    }

    #[test]
    fn should_use_overload_docs_when_implementation_has_no_docs() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Overload docs.
         *
         * @publicApi
         */
        export function ident(value: boolean): boolean
        export function ident(value: boolean|number): boolean|number {
          return value;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let function_entry = docs[0].as_function().unwrap();

        assert!(function_entry.description.contains("Overload docs."));
        assert!(function_entry.raw_comment.contains("Overload docs."));
        assert!(function_entry
            .jsdoc_tags
            .iter()
            .any(|tag| tag.name == "publicApi"));
        assert_eq!(function_entry.implementation.description, "");
    }

    #[test]
    fn should_prefer_implementation_docs_over_overload_docs() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /** Overload docs. */
        export function ident(value: boolean): boolean
        /**
         * Implementation docs.
         *
         * @publicApi
         */
        export function ident(value: boolean|number): boolean|number {
          return value;
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        let function_entry = docs[0].as_function().unwrap();

        assert!(function_entry.description.contains("Implementation docs."));
        assert!(function_entry.raw_comment.contains("Implementation docs."));
        assert!(function_entry
            .jsdoc_tags
            .iter()
            .any(|tag| tag.name == "publicApi"));
    }

    #[test]
    fn should_extract_function_generics() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export function save<T>(data: T) { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let function_entry = docs[0].as_function().unwrap();
        assert_eq!(function_entry.signatures.len(), 1);

        let generic_entry = &function_entry.implementation.generics[0];
        assert_eq!(generic_entry.name, "T");
        assert_eq!(generic_entry.constraint, None);
        assert_eq!(generic_entry.default, None);
    }

    #[test]
    fn should_extract_type_predicates_as_return_type_of_type_guards() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            "export function isSignal(value: unknown): value is Signal<unknown> {}",
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let function_entry = docs[0].as_function().unwrap();
        assert_eq!(
            function_entry.implementation.return_type,
            "value is Signal<unknown>"
        );
        assert_eq!(
            function_entry.signatures[0].return_type,
            "value is Signal<unknown>"
        );
    }
}
