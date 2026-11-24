//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/type_alias_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::{EntryType, GenericEntry};

use crate::test_support::DocExtractionEnv;

mod ngtsc_type_alias_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_type_aliases_based_on_primitives() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export type SuperNumber = number | string;
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::TypeAlias);
        let type_alias_entry = docs[0].as_type_alias().unwrap();
        assert_eq!(type_alias_entry.name, "SuperNumber");
        assert_eq!(type_alias_entry.r#type, "number | string");
    }

    #[test]
    fn should_extract_type_aliases_for_objects() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export type UserProfile = {
          name: string;
          age: number;
        };
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::TypeAlias);
        let type_alias_entry = docs[0].as_type_alias().unwrap();
        assert_eq!(type_alias_entry.name, "UserProfile");
        assert_eq!(
            type_alias_entry.r#type,
            r#"{
          name: string;
          age: number;
        }"#
        );
    }

    #[test]
    fn should_extract_type_aliases_based_with_generics() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
          type Foo<T> = undefined;
          export type Bar<T extends string> = Foo<T>;
        "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::TypeAlias);
        let type_alias_entry = docs[0].as_type_alias().unwrap();
        assert_eq!(type_alias_entry.name, "Bar");
        assert_eq!(type_alias_entry.r#type, "Foo<T>");
        assert_eq!(
            type_alias_entry.generics,
            vec![GenericEntry {
                name: "T".to_owned(),
                constraint: Some("string".to_owned()),
                default: None,
            }]
        );
    }
}
