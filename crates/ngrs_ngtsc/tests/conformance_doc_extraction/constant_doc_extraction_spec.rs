//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/constant_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::EntryType;

use crate::test_support::DocExtractionEnv;

mod ngtsc_constant_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_constants() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export const VERSION = '16.0.0';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::Constant);
        let constant_entry = docs[0].as_constant().unwrap();
        assert_eq!(constant_entry.name, "VERSION");
        assert_eq!(constant_entry.r#type, "string");
    }

    #[test]
    fn should_extract_multiple_constant_declarations_in_a_single_statement() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export const PI = 3.14, VERSION = '16.0.0';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 2);

        assert_eq!(docs[0].entry_type(), EntryType::Constant);
        let pi = docs[0].as_constant().unwrap();
        assert_eq!(pi.name, "PI");
        assert_eq!(pi.r#type, "number");

        assert_eq!(docs[1].entry_type(), EntryType::Constant);
        let version = docs[1].as_constant().unwrap();
        assert_eq!(version.name, "VERSION");
        assert_eq!(version.r#type, "string");
    }

    #[test]
    fn should_extract_non_primitive_constants() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {InjectionToken} from '@angular/core';
        export const SOME_TOKEN = new InjectionToken('something');
        export const TYPED_TOKEN = new InjectionToken<string>();
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 2);

        assert_eq!(docs[0].entry_type(), EntryType::Constant);
        let some_token = docs[0].as_constant().unwrap();
        assert_eq!(some_token.name, "SOME_TOKEN");
        assert_eq!(some_token.r#type, "InjectionToken<unknown>");

        assert_eq!(docs[1].entry_type(), EntryType::Constant);
        let typed_token = docs[1].as_constant().unwrap();
        assert_eq!(typed_token.name, "TYPED_TOKEN");
        assert_eq!(typed_token.r#type, "InjectionToken<string>");
    }

    #[test]
    fn should_extract_an_object_literal_marked_as_an_enum() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Toppings for your pizza.
         * @object-literal-as-enum
         */
        export const PizzaTopping = {
          /** It is cheese */
          Cheese: 0,

          /** Or "tomato" if you are British */
          Tomato: "tomato",
        };
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Enum);
        assert!(docs[0].jsdoc_tags().is_empty());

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

    #[test]
    fn should_extract_an_object_literal_cast_to_a_const_and_marked_as_an_enum() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Toppings for your pizza.
         * @object-literal-as-enum
         */
        export const PizzaTopping = {
          /** It is cheese */
          Cheese: 0,

          /** Or "tomato" if you are British */
          Tomato: "tomato",
        } as const;
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Enum);
        assert!(docs[0].jsdoc_tags().is_empty());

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
