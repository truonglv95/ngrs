//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/sourcemaps/test/source_file_loader_spec.ts`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::file_system::{FileSystem, ReadonlyFileSystem, absolute_from, get_file_system};
use ngrs_ngtsc::logging::{Logger, MockLogger};
use ngrs_ngtsc::sourcemaps::{RawSourceMap, SourceFileLoader, base64_encode};
use pretty_assertions::assert_eq;

fn setup_loader() -> (Arc<dyn FileSystem>, Arc<MockLogger>, SourceFileLoader) {
    let fs = get_file_system();
    let logger = Arc::new(MockLogger::new());
    let registry = SourceFileLoader::new(
        Arc::clone(&fs) as Arc<dyn ReadonlyFileSystem>,
        Arc::clone(&logger) as Arc<dyn Logger>,
        IndexMap::from([("webpack".to_owned(), absolute_from("/foo"))]),
    );
    (fs, logger, registry)
}

fn create_raw_source_map(file: Option<&str>) -> RawSourceMap {
    RawSourceMap {
        version: 3,
        file: file.map(str::to_owned),
        source_root: Some(String::new()),
        sources: Vec::new(),
        sources_content: Some(Vec::new()),
        names: Vec::new(),
        mappings: String::new(),
    }
}

#[test]
fn load_source_file_should_load_a_file_with_no_source_map_and_inline_contents() {
    run_in_each_file_system(|_os| {
        let (_fs, _logger, registry) = setup_loader();
        let source_file = registry
            .load_source_file_with_contents(&absolute_from("/foo/src/index.js"), "some inline content")
            .expect("Expected source file to be defined");
        assert_eq!(source_file.contents, "some inline content");
        assert_eq!(source_file.source_path, absolute_from("/foo/src/index.js"));
        assert!(source_file.raw_map.is_none());
        assert!(source_file.sources.is_empty());
    });
}

#[test]
fn load_source_file_should_load_a_file_with_no_source_map_and_read_its_contents_from_disk() {
    run_in_each_file_system(|_os| {
        let (fs, _logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
        fs.write_file_str(&absolute_from("/foo/src/index.js"), "some external content")
            .unwrap();
        let source_file = registry
            .load_source_file_from_disk(&absolute_from("/foo/src/index.js"))
            .expect("Expected source file to be defined");
        assert_eq!(source_file.contents, "some external content");
        assert_eq!(source_file.source_path, absolute_from("/foo/src/index.js"));
        assert!(source_file.raw_map.is_none());
        assert!(source_file.sources.is_empty());
    });
}

#[test]
fn load_source_file_should_load_a_file_with_an_external_source_map() {
    run_in_each_file_system(|_os| {
        let (fs, _logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
        let source_map = create_raw_source_map(Some("index.js"));
        fs.write_file_str(
            &absolute_from("/foo/src/external.js.map"),
            &source_map.to_json(),
        )
        .unwrap();
        let source_file = registry
            .load_source_file_with_contents(
                &absolute_from("/foo/src/index.js"),
                "some inline content\n//# sourceMappingURL=external.js.map",
            )
            .expect("Expected source file to be defined");
        let raw_map = source_file
            .raw_map
            .as_ref()
            .expect("Expected source map to be defined");
        assert_eq!(raw_map.map, source_map);
    });
}

#[test]
fn load_source_file_should_only_read_source_map_comments_from_the_last_line_of_a_file() {
    run_in_each_file_system(|_os| {
        let (fs, _logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
        let source_map = create_raw_source_map(Some("index.js"));
        fs.write_file_str(
            &absolute_from("/foo/src/external.js.map"),
            &source_map.to_json(),
        )
        .unwrap();
        let source_file = registry
            .load_source_file_with_contents(
                &absolute_from("/foo/src/index.js"),
                [
                    "some content",
                    "//# sourceMappingURL=bad.js.map",
                    "some more content",
                    "//# sourceMappingURL=external.js.map",
                ]
                .join("\n"),
            )
            .expect("Expected source file to be defined");
        let raw_map = source_file
            .raw_map
            .as_ref()
            .expect("Expected source map to be defined");
        assert_eq!(raw_map.map, source_map);
    });
}

#[test]
fn load_source_file_should_only_read_source_map_comments_from_last_non_blank_line_lf_and_crlf() {
    for eol_marker in ["\n", "\r\n"] {
        run_in_each_file_system(|_os| {
            let (fs, _logger, registry) = setup_loader();
            fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
            let source_map = create_raw_source_map(Some("index.js"));
            fs.write_file_str(
                &absolute_from("/foo/src/external.js.map"),
                &source_map.to_json(),
            )
            .unwrap();
            let source_file = registry
                .load_source_file_with_contents(
                    &absolute_from("/foo/src/index.js"),
                    [
                        "some content",
                        "//# sourceMappingURL=bad.js.map",
                        "some more content",
                        "//# sourceMappingURL=external.js.map",
                        "",
                        "",
                    ]
                    .join(eol_marker),
                )
                .expect("Expected source file to be defined");
            let raw_map = source_file
                .raw_map
                .as_ref()
                .expect("Expected source map to be defined");
            assert_eq!(raw_map.map, source_map);
        });
    }
}

#[test]
fn load_source_file_should_handle_a_missing_external_source_map() {
    run_in_each_file_system(|_os| {
        let (fs, _logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
        let source_file = registry
            .load_source_file_with_contents(
                &absolute_from("/foo/src/index.js"),
                "some inline content\n//# sourceMappingURL=external.js.map",
            )
            .expect("Expected source file to be defined");
        assert!(source_file.raw_map.is_none());
    });
}

#[test]
fn load_source_file_should_load_a_file_with_an_inline_encoded_source_map() {
    run_in_each_file_system(|_os| {
        let (_fs, _logger, registry) = setup_loader();
        let source_map = create_raw_source_map(Some("index.js"));
        let encoded_source_map = base64_encode(source_map.to_json().as_bytes());
        let source_file = registry
            .load_source_file_with_contents(
                &absolute_from("/foo/src/index.js"),
                format!(
                    "some inline content\n//# sourceMappingURL=data:application/json;charset=utf-8;base64,{encoded_source_map}"
                ),
            )
            .expect("Expected source file to be defined");
        let raw_map = source_file
            .raw_map
            .as_ref()
            .expect("Expected source map to be defined");
        assert_eq!(raw_map.map, source_map);
    });
}

#[test]
fn load_source_file_should_load_a_file_with_an_implied_source_map() {
    run_in_each_file_system(|_os| {
        let (fs, _logger, registry) = setup_loader();
        let source_map = create_raw_source_map(Some("index.js"));
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
        fs.write_file_str(
            &absolute_from("/foo/src/index.js.map"),
            &source_map.to_json(),
        )
        .unwrap();
        let source_file = registry
            .load_source_file_with_contents(&absolute_from("/foo/src/index.js"), "some inline content")
            .expect("Expected source file to be defined");
        let raw_map = source_file
            .raw_map
            .as_ref()
            .expect("Expected source map to be defined");
        assert_eq!(raw_map.map, source_map);
    });
}

#[test]
fn load_source_file_should_handle_missing_implied_source_map_file() {
    run_in_each_file_system(|_os| {
        let (fs, _logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
        let source_file = registry
            .load_source_file_with_contents(&absolute_from("/foo/src/index.js"), "some inline content")
            .expect("Expected source file to be defined");
        assert!(source_file.raw_map.is_none());
    });
}

#[test]
fn load_source_file_should_recurse_into_external_original_source_files_referenced_from_source_maps()
{
    run_in_each_file_system(|_os| {
        let (fs, _logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();

        let mut index_source_map = create_raw_source_map(Some("index.js"));
        index_source_map.sources =
            vec!["x.js".to_owned(), "y.js".to_owned(), "z.js".to_owned()];
        index_source_map.sources_content = Some(vec![None, None, Some("z content".to_owned())]);
        fs.write_file_str(
            &absolute_from("/foo/src/index.js.map"),
            &index_source_map.to_json(),
        )
        .unwrap();

        fs.write_file_str(&absolute_from("/foo/src/x.js"), "x content")
            .unwrap();

        let mut y_source_map = create_raw_source_map(Some("y.js"));
        y_source_map.sources = vec!["a.js".to_owned()];
        fs.write_file_str(&absolute_from("/foo/src/y.js"), "y content")
            .unwrap();
        fs.write_file_str(&absolute_from("/foo/src/y.js.map"), &y_source_map.to_json())
            .unwrap();
        fs.write_file_str(&absolute_from("/foo/src/z.js"), "z content")
            .unwrap();
        fs.write_file_str(&absolute_from("/foo/src/a.js"), "a content")
            .unwrap();

        let source_file = registry
            .load_source_file_with_contents(&absolute_from("/foo/src/index.js"), "index content")
            .expect("Expected source file to be defined");

        assert_eq!(source_file.contents, "index content");
        assert_eq!(source_file.source_path, absolute_from("/foo/src/index.js"));
        let raw_map = source_file
            .raw_map
            .as_ref()
            .expect("Expected source map to be defined");
        assert_eq!(raw_map.map, index_source_map);

        assert_eq!(source_file.sources.len(), 3);

        let src_x = source_file.sources[0].as_ref().unwrap();
        assert_eq!(src_x.contents, "x content");
        assert_eq!(src_x.source_path, absolute_from("/foo/src/x.js"));
        assert!(src_x.raw_map.is_none());
        assert!(src_x.sources.is_empty());

        let src_y = source_file.sources[1].as_ref().unwrap();
        assert_eq!(src_y.contents, "y content");
        assert_eq!(src_y.source_path, absolute_from("/foo/src/y.js"));
        assert_eq!(src_y.raw_map.as_ref().unwrap().map, y_source_map);

        assert_eq!(src_y.sources.len(), 1);
        let src_a = src_y.sources[0].as_ref().unwrap();
        assert_eq!(src_a.contents, "a content");
        assert_eq!(src_a.source_path, absolute_from("/foo/src/a.js"));
        assert!(src_a.raw_map.is_none());
        assert!(src_a.sources.is_empty());

        let src_z = source_file.sources[2].as_ref().unwrap();
        assert_eq!(src_z.contents, "z content");
        assert_eq!(src_z.source_path, absolute_from("/foo/src/z.js"));
        assert!(src_z.raw_map.is_none());
        assert!(src_z.sources.is_empty());
    });
}

#[test]
fn load_source_file_should_handle_a_missing_source_file_referenced_from_a_source_map() {
    run_in_each_file_system(|_os| {
        let (fs, _logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();

        let mut index_source_map = create_raw_source_map(Some("index.js"));
        index_source_map.sources = vec!["x.js".to_owned()];
        index_source_map.sources_content = Some(vec![None]);
        fs.write_file_str(
            &absolute_from("/foo/src/index.js.map"),
            &index_source_map.to_json(),
        )
        .unwrap();

        let source_file = registry
            .load_source_file_with_contents(&absolute_from("/foo/src/index.js"), "index content")
            .expect("Expected source file to be defined");

        assert_eq!(source_file.contents, "index content");
        assert_eq!(source_file.source_path, absolute_from("/foo/src/index.js"));
        let raw_map = source_file
            .raw_map
            .as_ref()
            .expect("Expected source map to be defined");
        assert_eq!(raw_map.map, index_source_map);
        assert_eq!(source_file.sources.len(), 1);
        assert!(source_file.sources[0].is_none());
    });
}

#[test]
fn should_log_a_warning_if_there_is_a_cyclic_dependency_in_source_files_loaded_from_disk() {
    run_in_each_file_system(|_os| {
        let (fs, logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();

        let mut a_map = create_raw_source_map(Some("a.js"));
        a_map.sources = vec!["b.js".to_owned()];
        let a_path = absolute_from("/foo/src/a.js");
        fs.write_file_str(
            &a_path,
            &format!("a content\n{}", a_map.to_inline_comment()),
        )
        .unwrap();

        let mut b_map = create_raw_source_map(Some("b.js"));
        b_map.sources = vec!["c.js".to_owned()];
        let b_path = absolute_from("/foo/src/b.js");
        fs.write_file_str(
            &b_path,
            &format!("b content\n{}", b_map.to_inline_comment()),
        )
        .unwrap();

        let mut c_map = create_raw_source_map(Some("c.js"));
        c_map.sources = vec!["a.js".to_owned()];
        let c_path = absolute_from("/foo/src/c.js");
        fs.write_file_str(
            &c_path,
            &format!("c content\n{}", c_map.to_inline_comment()),
        )
        .unwrap();

        let source_file = registry
            .load_source_file_from_disk(&a_path)
            .expect("Expected source file to be defined");
        assert_eq!(source_file.contents, "a content\n");
        assert_eq!(source_file.source_path, absolute_from("/foo/src/a.js"));
        let raw_map = source_file
            .raw_map
            .as_ref()
            .expect("Expected source map to be defined");
        assert_eq!(raw_map.map, a_map);
        assert_eq!(source_file.sources.len(), 1);

        let warns = logger.logs().warn;
        assert!(
            warns[0][0].contains(&format!(
                "Circular source file mapping dependency: {a_path} -> {b_path} -> {c_path} -> {a_path}"
            )),
            "unexpected warn logs: {warns:?}"
        );
    });
}

#[test]
fn should_log_a_warning_if_there_is_a_cyclic_dependency_in_source_maps_loaded_from_disk() {
    run_in_each_file_system(|_os| {
        let (fs, logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
        let a_path = absolute_from("/foo/src/a.js");
        fs.write_file_str(&a_path, "a.js content\n//# sourceMappingURL=a.js.map")
            .unwrap();

        let mut a_map = create_raw_source_map(Some("a.js"));
        a_map.sources = vec!["b.js".to_owned()];
        let a_map_path = absolute_from("/foo/src/a.js.map");
        fs.write_file_str(&a_map_path, &a_map.to_json()).unwrap();

        let b_path = absolute_from("/foo/src/b.js");
        fs.write_file_str(&b_path, "b.js content\n//# sourceMappingURL=a.js.map")
            .unwrap();

        let source_file = registry
            .load_source_file_from_disk(&a_path)
            .expect("Expected source file to be defined");
        assert_eq!(source_file.contents, "a.js content\n");
        assert_eq!(source_file.source_path, absolute_from("/foo/src/a.js"));
        let raw_map = source_file
            .raw_map
            .as_ref()
            .expect("Expected source map to be defined");
        assert_eq!(raw_map.map, a_map);
        assert_eq!(source_file.sources.len(), 1);

        let warns = logger.logs().warn;
        assert!(
            warns[0][0].contains(&format!(
                "Circular source file mapping dependency: {a_path} -> {a_map_path} -> {b_path} -> {a_map_path}"
            )),
            "unexpected warn logs: {warns:?}"
        );

        let inner_source_file = source_file.sources[0]
            .as_ref()
            .expect("Expected inner source file to be defined");
        assert_eq!(inner_source_file.contents, "b.js content\n");
        assert_eq!(inner_source_file.source_path, absolute_from("/foo/src/b.js"));
        assert!(inner_source_file.raw_map.is_none());
        assert_eq!(inner_source_file.sources.len(), 0);
    });
}

#[test]
fn should_not_fail_if_the_filename_of_an_inline_source_looks_like_a_cyclic_dependency() {
    run_in_each_file_system(|_os| {
        let (fs, logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();
        let a_path = absolute_from("/foo/src/a.js");
        let mut a_map = create_raw_source_map(Some("a.js"));
        a_map.sources = vec!["a.js".to_owned()];
        a_map.sources_content = Some(vec![Some("inline original a.js content".to_owned())]);
        fs.write_file_str(
            &a_path,
            &format!("a content\n{}", a_map.to_inline_comment()),
        )
        .unwrap();

        let source_file = registry
            .load_source_file_from_disk(&a_path)
            .expect("Expected source file to be defined");
        assert_eq!(source_file.sources.len(), 1);
        let inline_a = source_file.sources[0].as_ref().unwrap();
        assert_eq!(inline_a.contents, "inline original a.js content");
        assert_eq!(inline_a.source_path, a_path);
        assert!(inline_a.raw_map.is_none());
        assert!(inline_a.sources.is_empty());

        assert_eq!(logger.logs().warn.len(), 0);
    });
}

#[test]
fn should_not_load_source_maps_after_initial_map_from_disk_if_source_file_was_inline() {
    run_in_each_file_system(|_os| {
        let (fs, logger, registry) = setup_loader();
        fs.ensure_dir(&absolute_from("/foo/src")).unwrap();

        let a_path = absolute_from("/foo/src/a.js");
        fs.write_file_str(&a_path, "a.js content\n//# sourceMappingURL=a.js.map")
            .unwrap();
        let a_map_path = absolute_from("/foo/src/a.js.map");
        let mut a_map = create_raw_source_map(Some("a.js"));
        a_map.sources = vec!["b.js".to_owned()];
        fs.write_file_str(&a_map_path, &a_map.to_json()).unwrap();

        let b_path = absolute_from("/foo/src/b.js");
        fs.write_file_str(&b_path, "b.js content\n//# sourceMappingURL=b.js.map")
            .unwrap();
        let b_map_path = absolute_from("/foo/src/b.js.map");
        let mut b_map = create_raw_source_map(Some("b.js"));
        b_map.sources = vec!["c.js".to_owned()];
        b_map.sources_content = Some(vec![Some(
            "c content\n//# sourceMappingURL=c.js.map".to_owned(),
        )]);
        fs.write_file_str(&b_map_path, &b_map.to_json()).unwrap();

        let c_map_path = absolute_from("/foo/src/c.js.map");
        let mut c_map = create_raw_source_map(Some("c.js"));
        c_map.sources = vec!["d.js".to_owned()];
        fs.write_file_str(&c_map_path, &c_map.to_json()).unwrap();

        let source_file = registry
            .load_source_file_from_disk(&a_path)
            .expect("Expected source file to be defined");
        let b_source = source_file.sources[0]
            .as_ref()
            .expect("Expected b source file to be defined");
        let c_source = b_source.sources[0]
            .as_ref()
            .expect("Expected c source file to be defined");

        assert!(c_source.raw_map.is_none());
        assert!(c_source.sources.is_empty());
        assert_eq!(logger.logs().warn.len(), 0);
    });
}

#[test]
fn should_handle_source_paths_that_are_protocol_mapped() {
    for (scheme, mapped_path) in [
        ("WEBPACK://", "/foo/src/index.ts"),
        ("webpack://", "/foo/src/index.ts"),
        ("missing://", "/src/index.ts"),
    ] {
        run_in_each_file_system(|_os| {
            let (fs, _logger, registry) = setup_loader();
            fs.ensure_dir(&absolute_from("/foo/src")).unwrap();

            let mut index_source_map = create_raw_source_map(Some("index.js"));
            index_source_map.sources = vec![format!("{scheme}/src/index.ts")];
            index_source_map.sources_content = Some(vec![Some("original content".to_owned())]);
            fs.write_file_str(
                &absolute_from("/foo/src/index.js.map"),
                &index_source_map.to_json(),
            )
            .unwrap();

            let source_file = registry
                .load_source_file_with_contents(
                    &absolute_from("/foo/src/index.js"),
                    "generated content",
                )
                .expect("Expected source file to be defined");
            let original_source = source_file.sources[0]
                .as_ref()
                .expect("Expected original source file to be defined");
            assert_eq!(original_source.contents, "original content");
            assert_eq!(original_source.source_path, absolute_from(mapped_path));
            assert!(original_source.raw_map.is_none());
            assert!(original_source.sources.is_empty());
        });
    }
}

#[test]
fn should_handle_source_roots_that_are_protocol_mapped() {
    for (scheme, mapped_path) in [
        ("WEBPACK://", "/foo/src/index.ts"),
        ("webpack://", "/foo/src/index.ts"),
        ("missing://", "/src/index.ts"),
    ] {
        run_in_each_file_system(|_os| {
            let (fs, _logger, registry) = setup_loader();
            fs.ensure_dir(&absolute_from("/foo/src")).unwrap();

            let mut index_source_map = create_raw_source_map(Some("index.js"));
            index_source_map.sources = vec!["index.ts".to_owned()];
            index_source_map.sources_content = Some(vec![Some("original content".to_owned())]);
            index_source_map.source_root = Some(format!("{scheme}/src"));
            fs.write_file_str(
                &absolute_from("/foo/src/index.js.map"),
                &index_source_map.to_json(),
            )
            .unwrap();

            let source_file = registry
                .load_source_file_with_contents(
                    &absolute_from("/foo/src/index.js"),
                    "generated content",
                )
                .expect("Expected source file to be defined");
            let original_source = source_file.sources[0]
                .as_ref()
                .expect("Expected original source file to be defined");
            assert_eq!(original_source.contents, "original content");
            assert_eq!(original_source.source_path, absolute_from(mapped_path));
            assert!(original_source.raw_map.is_none());
            assert!(original_source.sources.is_empty());
        });
    }
}
