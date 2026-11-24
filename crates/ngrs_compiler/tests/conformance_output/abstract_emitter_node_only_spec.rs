//! 1:1 port of `@angular/compiler/test/output/abstract_emitter_node_only_spec.ts`

use std::sync::Arc;

use ngrs_compiler::output::EmitterVisitorContext;
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

use super::source_map_util::{GenPosition, SourceLocation, original_position_for};

// All lines / columns indexes are 0-based
// Note: source-map line indexes are 1-based, column 0-based
fn expect_map(
    ctx: &EmitterVisitorContext,
    gen_line: usize,
    gen_col: usize,
    source: Option<&str>,
    src_line: Option<usize>,
    src_col: Option<usize>,
) {
    let sm = ctx
        .to_source_map_generator("o.ts", 0)
        .to_json()
        .expect("source map should exist");
    let gen_position = GenPosition {
        line: gen_line + 1,
        column: gen_col,
    };
    let orig_position = original_position_for(&sm, gen_position);
    assert_eq!(orig_position.source.as_deref(), source);
    assert_eq!(orig_position.line, src_line.map(|l| l + 1));
    assert_eq!(orig_position.column, src_col);
}

// returns the number of segments per line
fn nb_segments_per_line(ctx: &EmitterVisitorContext) -> Vec<usize> {
    let sm = ctx
        .to_source_map_generator("o.ts", 0)
        .to_json()
        .expect("source map should exist");
    sm.mappings
        .split(';')
        .map(|l| l.matches(',').count() + 1)
        .collect()
}

fn create_source_span(file: &Arc<ParseSourceFile>, idx: usize) -> ParseSourceSpan {
    let col = 2 * idx;
    let start = ParseLocation::new(Arc::clone(file), col, 0, col);
    let end = ParseLocation::new(Arc::clone(file), col + 2, 0, col + 2);
    ParseSourceSpan::new(start, end)
}

mod abstract_emitter_node_only {
    use super::*;

    mod emitter_visitor_context {
        use super::*;

        fn files() -> (Arc<ParseSourceFile>, Arc<ParseSourceFile>) {
            (
                Arc::new(ParseSourceFile::new("a0a1a2a3a4a5a6a7a8a9", "a.js")),
                Arc::new(ParseSourceFile::new("b0b1b2b3b4b5b6b7b8b9", "b.js")),
            )
        }

        #[test]
        fn should_add_source_files_to_the_source_map() {
            let (file_a, file_b) = files();
            let mut ctx = EmitterVisitorContext::create_root();
            ctx.print(Some(&create_source_span(&file_a, 0)), "o0", false);
            ctx.print(Some(&create_source_span(&file_a, 1)), "o1", false);
            ctx.print(Some(&create_source_span(&file_b, 0)), "o2", false);
            ctx.print(Some(&create_source_span(&file_b, 1)), "o3", false);
            let sm = ctx
                .to_source_map_generator("o.ts", 0)
                .to_json()
                .expect("source map should exist");
            assert_eq!(sm.sources, vec![file_a.url.clone(), file_b.url.clone()]);
            assert_eq!(
                sm.sources_content,
                vec![Some(file_a.content.clone()), Some(file_b.content.clone())]
            );
        }

        #[test]
        fn should_generate_a_valid_mapping() {
            let (file_a, file_b) = files();
            let mut ctx = EmitterVisitorContext::create_root();
            ctx.print(Some(&create_source_span(&file_a, 0)), "fileA-0", false);
            ctx.println(Some(&create_source_span(&file_b, 1)), "fileB-1");
            ctx.print(Some(&create_source_span(&file_a, 2)), "fileA-2", false);

            expect_map(&ctx, 0, 0, Some("a.js"), Some(0), Some(0));
            expect_map(&ctx, 0, 7, Some("b.js"), Some(0), Some(2));
            expect_map(&ctx, 1, 0, Some("a.js"), Some(0), Some(4));
        }

        #[test]
        fn should_be_able_to_shift_the_content() {
            let (file_a, _file_b) = files();
            let mut ctx = EmitterVisitorContext::create_root();
            ctx.print(Some(&create_source_span(&file_a, 0)), "fileA-0", false);

            let sm = ctx
                .to_source_map_generator("o.ts", 10)
                .to_json()
                .expect("source map should exist");
            assert_eq!(
                original_position_for(
                    &sm,
                    GenPosition {
                        line: 11,
                        column: 0
                    }
                ),
                SourceLocation {
                    line: Some(1),
                    column: Some(0),
                    source: Some("a.js".to_string()),
                }
            );
        }

        #[test]
        fn should_use_the_default_source_file_for_the_first_character() {
            let mut ctx = EmitterVisitorContext::create_root();
            ctx.print(None, "fileA-0", false);
            expect_map(&ctx, 0, 0, Some("o.ts"), Some(0), Some(0));
        }

        #[test]
        fn should_use_an_explicit_mapping_for_the_first_character() {
            let (file_a, _file_b) = files();
            let mut ctx = EmitterVisitorContext::create_root();
            ctx.print(Some(&create_source_span(&file_a, 0)), "fileA-0", false);
            expect_map(&ctx, 0, 0, Some("a.js"), Some(0), Some(0));
        }

        #[test]
        fn should_map_leading_segment_without_span() {
            let (file_a, _file_b) = files();
            let mut ctx = EmitterVisitorContext::create_root();
            ctx.print(None, "....", false);
            ctx.print(Some(&create_source_span(&file_a, 0)), "fileA-0", false);

            expect_map(&ctx, 0, 0, Some("o.ts"), Some(0), Some(0));
            expect_map(&ctx, 0, 4, Some("a.js"), Some(0), Some(0));
            assert_eq!(nb_segments_per_line(&ctx), vec![2]);
        }

        #[test]
        fn should_handle_indent() {
            let (file_a, _file_b) = files();
            let mut ctx = EmitterVisitorContext::create_root();
            ctx.inc_indent();
            ctx.println(Some(&create_source_span(&file_a, 0)), "fileA-0");
            ctx.inc_indent();
            ctx.println(Some(&create_source_span(&file_a, 1)), "fileA-1");
            ctx.dec_indent();
            ctx.println(Some(&create_source_span(&file_a, 2)), "fileA-2");

            expect_map(&ctx, 0, 0, Some("o.ts"), Some(0), Some(0));
            expect_map(&ctx, 0, 2, Some("a.js"), Some(0), Some(0));
            expect_map(&ctx, 1, 0, None, None, None);
            expect_map(&ctx, 1, 2, None, None, None);
            expect_map(&ctx, 1, 4, Some("a.js"), Some(0), Some(2));
            expect_map(&ctx, 2, 0, None, None, None);
            expect_map(&ctx, 2, 2, Some("a.js"), Some(0), Some(4));

            assert_eq!(nb_segments_per_line(&ctx), vec![2, 1, 1]);

            // Verify `span_of` parity including columns within leading indentation
            assert_eq!(ctx.span_of(0, 0), Some(&create_source_span(&file_a, 0)));
            assert_eq!(ctx.span_of(0, 2), Some(&create_source_span(&file_a, 0)));
            assert_eq!(ctx.span_of(1, 0), Some(&create_source_span(&file_a, 1)));
            assert_eq!(ctx.span_of(1, 4), Some(&create_source_span(&file_a, 1)));
            assert_eq!(ctx.span_of(1, 11), None);
        }

        #[test]
        fn should_coalesce_identical_span() {
            let (file_a, file_b) = files();
            let mut ctx = EmitterVisitorContext::create_root();
            let span = create_source_span(&file_a, 0);
            ctx.print(Some(&span), "fileA-0", false);
            ctx.print(None, "...", false);
            ctx.print(Some(&span), "fileA-0", false);
            ctx.print(Some(&create_source_span(&file_b, 0)), "fileB-0", false);

            expect_map(&ctx, 0, 0, Some("a.js"), Some(0), Some(0));
            expect_map(&ctx, 0, 7, Some("a.js"), Some(0), Some(0));
            expect_map(&ctx, 0, 10, Some("a.js"), Some(0), Some(0));
            expect_map(&ctx, 0, 17, Some("b.js"), Some(0), Some(0));

            assert_eq!(nb_segments_per_line(&ctx), vec![2]);
        }
    }
}
