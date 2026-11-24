//! 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/doc_extraction/pipe_doc_extraction_spec.ts`.

use ngrs_ngtsc::docs::EntryType;

use crate::test_support::DocExtractionEnv;

mod ngtsc_pipe_docs_extraction {
    use super::*;

    #[test]
    fn should_extract_standalone_pipe_info() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Pipe} from '@angular/core';
        @Pipe({
          name: 'shorten',
        })
        export class ShortenPipe {
          transform(value: string): string { return ''; }
        }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].entry_type(), EntryType::Pipe);

        let pipe_entry = docs[0].as_pipe().unwrap();
        assert!(pipe_entry.is_standalone);
        assert_eq!(pipe_entry.name, "ShortenPipe");
        assert_eq!(pipe_entry.pipe_name.as_deref(), Some("shorten"));
    }

    #[test]
    fn should_extract_ng_module_pipe_info() {
        let mut env = DocExtractionEnv::setup();
        env.write(
            "index.ts",
            r#"
        import {Pipe, NgModule} from '@angular/core';
        @Pipe({
          name: 'shorten',
          standalone: false,
        })
        export class ShortenPipe {
          transform(value: string): string { return ''; }
        }

        @NgModule({declarations: [ShortenPipe]})
        export class PipeModule { }
      "#,
        );

        let docs = env.drive_docs_extraction("index.ts");

        assert_eq!(docs.len(), 2);
        assert_eq!(docs[0].entry_type(), EntryType::Pipe);

        let pipe_entry = docs[0].as_pipe().unwrap();
        assert!(!pipe_entry.is_standalone);
        assert_eq!(pipe_entry.name, "ShortenPipe");
        assert_eq!(pipe_entry.pipe_name.as_deref(), Some("shorten"));
    }
}
