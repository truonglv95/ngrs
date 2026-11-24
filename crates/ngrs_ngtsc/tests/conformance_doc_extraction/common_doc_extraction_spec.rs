//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/common_doc_extraction_spec.ts`.


use crate::test_support::DocExtractionEnv;

mod ngtsc_common_docs_extraction {
    use super::*;

    #[test]
    fn should_not_extract_unexported_statements() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        class UserProfile {}
        function getUser() { }
        const name = '';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 0);
    }
}
