//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/reexport_docs_extraction_spec.ts`.

use ngrs_ngtsc::docs::EntryType;

use crate::test_support::DocExtractionEnv;

mod ngtsc_reexport_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_info_from_a_named_reexport() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export {PI} from './implementation';
      "#,
        );
        env.write(
            "implementation.ts",
            r#"
        export const PI = 3.14;
        export const TAO = 6.28;
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Constant);
        assert_eq!(docs[0].name(), "PI");
    }

    #[test]
    fn should_extract_info_from_an_aggregate_reexport() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export * from './implementation';
      "#,
        );
        env.write(
            "implementation.ts",
            r#"
        export const PI = 3.14;
        export const TAO = 6.28;
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 2);

        assert_eq!(docs[0].entry_type(), EntryType::Constant);
        assert_eq!(docs[0].name(), "PI");
        assert_eq!(docs[1].entry_type(), EntryType::Constant);
        assert_eq!(docs[1].name(), "TAO");
    }

    #[test]
    fn should_extract_info_from_a_transitive_reexport() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export * from './middle';
      "#,
        );
        env.write(
            "middle.ts",
            r#"
        export * from './implementation';
      "#,
        );
        env.write(
            "implementation.ts",
            r#"
        export const PI = 3.14;
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Constant);
        assert_eq!(docs[0].name(), "PI");
    }

    #[test]
    fn should_extract_info_from_an_aliased_reexport() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export * from './implementation';
      "#,
        );
        env.write(
            "implementation.ts",
            r#"
        const PI = 3.14;

        export {PI as PI_CONSTANT};
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Constant);
        assert_eq!(docs[0].name(), "PI_CONSTANT");
    }
}
