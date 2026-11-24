//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/enum_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::EntryType;

use crate::test_support::DocExtractionEnv;

mod ngtsc_enum_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_enum_info_without_explicit_values() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export enum PizzaTopping {
          /** It is cheese */
          Cheese,

          /** Or "tomato" if you are British */
          Tomato,
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Enum);

        let enum_entry = docs[0].as_enum().unwrap();
        assert_eq!(enum_entry.name, "PizzaTopping");
        assert_eq!(enum_entry.members.len(), 2);

        let cheese_entry = &enum_entry.members[0];
        let tomato_entry = &enum_entry.members[1];

        assert_eq!(cheese_entry.name, "Cheese");
        assert_eq!(cheese_entry.description, "It is cheese");
        assert_eq!(cheese_entry.value, "");

        assert_eq!(tomato_entry.name, "Tomato");
        assert_eq!(tomato_entry.description, "Or \"tomato\" if you are British");
        assert_eq!(tomato_entry.value, "");
    }

    #[test]
    fn should_extract_enum_info_with_explicit_values() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export enum PizzaTopping {
          /** It is cheese */
          Cheese = 0,

          /** Or "tomato" if you are British */
          Tomato = "tomato",
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Enum);

        let enum_entry = docs[0].as_enum().unwrap();
        assert_eq!(enum_entry.name, "PizzaTopping");
        assert_eq!(enum_entry.members.len(), 2);

        let cheese_entry = &enum_entry.members[0];
        let tomato_entry = &enum_entry.members[1];

        assert_eq!(cheese_entry.name, "Cheese");
        assert_eq!(cheese_entry.description, "It is cheese");
        assert_eq!(cheese_entry.value, "0");
        assert_eq!(cheese_entry.r#type, "PizzaTopping.Cheese");

        assert_eq!(tomato_entry.name, "Tomato");
        assert_eq!(tomato_entry.description, "Or \"tomato\" if you are British");
        assert_eq!(tomato_entry.value, "\"tomato\"");
        assert_eq!(tomato_entry.r#type, "PizzaTopping.Tomato");
    }
}
