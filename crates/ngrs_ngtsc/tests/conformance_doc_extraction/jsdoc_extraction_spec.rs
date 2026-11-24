//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/jsdoc_extraction_spec.ts`.

use ngrs_ngtsc::docs::JsDocTagEntry;

use crate::test_support::DocExtractionEnv;

mod ngtsc_jsdoc_extraction {
    use super::*;

    #[test]
    fn should_extract_jsdoc_from_all_types_of_top_level_statement() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /** This is a constant. */
        export const PI = 3.14;

        /** This is a class. */
        export class UserProfile { }

        /** This is a function. */
        export function save() { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 3);

        assert_eq!(docs[0].description(), "This is a constant.");
        assert_eq!(docs[1].description(), "This is a class.");
        assert_eq!(docs[2].description(), "This is a function.");
    }

    #[test]
    fn should_extract_raw_comment_blocks() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /** This is a constant. */
        export const PI = 3.14;

        /**
         * Long comment
         * with multiple lines.
         */
        export class UserProfile { }

        /**
         * This is a long JsDoc block
         * that extends multiple lines.
         *
         * @deprecated in includes multiple tags.
         * @experimental here is another one
         */
        export function save() { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 3);

        assert_eq!(docs[0].raw_comment(), "/** This is a constant. */");
        assert_eq!(
            docs[1].raw_comment(),
            r#"
        /**
         * Long comment
         * with multiple lines.
         */"#
                .trim()
        );
        assert_eq!(
            docs[2].raw_comment(),
            r#"
        /**
         * This is a long JsDoc block
         * that extends multiple lines.
         *
         * @deprecated in includes multiple tags.
         * @experimental here is another one
         */"#
                .trim()
        );
    }

    #[test]
    fn should_extract_a_description_from_a_single_line_jsdoc() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /** Framework version. */
        export const VERSION = '16';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].description(), "Framework version.");
        assert_eq!(docs[0].jsdoc_tags().len(), 0);
    }

    #[test]
    fn should_extract_a_description_from_a_multi_line_jsdoc() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * This is a really long description that needs
         * to wrap over multiple lines.
         */
        export const LONG_VERSION = '16.0.0';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(
            docs[0].description(),
            "This is a really long description that needs\nto wrap over multiple lines."
        );
        assert_eq!(docs[0].jsdoc_tags().len(), 0);
    }

    #[test]
    fn should_extract_jsdoc_with_an_empty_tag() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Unsupported version.
         * @deprecated
         */
        export const OLD_VERSION = '1.0.0';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].description(), "Unsupported version.");
        assert_eq!(docs[0].jsdoc_tags().len(), 1);
        assert_eq!(
            docs[0].jsdoc_tags()[0],
            JsDocTagEntry {
                name: "deprecated".to_owned(),
                comment: String::new(),
            }
        );
    }

    #[test]
    fn should_extract_jsdoc_with_a_single_line_tag() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Unsupported version.
         * @deprecated Use the newer one.
         */
        export const OLD_VERSION = '1.0.0';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].description(), "Unsupported version.");
        assert_eq!(docs[0].jsdoc_tags().len(), 1);
        assert_eq!(
            docs[0].jsdoc_tags()[0],
            JsDocTagEntry {
                name: "deprecated".to_owned(),
                comment: "Use the newer one.".to_owned(),
            }
        );
    }

    #[test]
    fn should_extract_jsdoc_with_a_multi_line_tags() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Unsupported version.
         * @deprecated Use the newer one.
         *     Or use something else.
         * @experimental This is another
         *     long comment that wraps.
         */
        export const OLD_VERSION = '1.0.0';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].description(), "Unsupported version.");
        assert_eq!(docs[0].jsdoc_tags().len(), 2);

        assert_eq!(
            docs[0].jsdoc_tags()[0],
            JsDocTagEntry {
                name: "deprecated".to_owned(),
                comment: "Use the newer one.\nOr use something else.".to_owned(),
            }
        );
        assert_eq!(
            docs[0].jsdoc_tags()[1],
            JsDocTagEntry {
                name: "experimental".to_owned(),
                comment: "This is another\nlong comment that wraps.".to_owned(),
            }
        );
    }

    #[test]
    fn should_extract_jsdoc_with_custom_tags() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Unsupported version.
         * @ancient Use the newer one.
         *     Or use something else.
         */
        export const OLD_VERSION = '1.0.0';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].description(), "Unsupported version.");
        assert_eq!(docs[0].jsdoc_tags().len(), 1);
        assert_eq!(
            docs[0].jsdoc_tags()[0],
            JsDocTagEntry {
                name: "ancient".to_owned(),
                comment: "Use the newer one.\nOr use something else.".to_owned(),
            }
        );
    }

    #[test]
    fn should_extract_a_see_jsdoc_tag() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Component} from '@angular/core';

        /**
         * Future version.
         * @see {@link Component}
         */
        export const NEW_VERSION = '99.0.0';
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].description(), "Future version.");
        assert_eq!(docs[0].jsdoc_tags().len(), 1);
        assert_eq!(
            docs[0].jsdoc_tags()[0],
            JsDocTagEntry {
                name: "see".to_owned(),
                comment: "{@link Component}".to_owned(),
            }
        );
    }

    #[test]
    fn should_extract_function_parameter_descriptions() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Save some data.
         * @param data The data to save.
         * @param timing Long description
         *     with multiple lines.
         */
        export function save(data: object, timing: number): void { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let function_entry = docs[0].as_function().unwrap();
        assert_eq!(function_entry.description, "Save some data.");

        let data_entry = &function_entry.implementation.params[0];
        let timing_entry = &function_entry.implementation.params[1];
        assert_eq!(data_entry.description, "The data to save.");
        assert_eq!(
            timing_entry.description,
            "Long description\nwith multiple lines."
        );
    }

    #[test]
    fn should_extract_class_member_descriptions() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class UserProfile {
          /** A user identifier. */
          userId: number = 0;

          /** Name of the user */
          get name(): string { return ''; }

          /** Name of the user */
          set name(value: string) { }

          /**
           * Save the user.
           * @param config Setting for saving.
           * @returns Whether it succeeded
           */
          save(config: object): boolean { return false; }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);
        let class_entry = docs[0].as_class().unwrap();

        assert_eq!(class_entry.members.len(), 4);
        assert_eq!(class_entry.members[0].description(), "A user identifier.");
        assert_eq!(class_entry.members[1].description(), "Name of the user");
        assert_eq!(class_entry.members[2].description(), "Name of the user");

        let save_entry = class_entry.members[3].as_method().unwrap();
        assert_eq!(save_entry.description, "Save the user.");
        assert_eq!(
            save_entry.implementation.params[0].description,
            "Setting for saving."
        );
        assert_eq!(save_entry.jsdoc_tags.len(), 2);
        assert_eq!(
            save_entry.jsdoc_tags[1],
            JsDocTagEntry {
                name: "returns".to_owned(),
                comment: "Whether it succeeded".to_owned(),
            }
        );
    }

    #[test]
    fn should_escape_decorator_names() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Save some data.
         * @Component decorators are cool.
         * @deprecated for some reason
         */
        export type s = string;
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let entry = &docs[0];
        assert_eq!(
            entry.description(),
            "Save some data.\n@Component decorators are cool."
        );
        assert_eq!(entry.jsdoc_tags().len(), 1);
        assert_eq!(entry.jsdoc_tags()[0].name, "deprecated");
    }

    #[test]
    fn should_escape_angular_control_flow_syntax() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /**
         * Renders a list using Angular control flow.
         *
         * ```html
         * @for (item of items; track item) {
         *   @if (item.visible) {
         *     <div>{{item.label}}</div>
         *   } @else {
         *     <span>Hidden</span>
         *   }
         *   @empty {
         *     <div>No items</div>
         *   }
         * }
         * ```
         *
         * @deprecated Use something else.
         */
        export class Example {}
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let entry = docs[0].as_class().unwrap();
        assert!(entry.description.contains("@for (item of items; track item)"));
        assert!(entry.description.contains("@if (item.visible)"));
        assert!(entry.description.contains("@empty {"));
        assert_eq!(entry.jsdoc_tags.len(), 1);
        assert_eq!(
            entry.jsdoc_tags[0],
            JsDocTagEntry {
                name: "deprecated".to_owned(),
                comment: "Use something else.".to_owned(),
            }
        );
    }

    #[test]
    fn should_handle_a_jsdoc_with_a_url() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /** 
         * 
         * @see https://www.youtube.com/watch?v=dQw4w9WgXcQ
         */
        export class Foo  {};
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let entry = docs[0].as_class().unwrap();
        assert_eq!(entry.jsdoc_tags.len(), 1);
        assert_eq!(
            entry.jsdoc_tags[0],
            JsDocTagEntry {
                name: "see".to_owned(),
                comment: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_owned(),
            }
        );
    }

    #[test]
    fn should_handle_a_jsdoc_with_a_trailing_parens() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        /** 
         * 
         * @see {@link entry()}
         */
        export class Foo  {};
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        let entry = docs[0].as_class().unwrap();
        assert_eq!(entry.jsdoc_tags.len(), 1);
        assert_eq!(
            entry.jsdoc_tags[0],
            JsDocTagEntry {
                name: "see".to_owned(),
                comment: "{@link entry()}".to_owned(),
            }
        );
    }
}
