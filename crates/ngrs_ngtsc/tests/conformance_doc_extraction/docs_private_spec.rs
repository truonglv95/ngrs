//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/docs_private_spec.ts`.

use ngrs_ngtsc::docs::DocEntry;

use crate::test_support::DocExtractionEnv;

mod ngtsc_docs_docs_private_tag {
    use super::*;

    fn test(input: &str) -> Vec<DocEntry> {
        let mut env = DocExtractionEnv::setup_empty();
        env.write("index.ts", input);
        env.drive_docs_extraction("index.ts")
    }

    #[test]
    fn should_omit_constant_annotated_with_docs_private() {
        assert_eq!(
            test(
                r#"
        /** @docsPrivate <reason> */
        export const bla = true;
      "#
            ),
            Vec::<DocEntry>::new()
        );
    }

    #[test]
    fn should_omit_class_annotated_with_docs_private() {
        assert_eq!(
            test(
                r#"
        /** @docsPrivate <reason> */
        export class Bla {}
      "#
            ),
            Vec::<DocEntry>::new()
        );
    }

    #[test]
    fn should_omit_function_annotated_with_docs_private() {
        assert_eq!(
            test(
                r#"
        /** @docsPrivate <reason> */
        export function bla() {};
      "#
            ),
            Vec::<DocEntry>::new()
        );
    }

    #[test]
    fn should_omit_interface_annotated_with_docs_private() {
        assert_eq!(
            test(
                r#"
        /** @docsPrivate <reason> */
        export interface BlaFunction {}
      "#
            ),
            Vec::<DocEntry>::new()
        );
    }

    #[test]
    fn should_error_if_marked_as_private_without_reasoning() {
        let mut env = DocExtractionEnv::setup_empty();
        env.write(
            "index.ts",
            r#"
        /** @docsPrivate */
        export interface BlaFunction {}
      "#,
        );
        let err = env.try_drive_docs_extraction("index.ts").unwrap_err();
        assert!(
            err.to_string()
                .contains("Entry \"BlaFunction\" is marked as \"@docsPrivate\" but without reasoning."),
            "unexpected error message: {err}"
        );
    }
}
