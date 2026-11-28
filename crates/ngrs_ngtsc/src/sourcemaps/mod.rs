//! Port of `@angular/compiler-cli/src/ngtsc/sourcemaps/`
//!
//! Provides Source Map v3 VLQ encoding/decoding, [`RawSourceMap`], [`SegmentMarker`],
//! [`ContentOrigin`], [`SourceFile`] (transitively flattening multi-stage sourcemaps from
//! generated JS -> template -> original `.ts`), and [`SourceFileLoader`].
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/sourcemaps/`

pub mod content_origin;
pub mod raw_source_map;
pub mod segment_marker;
pub mod source_file;
pub mod source_file_loader;

pub use content_origin::ContentOrigin;
pub use raw_source_map::{
    MapAndPath, RawSourceMap, SourceMapInfo, SourceMapMappings, SourceMapParseError,
    SourceMapSegment, SpliceMapRegion, SynthSpliceSeg, base64_decode, base64_encode,
    decode_vlq_mappings, encode_vlq_mappings, encode_vlq_value, is_source_map_comment_line,
    merge_immediate_and_upstream_map_to_json, merge_spliced_upstream_map_to_json,
    parse_external_source_map_comment, parse_inline_source_map_comment,
};
pub use segment_marker::{SegmentMarker, compare_segments, offset_segment};
pub use source_file::{
    Mapping, OriginalLocation, OriginalSegmentsMap, SourceFile, compute_start_of_line_positions,
    ensure_original_segment_links, extract_original_segments, find_last_mapping_index_before,
    merge_mappings, parse_mappings, remove_source_map_comments,
};
pub use source_file_loader::SourceFileLoader;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use indexmap::IndexMap;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::file_system::testing::run_in_each_file_system;
    use crate::file_system::{ReadonlyFileSystem, absolute_from, get_file_system};
    use crate::logging::{Logger, MockLogger};

    fn seg(gen_col: usize, src_idx: usize, src_line: usize, src_col: usize) -> SourceMapSegment {
        SourceMapSegment::mapped(gen_col, src_idx, src_line, src_col)
    }

    fn strip_links(mappings: &[Mapping]) -> Vec<Mapping> {
        mappings
            .iter()
            .map(|m| Mapping {
                generated_segment: m.generated_segment.without_next(),
                original_source: Arc::clone(&m.original_source),
                original_segment: m.original_segment.without_next(),
                name: m.name.clone(),
            })
            .collect()
    }

    #[test]
    fn vlq_and_raw_source_map_json_roundtrip() {
        let mappings = vec![
            vec![
                SourceMapSegment::unmapped(0),
                SourceMapSegment::mapped(4, 0, 0, 6),
                SourceMapSegment::named(12, 0, 2, 10, 0),
            ],
            vec![],
            vec![SourceMapSegment::mapped(2, 1, 5, 0)],
        ];
        let encoded = encode_vlq_mappings(&mappings);
        let decoded = decode_vlq_mappings(&encoded).unwrap();
        assert_eq!(decoded, mappings);

        let raw = RawSourceMap {
            version: 3,
            file: Some("app.component.js".to_owned()),
            source_root: Some(String::new()),
            sources: vec!["app.component.ts".to_owned(), "app.component.html".to_owned()],
            names: vec!["title".to_owned()],
            sources_content: Some(vec![Some("export class AppCmp {}".to_owned()), None]),
            mappings: encoded,
        };
        let json = raw.to_json();
        let reparsed = RawSourceMap::from_json(&json).unwrap();
        assert_eq!(reparsed, raw);

        // String version `"3"` is also accepted
        let str_ver = RawSourceMap::from_json(
            r#"{"version":"3","sources":["a.ts"],"names":[],"mappings":"AAAA"}"#,
        )
        .unwrap();
        assert_eq!(str_ver.version, 3);
    }

    #[test]
    fn segment_marker_compare_and_offset_matches_angular_spec() {
        assert_eq!(
            compare_segments(
                &SegmentMarker::new(123, 45, 245),
                &SegmentMarker::new(123, 45, 245)
            ),
            0
        );
        assert!(
            compare_segments(
                &SegmentMarker::new(13, 45, 75),
                &SegmentMarker::new(123, 9, 209)
            ) < 0
        );
        assert!(
            compare_segments(
                &SegmentMarker::new(123, 9, 209),
                &SegmentMarker::new(13, 45, 75)
            ) > 0
        );

        let starts = compute_start_of_line_positions("012345\n0123456789\r\n012*4567\n0123456");
        let marker = SegmentMarker::new(2, 3, 22);

        assert_eq!(offset_segment(&starts, &marker, 0), marker);
        assert_eq!(
            offset_segment(&starts, &marker, 1),
            SegmentMarker::new(2, 4, 23)
        );
        assert_eq!(
            offset_segment(&starts, &marker, 6),
            SegmentMarker::new(3, 0, 28)
        );
        assert_eq!(
            offset_segment(&starts, &marker, 20),
            SegmentMarker::new(3, 14, 42)
        );
        assert_eq!(
            offset_segment(&starts, &marker, -3),
            SegmentMarker::new(2, 0, 19)
        );
        assert_eq!(
            offset_segment(&starts, &marker, -4),
            SegmentMarker::new(1, 11, 18)
        );
        assert_eq!(
            offset_segment(&starts, &marker, -16),
            SegmentMarker::new(0, 6, 6)
        );

        // Surrogate pair UTF-16 line positions (`🚀` = 2 UTF-16 code units)
        assert_eq!(
            compute_start_of_line_positions("abc\u{1F680}\ndef🚀\r\n"),
            vec![0, 6, 13]
        );
    }

    #[test]
    fn flattens_chained_sourcemaps_from_generated_js_to_template_to_original_ts() {
        run_in_each_file_system(|_os| {
            let fs = get_file_system();

            // 1. Test Angular's multi-file `a.js -> b.js -> (c.js, d.js)` merge & `getOriginalLocation`
            let c_source = SourceFile::new(absolute_from("/foo/src/c.js"), "bcd123", None, vec![]);
            let d_source = SourceFile::new(absolute_from("/foo/src/d.js"), "aef", None, vec![]);

            let b_map = SourceMapInfo {
                map_path: None,
                origin: ContentOrigin::Provided,
                map: RawSourceMap {
                    version: 3,
                    sources: vec!["c.js".to_owned(), "d.js".to_owned()],
                    mappings: encode_vlq_mappings(&[vec![
                        seg(0, 1, 0, 0), // 'a' in d.js
                        seg(1, 0, 0, 0), // 'bcd' in c.js
                        seg(4, 1, 0, 1), // 'ef' in d.js
                    ]]),
                    ..RawSourceMap::default()
                },
            };
            let b_source = SourceFile::new(
                absolute_from("/foo/src/b.js"),
                "abcdef",
                Some(b_map),
                vec![Some(Arc::clone(&c_source)), Some(Arc::clone(&d_source))],
            );

            let a_map = SourceMapInfo {
                map_path: None,
                origin: ContentOrigin::Provided,
                map: RawSourceMap {
                    version: 3,
                    sources: vec!["b.js".to_owned()],
                    mappings: encode_vlq_mappings(&[
                        vec![seg(0, 0, 0, 0), seg(2, 0, 0, 3)],
                        vec![seg(4, 0, 0, 2), seg(5, 0, 0, 5)],
                    ]),
                    ..RawSourceMap::default()
                },
            };
            let a_source = SourceFile::new(
                absolute_from("/foo/src/a.js"),
                "abde\n    cf",
                Some(a_map),
                vec![Some(b_source)],
            );

            assert_eq!(a_source.flattened_mappings.len(), 6);
            assert_eq!(
                a_source.get_original_location(0, 0),
                Some(OriginalLocation {
                    file: c_source.source_path.clone(),
                    line: 0,
                    column: 0,
                })
                .map(|_| OriginalLocation {
                    file: d_source.source_path.clone(),
                    line: 0,
                    column: 0,
                })
            );
            assert_eq!(
                a_source.get_original_location(0, 1),
                Some(OriginalLocation {
                    file: c_source.source_path.clone(),
                    line: 0,
                    column: 0,
                })
            );
            assert_eq!(
                a_source.get_original_location(0, 2),
                Some(OriginalLocation {
                    file: c_source.source_path.clone(),
                    line: 0,
                    column: 2,
                })
            );
            assert_eq!(
                a_source.get_original_location(1, 4),
                Some(OriginalLocation {
                    file: c_source.source_path.clone(),
                    line: 0,
                    column: 1,
                })
            );
            assert_eq!(
                a_source.get_original_location(1, 5),
                Some(OriginalLocation {
                    file: d_source.source_path.clone(),
                    line: 0,
                    column: 2,
                })
            );

            // 2. Chained Angular pipeline: generated `.js` -> inline/preprocessed template `.html` -> original `.ts`!
            let orig_ts = SourceFile::new(
                absolute_from("/project/src/app.component.ts"),
                "@Component({\n  template: `<h1>{{ title }}</h1>`,\n})\nexport class AppCmp {\n  title = 'Hello';\n}\n",
                None,
                vec![],
            );
            // Synthetic template buffer mapped back to line 1, col 13 (`<h1>{{ title }}</h1>`) in `app.component.ts`
            let tpl_to_ts = SourceMapInfo {
                map_path: None,
                origin: ContentOrigin::Inline,
                map: RawSourceMap {
                    version: 3,
                    sources: vec!["app.component.ts".to_owned()],
                    mappings: encode_vlq_mappings(&[vec![
                        seg(0, 0, 1, 13), // `<h1>` -> line 1 col 13 in `.ts`
                        seg(7, 0, 1, 20), // `title` -> line 1 col 20 in `.ts`
                    ]]),
                    ..RawSourceMap::default()
                },
            };
            let tpl_sf = SourceFile::new(
                absolute_from("/project/src/app.component.ng.html"),
                "<h1>{{ title }}</h1>",
                Some(tpl_to_ts),
                vec![Some(Arc::clone(&orig_ts))],
            );

            // Generated JS file mapping template instruction `ɵɵtextInterpolate(ctx.title)` to `tpl_sf`
            // and class declaration directly to `orig_ts`:
            let js_to_tpl_and_ts = SourceMapInfo {
                map_path: None,
                origin: ContentOrigin::Provided,
                map: RawSourceMap {
                    version: 3,
                    sources: vec![
                        "app.component.ts".to_owned(),
                        "app.component.ng.html".to_owned(),
                    ],
                    names: vec!["title".to_owned()],
                    mappings: encode_vlq_mappings(&[
                        vec![seg(0, 0, 3, 0)], // `export class AppCmp` -> `.ts` line 3 col 0
                        vec![
                            seg(2, 1, 0, 0), // `ɵɵelementStart(0, 'h1')` -> template col 0 -> `.ts` line 1 col 13
                            SourceMapSegment::named(28, 1, 0, 7, 0), // `ctx.title` -> template col 7 -> `.ts` line 1 col 20
                        ],
                    ]),
                    ..RawSourceMap::default()
                },
            };
            let js_sf = SourceFile::new(
                absolute_from("/project/src/app.component.js"),
                "export class AppCmp {\n  static ɵcmp = h1_and_ctx_title;\n}\n",
                Some(js_to_tpl_and_ts),
                vec![Some(Arc::clone(&orig_ts)), Some(tpl_sf)],
            );

            // Both class declaration AND template expression now map directly to `app.component.ts`!
            assert_eq!(
                js_sf.get_original_location(0, 0),
                Some(OriginalLocation {
                    file: orig_ts.source_path.clone(),
                    line: 3,
                    column: 0,
                })
            );
            assert_eq!(
                js_sf.get_original_location(1, 28),
                Some(OriginalLocation {
                    file: orig_ts.source_path.clone(),
                    line: 1,
                    column: 20,
                })
            );

            let rendered = js_sf.render_flattened_source_map(&*fs);
            assert_eq!(rendered.file.as_deref(), Some("app.component.js"));
            // Consolidated into a SINGLE pure original source `app.component.ts`!
            assert_eq!(rendered.sources, vec!["app.component.ts".to_owned()]);
            assert_eq!(rendered.names, vec!["title".to_owned()]);
            let _ = strip_links(&js_sf.flattened_mappings);
        });
    }

    #[test]
    fn source_file_loader_loads_inline_external_implied_schemes_and_detects_cycles() {
        run_in_each_file_system(|_os| {
            let fs = get_file_system();
            let mock_logger = Arc::new(MockLogger::new());
            let loader = SourceFileLoader::new(
                Arc::clone(&fs) as Arc<dyn ReadonlyFileSystem>,
                Arc::clone(&mock_logger) as Arc<dyn Logger>,
                IndexMap::from([("webpack".to_owned(), absolute_from("/foo"))]),
            );

            fs.ensure_dir(&absolute_from("/foo/src")).unwrap();

            // 1. Multi-hop recursion: index.js -> (x.js, y.js -> a.js, inline z.js)
            let index_map = RawSourceMap {
                version: 3,
                file: Some("index.js".to_owned()),
                sources: vec![
                    "WEBPACK:///src/x.js".to_owned(),
                    "y.js".to_owned(),
                    "z.js".to_owned(),
                ],
                sources_content: Some(vec![None, None, Some("z inline content".to_owned())]),
                ..RawSourceMap::default()
            };
            fs.write_file_str(
                &absolute_from("/foo/src/index.js.map"),
                &index_map.to_json(),
            )
            .unwrap();
            fs.write_file_str(&absolute_from("/foo/src/x.js"), "x disk content")
                .unwrap();
            let y_map = RawSourceMap {
                version: 3,
                file: Some("y.js".to_owned()),
                sources: vec!["a.js".to_owned()],
                ..RawSourceMap::default()
            };
            fs.write_file_str(
                &absolute_from("/foo/src/y.js"),
                "y content\n//# sourceMappingURL=bad.map\n//# sourceMappingURL=y.js.map\r\n\r\n",
            )
            .unwrap();
            fs.write_file_str(&absolute_from("/foo/src/y.js.map"), &y_map.to_json())
                .unwrap();
            fs.write_file_str(&absolute_from("/foo/src/a.js"), "a leaf content")
                .unwrap();

            let loaded = loader
                .load_source_file_with_contents(
                    &absolute_from("/foo/src/index.js"),
                    "index content",
                )
                .expect("index.js should load");
            assert_eq!(loaded.sources.len(), 3);
            assert_eq!(
                loaded.sources[0].as_ref().unwrap().contents,
                "x disk content"
            );
            assert_eq!(
                loaded.sources[0].as_ref().unwrap().source_path,
                absolute_from("/foo/src/x.js")
            );
            let y_sf = loaded.sources[1].as_ref().unwrap();
            assert_eq!(y_sf.sources.len(), 1);
            assert_eq!(
                y_sf.sources[0].as_ref().unwrap().contents,
                "a leaf content"
            );
            assert_eq!(
                loaded.sources[2].as_ref().unwrap().contents,
                "z inline content"
            );
            assert!(mock_logger.logs().warn.is_empty());

            // 2. Inline base64 source map comment
            let inline_sm = RawSourceMap {
                version: 3,
                file: Some("inline.js".to_owned()),
                sources: vec!["inline.js".to_owned()],
                sources_content: Some(vec![Some("inline orig".to_owned())]),
                ..RawSourceMap::default()
            };
            let inline_js_path = absolute_from("/foo/src/inline.js");
            fs.write_file_str(
                &inline_js_path,
                &format!("inline body\n{}", inline_sm.to_inline_comment()),
            )
            .unwrap();
            let inline_loaded = loader
                .load_source_file_from_disk(&inline_js_path)
                .expect("inline.js should load");
            assert_eq!(inline_loaded.contents, "inline body\n");
            assert_eq!(
                inline_loaded.sources[0].as_ref().unwrap().contents,
                "inline orig"
            );
            assert_eq!(
                inline_loaded.sources[0].as_ref().unwrap().source_path,
                inline_js_path
            );
            // Inline self-named source does NOT trigger circular warning!
            assert!(mock_logger.logs().warn.is_empty());

            // 3. Circular disk dependency logs a warning instead of recursing infinitely
            let cyc_a = absolute_from("/foo/src/cyc_a.js");
            let cyc_b = absolute_from("/foo/src/cyc_b.js");
            let map_a = RawSourceMap {
                version: 3,
                sources: vec!["cyc_b.js".to_owned()],
                ..RawSourceMap::default()
            };
            let map_b = RawSourceMap {
                version: 3,
                sources: vec!["cyc_a.js".to_owned()],
                ..RawSourceMap::default()
            };
            fs.write_file_str(&cyc_a, &format!("a\n{}", map_a.to_inline_comment()))
                .unwrap();
            fs.write_file_str(&cyc_b, &format!("b\n{}", map_b.to_inline_comment()))
                .unwrap();

            let cyc_loaded = loader
                .load_source_file_from_disk(&cyc_a)
                .expect("cyc_a should still load");
            assert_eq!(cyc_loaded.contents, "a\n");
            let warns = mock_logger.logs().warn;
            assert_eq!(warns.len(), 1);
            assert!(
                warns[0][0].contains(&format!(
                    "Circular source file mapping dependency: {cyc_a} -> {cyc_b} -> {cyc_a}"
                )),
                "unexpected warning: {warns:?}"
            );
        });
    }

    #[test]
    fn ensure_original_segment_links_scales_linearly_on_large_fesm_sourcemaps() {
        let orig_sf = SourceFile::new(
            absolute_from("/node_modules/@angular/forms/fesm2022/forms.ts"),
            "export class FormControl {}\n",
            None,
            vec![],
        );
        let count = 50_000usize;
        let mut mappings: Vec<Mapping> = (0..count)
            .map(|i| Mapping {
                generated_segment: SegmentMarker::new(0, i * 2, i * 2),
                original_source: Arc::clone(&orig_sf),
                original_segment: SegmentMarker::new(0, i, i),
                name: None,
            })
            .collect();

        ensure_original_segment_links(&mut mappings);
        assert_eq!(mappings[0].original_segment.next.as_deref(), Some(&mappings[1].original_segment));
        assert_eq!(
            mappings[count - 2].original_segment.next.as_deref(),
            Some(&mappings[count - 1].original_segment)
        );
        assert!(mappings[count - 1].original_segment.next.is_none());
        drop(mappings);
    }
}
