//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/decorator_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::{DecoratorType, EntryType};

use crate::test_support::DocExtractionEnv;

mod ngtsc_decorator_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_class_decorators_that_define_members_in_an_interface() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface Component {
          /** The template. */
          template: string;
        }

        export interface ComponentDecorator {
          /** The description. */
          (obj?: Component): any;
        }

        function makeDecorator(): ComponentDecorator { return () => {}; }

        export const Component: ComponentDecorator = makeDecorator();
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::Decorator);
        let decorator_entry = docs[0].as_decorator().unwrap();
        assert_eq!(decorator_entry.name, "Component");
        assert_eq!(decorator_entry.description, "The description.");
        assert_eq!(decorator_entry.decorator_type, DecoratorType::Class);

        let members = decorator_entry.members.as_ref().unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].name, "template");
        assert_eq!(members[0].r#type, "string");
        assert_eq!(members[0].description, "The template.");
        assert!(decorator_entry.signatures.is_empty());
    }

    #[test]
    fn should_extract_property_decorators() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface Input {
          /** The alias. */
          alias: string;
        }

        export interface InputDecorator {
          /** The description. */
          (alias: string): any;
        }

        function makePropDecorator(): InputDecorator { return () => {}); }

        export const Input: InputDecorator = makePropDecorator();
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::Decorator);
        let decorator_entry = docs[0].as_decorator().unwrap();
        assert_eq!(decorator_entry.name, "Input");
        assert_eq!(decorator_entry.description, "The description.");
        assert_eq!(decorator_entry.decorator_type, DecoratorType::Member);

        assert_eq!(decorator_entry.members, None);
        let param1 = &decorator_entry.signatures[0].parameters[0];
        assert_eq!(param1.name, "alias");
        assert_eq!(param1.r#type, "string");
        assert_eq!(param1.description, "");
    }

    #[test]
    fn should_extract_property_decorators_with_a_type_alias() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        abstract class Query {};

        export type ViewChild = Query;

        export interface ViewChildDecorator {
          /** The description. */
          (
            selector: string,
            opts?: {read?: any; emitDistinctChangesOnly?: boolean},
          ): any;
          new (
            selector: string,
            opts?: {read?: any; emitDistinctChangesOnly?: boolean},
          ): ViewChild;
        }

        function makePropDecorator(): ViewChildDecorator { return () => {}); }

        export const ViewChild: ViewChildDecorator = makePropDecorator();
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::Decorator);
        let decorator_entry = docs[0].as_decorator().unwrap();
        assert_eq!(decorator_entry.name, "ViewChild");
        assert_eq!(decorator_entry.description, "The description.");
        assert_eq!(decorator_entry.decorator_type, DecoratorType::Member);

        assert_eq!(decorator_entry.members, None);
        assert_eq!(decorator_entry.signatures[0].parameters.len(), 2);
        let param1 = &decorator_entry.signatures[0].parameters[0];
        assert_eq!(param1.name, "selector");
        assert_eq!(param1.r#type, "string");

        let param2 = &decorator_entry.signatures[0].parameters[1];
        assert_eq!(param2.name, "opts");
        assert_eq!(
            param2.r#type,
            "{ read?: any; emitDistinctChangesOnly?: boolean; }"
        );
    }

    #[test]
    fn should_extract_param_decorators() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface Inject {
          /** The token. */
          token: string;
        }

        export interface InjectDecorator {
          /** The description. */
          (token: string) => any;
        }

        function makePropDecorator(): InjectDecorator { return () => {}; }

        export const Inject: InjectDecorator = makeParamDecorator();
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].entry_type(), EntryType::Decorator);
        let decorator_entry = docs[0].as_decorator().unwrap();
        assert_eq!(decorator_entry.name, "Inject");
        assert_eq!(decorator_entry.description, "The description.");
        assert_eq!(decorator_entry.decorator_type, DecoratorType::Parameter);

        assert_eq!(decorator_entry.members, None);
        let param1 = &decorator_entry.signatures[0].parameters[0];
        assert_eq!(param1.name, "token");
        assert_eq!(param1.r#type, "string");
        assert_eq!(param1.description, "");
    }

    #[test]
    fn should_extract_the_decorator_with_some_deprecated_signatures() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export interface InjectableDecorator {
          /**
           * Decorator that marks a class as available to be
           * provided and injected as a dependency.
           *
           * @usageNotes
           *
           * Some usage.... 
           */
          (): TypeDecorator;
          /**
           * @deprecated deprecated.
           */
          (options?: {providedIn: Type<any> | 'any'} & InjectableProvider): TypeDecorator;
          (
            options?: {providedIn: Type<any> | 'root' | 'platform' | 'any' | null} & InjectableProvider,
          ): TypeDecorator;
          new (): Injectable;
          new (
            options?: {providedIn: Type<any> | 'root' | 'platform' | 'any' | null} & InjectableProvider,
          ): Injectable;
        }

        export interface Injectable {
          providedIn?: Type<any> | 'root' | 'platform' | 'any' | null;
        }

        function makePropDecorator(): InjectDecorator { return () => {}; }
        export const Injectable: InjectableDecorator = makeDecorator('Injectable', undefined, undefined, undefined,(type: Type<any>, meta: Injectable) => ({} as any),
        );
        "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);

        assert_eq!(docs[0].name(), "Injectable");
        assert!(docs[0]
            .description()
            .contains("Decorator that marks a class"));
        assert_eq!(docs[0].entry_type(), EntryType::Decorator);
        assert!(!docs[0].jsdoc_tags().is_empty());
    }
}
