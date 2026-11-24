//! 1:1 port of `@angular/compiler/test/output/source_map_spec.ts`

use ngrs_compiler::output::{SourceMapError, SourceMapGenerator, to_base64_string};

mod source_map_generation {
    use super::*;

    mod generation {
        use super::*;

        #[test]
        fn should_generate_a_valid_source_map() {
            let mut map = SourceMapGenerator::new(Some("out.js"));
            map.add_source("a.js", None)
                .add_line()
                .add_mapping(0, Some("a.js"), Some(0), Some(0))
                .unwrap()
                .add_mapping(4, Some("a.js"), Some(0), Some(6))
                .unwrap()
                .add_mapping(5, Some("a.js"), Some(0), Some(7))
                .unwrap()
                .add_mapping(8, Some("a.js"), Some(0), Some(22))
                .unwrap()
                .add_mapping(9, Some("a.js"), Some(0), Some(23))
                .unwrap()
                .add_mapping(10, Some("a.js"), Some(0), Some(24))
                .unwrap()
                .add_line()
                .add_mapping(0, Some("a.js"), Some(1), Some(0))
                .unwrap()
                .add_mapping(4, Some("a.js"), Some(1), Some(6))
                .unwrap()
                .add_mapping(5, Some("a.js"), Some(1), Some(7))
                .unwrap()
                .add_mapping(8, Some("a.js"), Some(1), Some(10))
                .unwrap()
                .add_mapping(9, Some("a.js"), Some(1), Some(11))
                .unwrap()
                .add_mapping(10, Some("a.js"), Some(1), Some(12))
                .unwrap()
                .add_line()
                .add_mapping(0, Some("a.js"), Some(3), Some(0))
                .unwrap()
                .add_mapping(2, Some("a.js"), Some(3), Some(2))
                .unwrap()
                .add_mapping(3, Some("a.js"), Some(3), Some(3))
                .unwrap()
                .add_mapping(10, Some("a.js"), Some(3), Some(10))
                .unwrap()
                .add_mapping(11, Some("a.js"), Some(3), Some(11))
                .unwrap()
                .add_mapping(21, Some("a.js"), Some(3), Some(11))
                .unwrap()
                .add_mapping(22, Some("a.js"), Some(3), Some(12))
                .unwrap()
                .add_line()
                .add_mapping(4, Some("a.js"), Some(4), Some(4))
                .unwrap()
                .add_mapping(11, Some("a.js"), Some(4), Some(11))
                .unwrap()
                .add_mapping(12, Some("a.js"), Some(4), Some(12))
                .unwrap()
                .add_mapping(15, Some("a.js"), Some(4), Some(15))
                .unwrap()
                .add_mapping(16, Some("a.js"), Some(4), Some(16))
                .unwrap()
                .add_mapping(21, Some("a.js"), Some(4), Some(21))
                .unwrap()
                .add_mapping(22, Some("a.js"), Some(4), Some(22))
                .unwrap()
                .add_mapping(23, Some("a.js"), Some(4), Some(23))
                .unwrap()
                .add_line()
                .add_mapping(0, Some("a.js"), Some(5), Some(0))
                .unwrap()
                .add_mapping(1, Some("a.js"), Some(5), Some(1))
                .unwrap()
                .add_mapping(2, Some("a.js"), Some(5), Some(2))
                .unwrap()
                .add_mapping(3, Some("a.js"), Some(5), Some(2))
                .unwrap();

            // Generated with https://sokra.github.io/source-map-visualization using a TS source map
            assert_eq!(
                map.to_json().unwrap().mappings,
                "AAAA,IAAM,CAAC,GAAe,CAAC,CAAC;AACxB,IAAM,CAAC,GAAG,CAAC,CAAC;AAEZ,EAAE,CAAC,OAAO,CAAC,UAAA,CAAC;IACR,OAAO,CAAC,GAAG,CAAC,KAAK,CAAC,CAAC;AACvB,CAAC,CAAC,CAAA"
            );
        }

        #[test]
        fn should_include_the_files_and_their_contents() {
            let mut smg = SourceMapGenerator::new(Some("out.js"));
            smg.add_source("inline.ts", Some("inline".to_string()))
                .add_source("inline.ts", Some("inline".to_string())) // make sure the sources are dedup
                .add_source("url.ts", None)
                .add_line()
                .add_mapping(0, Some("inline.ts"), Some(0), Some(0))
                .unwrap();
            let map = smg.to_json().unwrap();

            assert_eq!(map.file, "out.js");
            assert_eq!(map.sources, vec!["inline.ts", "url.ts"]);
            assert_eq!(map.sources_content, vec![Some("inline".to_string()), None]);
        }

        #[test]
        fn should_not_generate_source_maps_when_there_is_no_mapping() {
            let mut smg = SourceMapGenerator::new(Some("out.js"));
            smg.add_source("inline.ts", Some("inline".to_string()))
                .add_line();

            assert_eq!(smg.to_json(), None);
            assert_eq!(smg.to_js_comment(), "");
        }
    }

    mod encode_b64_string {
        use super::*;

        #[test]
        fn should_return_the_b64_encoded_value() {
            for (src, b64) in [
                ("", ""),
                ("a", "YQ=="),
                ("Foo", "Rm9v"),
                ("Foo1", "Rm9vMQ=="),
                ("Foo12", "Rm9vMTI="),
                ("Foo123", "Rm9vMTIz"),
            ] {
                assert_eq!(to_base64_string(src), b64);
            }
        }
    }

    mod errors {
        use super::*;

        #[test]
        fn should_throw_when_mappings_are_added_out_of_order() {
            let mut smg = SourceMapGenerator::new(Some("out.js"));
            smg.add_source("in.js", None)
                .add_line()
                .add_mapping(10, Some("in.js"), Some(0), Some(0))
                .unwrap();
            let err = smg
                .add_mapping(0, Some("in.js"), Some(0), Some(0))
                .unwrap_err();
            assert_eq!(err, SourceMapError::MappingOutOfOrder);
            assert_eq!(err.to_string(), "Mapping should be added in output order");
        }

        #[test]
        fn should_throw_when_adding_segments_before_any_line_is_created() {
            let mut smg = SourceMapGenerator::new(Some("out.js"));
            smg.add_source("in.js", None);
            let err = smg
                .add_mapping(0, Some("in.js"), Some(0), Some(0))
                .unwrap_err();
            assert_eq!(err, SourceMapError::NoCurrentLine);
            assert_eq!(
                err.to_string(),
                "A line must be added before mappings can be added"
            );
        }

        #[test]
        fn should_throw_when_adding_segments_referencing_unknown_sources() {
            let mut smg = SourceMapGenerator::new(Some("out.js"));
            smg.add_source("in.js", None).add_line();
            let err = smg
                .add_mapping(0, Some("in_.js"), Some(0), Some(0))
                .unwrap_err();
            assert_eq!(
                err,
                SourceMapError::UnknownSourceFile("in_.js".to_string())
            );
            assert_eq!(err.to_string(), "Unknown source file \"in_.js\"");
        }

        #[test]
        fn should_throw_when_adding_segments_without_column() {
            let mut smg = SourceMapGenerator::new(Some("out.js"));
            smg.add_source("in.js", None).add_line();
            let err = smg.add_mapping(None, None, None, None).unwrap_err();
            assert_eq!(err, SourceMapError::MissingColumn);
            assert_eq!(
                err.to_string(),
                "The column in the generated code must be provided"
            );
        }

        #[test]
        fn should_throw_when_adding_segments_with_a_source_url_but_no_position() {
            let mut smg1 = SourceMapGenerator::new(Some("out.js"));
            smg1.add_source("in.js", None).add_line();
            let err1 = smg1.add_mapping(0, Some("in.js"), None, None).unwrap_err();
            assert_eq!(err1, SourceMapError::MissingSourceLocation);
            assert_eq!(
                err1.to_string(),
                "The source location must be provided when a source url is provided"
            );

            let mut smg2 = SourceMapGenerator::new(Some("out.js"));
            smg2.add_source("in.js", None).add_line();
            let err2 = smg2
                .add_mapping(0, Some("in.js"), Some(0), None)
                .unwrap_err();
            assert_eq!(err2, SourceMapError::MissingSourceLocation);
            assert_eq!(
                err2.to_string(),
                "The source location must be provided when a source url is provided"
            );
        }
    }
}
