//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/ng_module_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::EntryType;

use crate::test_support::DocExtractionEnv;

mod ngtsc_ng_module_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_ng_module_info() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Directive, NgModule} from '@angular/core';

        @Directive({selector: 'some-tag'})
        export class SomeDirective { }

        @NgModule({declarations: [SomeDirective]})
        export class SomeNgModule { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 2);
        assert_eq!(docs[1].entry_type(), EntryType::NgModule);

        let ng_module_entry = docs[1].as_class().unwrap();
        assert_eq!(ng_module_entry.name, "SomeNgModule");
    }
}
