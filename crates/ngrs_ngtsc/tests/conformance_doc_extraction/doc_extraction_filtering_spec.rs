//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/doc_extraction_filtering_spec.ts`.


use crate::test_support::DocExtractionEnv;

mod ngtsc_docs_extraction_filtering {
    use super::*;

    #[test]
    fn should_not_extract_angular_private_symbols() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        export class ɵUserProfile {}
        export class _SliderWidget {}
        export const ɵPI = 3.14;
        export const _TAO = 6.28;
        export function ɵsave() { }
        export function _reset() { }
        export interface ɵSavable { }
        export interface _Resettable { }
        export type ɵDifferentNumber = number;
        export type _DifferentBoolean = boolean;
        export enum ɵToppings { Tomato, Onion }
        export enum _Sauces { Buffalo, Garlic }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 0);
    }

    #[test]
    fn should_extract_the_type_declaration_if_the_value_declaration_is_private() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
       /**
        * Documented 
        */ 
       export interface FormControl<T> {
          name: string;
       }
       export interface ɵFormControlCtor {
        new (): FormControl<any>;
       }
       export const FormControl: ɵFormControlCtor = class FormControl<TValue = any> {
       
       }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].name(), "FormControl");
        assert!(docs[0].raw_comment().contains("Documented"));
    }
}
