//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/initializer_api_extraction_spec.ts`.

use ngrs_ngtsc::docs::{EntryType, GenericEntry, InitializerApiFunctionEntry};

use crate::test_support::DocExtractionEnv;

const INPUT_FIXTURE: &str = r#"
  export interface InputSignal<T> {}

  export interface InputFunction {
    /** No explicit initial value */
    <T>(): InputSignal<T|undefined>;
    /** With explicit initial value */
    <T>(initialValue: T): InputSignal<T>;

    required: {
      /** Required, no options */
      <T>(): void;
      /** Required, with transform */
      <T, TransformT>(transformFn: (v: TransformT) => T): void;
    }
  }

  /**
   * This describes the overall initializer API
   * function.
   *
   * @initializerApiFunction
   */
  export const input: InputFunction = null!;
"#;

const CONTENT_CHILDREN_FIXTURE: &str = r#"  export interface Options<ReadT = void> {}

  /** Queries for children with "LocatorT". */
  export function contentChildren<LocatorT>(
      locator: LocatorT, opts?: Options): Signal<LocatorT>;
  /** Queries for children with "LocatorT" and "read" option. */
  export function contentChildren<LocatorT, ReadT>(
      locator: LocatorT, opts: Options<ReadT>): Signal<ReadT>;

  /**
  * Overall description of "contentChildren" API.
  *
  * @initializerApiFunction
  */
  export function contentChildren<LocatorT, ReadT>(
      locator: LocatorT, opts?: Options<ReadT>): Signal<ReadT> {
    return null;
  }
"#;

fn test(input: &str) -> Option<InitializerApiFunctionEntry> {
    let mut env = DocExtractionEnv::setup();
    env.write("index.ts", input);
    env.drive_docs_extraction("index.ts")
        .into_iter()
        .find_map(|f| {
            (f.entry_type() == EntryType::InitializerApiFunction)
                .then(|| f.as_initializer_api_function().cloned())
                .flatten()
        })
}

mod ngtsc_initializer_api_docs_extraction {
    use super::*;

    mod interface_based {
        use super::*;

        #[test]
        fn should_extract_name() {
            assert_eq!(test(INPUT_FIXTURE).as_ref().map(|e| e.name.as_str()), Some("input"));
        }

        #[test]
        fn should_extract_container_description() {
            let desc = test(INPUT_FIXTURE)
                .unwrap()
                .description
                .replace('\n', " ");
            assert_eq!(desc, "This describes the overall initializer API function.");
        }

        #[test]
        fn should_extract_individual_return_types() {
            let entry = test(INPUT_FIXTURE).unwrap();
            assert_eq!(
                entry.call_function.signatures[0].return_type,
                "InputSignal<T | undefined>"
            );
            assert_eq!(
                entry.call_function.signatures[1].return_type,
                "InputSignal<T>"
            );
        }

        #[test]
        fn should_extract_container_tags() {
            let entry = test(INPUT_FIXTURE).unwrap();
            assert_eq!(entry.jsdoc_tags.len(), 1);
            assert_eq!(entry.jsdoc_tags[0].name, "initializerApiFunction");
        }

        #[test]
        fn should_extract_top_level_call_signatures() {
            let call_fn = test(INPUT_FIXTURE).unwrap().call_function;
            assert_eq!(call_fn.name, "input");
            assert_eq!(call_fn.implementation, None);
            assert_eq!(call_fn.signatures.len(), 2);

            assert_eq!(
                call_fn.signatures[0].generics,
                vec![GenericEntry {
                    name: "T".to_owned(),
                    constraint: None,
                    default: None,
                }]
            );
            assert_eq!(
                call_fn.signatures[0].return_type,
                "InputSignal<T | undefined>"
            );

            assert_eq!(
                call_fn.signatures[1].generics,
                vec![GenericEntry {
                    name: "T".to_owned(),
                    constraint: None,
                    default: None,
                }]
            );
            assert_eq!(call_fn.signatures[1].params.len(), 1);
            assert_eq!(call_fn.signatures[1].params[0].name, "initialValue");
            assert_eq!(call_fn.signatures[1].params[0].r#type, "T");
            assert_eq!(call_fn.signatures[1].return_type, "InputSignal<T>");
        }

        #[test]
        fn should_extract_sub_property_call_signatures() {
            let sub_fns = test(INPUT_FIXTURE).unwrap().sub_functions;
            assert_eq!(sub_fns.len(), 1);

            let req = &sub_fns[0];
            assert_eq!(req.name, "required");
            assert_eq!(req.implementation, None);
            assert_eq!(req.signatures.len(), 2);

            assert_eq!(
                req.signatures[0].generics,
                vec![GenericEntry {
                    name: "T".to_owned(),
                    constraint: None,
                    default: None,
                }]
            );
            assert_eq!(req.signatures[0].return_type, "void");

            assert_eq!(
                req.signatures[1].generics,
                vec![
                    GenericEntry {
                        name: "T".to_owned(),
                        constraint: None,
                        default: None,
                    },
                    GenericEntry {
                        name: "TransformT".to_owned(),
                        constraint: None,
                        default: None,
                    },
                ]
            );
            assert_eq!(req.signatures[1].params.len(), 1);
            assert_eq!(req.signatures[1].params[0].name, "transformFn");
            assert_eq!(
                req.signatures[1].params[0].r#type,
                "(v: TransformT) => T"
            );
            assert_eq!(req.signatures[1].return_type, "void");
        }
    }

    mod function_based {
        use super::*;

        #[test]
        fn should_extract_name() {
            assert_eq!(
                test(CONTENT_CHILDREN_FIXTURE)
                    .as_ref()
                    .map(|e| e.name.as_str()),
                Some("contentChildren")
            );
        }

        #[test]
        fn should_extract_container_description() {
            let desc = test(CONTENT_CHILDREN_FIXTURE)
                .unwrap()
                .description
                .replace('\n', " ");
            assert_eq!(desc, "Overall description of \"contentChildren\" API.");
        }

        #[test]
        fn should_extract_container_tags() {
            let entry = test(CONTENT_CHILDREN_FIXTURE).unwrap();
            assert_eq!(entry.jsdoc_tags.len(), 1);
            assert_eq!(entry.jsdoc_tags[0].name, "initializerApiFunction");
        }

        #[test]
        fn should_extract_top_level_call_signatures() {
            let call_fn = test(CONTENT_CHILDREN_FIXTURE).unwrap().call_function;
            assert_eq!(call_fn.name, "contentChildren");

            let imp = call_fn.implementation.as_ref().unwrap();
            assert_eq!(imp.name, "contentChildren");
            assert!(imp
                .description
                .contains("Overall description of \"contentChildren\" API"));

            assert_eq!(call_fn.signatures.len(), 2);

            let sig0 = &call_fn.signatures[0];
            assert_eq!(
                sig0.generics,
                vec![GenericEntry {
                    name: "LocatorT".to_owned(),
                    constraint: None,
                    default: None,
                }]
            );
            assert_eq!(sig0.params.len(), 2);
            assert_eq!(sig0.params[0].name, "locator");
            assert_eq!(sig0.params[0].r#type, "LocatorT");
            assert_eq!(sig0.params[1].name, "opts");
            assert!(sig0.params[1].is_optional);
            assert_eq!(sig0.params[1].r#type, "Options<void> | undefined");
            assert_eq!(sig0.return_type, "Signal<LocatorT>");

            let sig1 = &call_fn.signatures[1];
            assert_eq!(
                sig1.generics,
                vec![
                    GenericEntry {
                        name: "LocatorT".to_owned(),
                        constraint: None,
                        default: None,
                    },
                    GenericEntry {
                        name: "ReadT".to_owned(),
                        constraint: None,
                        default: None,
                    },
                ]
            );
            assert_eq!(sig1.params.len(), 2);
            assert_eq!(sig1.params[0].name, "locator");
            assert_eq!(sig1.params[0].r#type, "LocatorT");
            assert_eq!(sig1.params[1].name, "opts");
            assert!(!sig1.params[1].is_optional);
            assert_eq!(sig1.params[1].r#type, "Options<ReadT>");
            assert_eq!(sig1.return_type, "Signal<ReadT>");
        }

        #[test]
        fn should_have_an_empty_list_of_sub_properties() {
            assert!(test(CONTENT_CHILDREN_FIXTURE).unwrap().sub_functions.is_empty());
        }
    }
}
