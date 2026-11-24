//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/sourcemaps/test/segment_marker_spec.ts`.

use ngrs_ngtsc::sourcemaps::{
    SegmentMarker, compare_segments, compute_start_of_line_positions, offset_segment,
};
use pretty_assertions::assert_eq;

#[test]
fn compare_segments_should_return_0_if_the_segments_are_the_same() {
    assert_eq!(
        compare_segments(&SegmentMarker::new(0, 0, 0), &SegmentMarker::new(0, 0, 0)),
        0
    );
    assert_eq!(
        compare_segments(
            &SegmentMarker::new(123, 0, 200),
            &SegmentMarker::new(123, 0, 200)
        ),
        0
    );
    assert_eq!(
        compare_segments(
            &SegmentMarker::new(0, 45, 45),
            &SegmentMarker::new(0, 45, 45)
        ),
        0
    );
    assert_eq!(
        compare_segments(
            &SegmentMarker::new(123, 45, 245),
            &SegmentMarker::new(123, 45, 245)
        ),
        0
    );
}

#[test]
fn compare_segments_should_return_negative_number_if_first_segment_is_before_second() {
    assert!(
        compare_segments(
            &SegmentMarker::new(0, 0, 0),
            &SegmentMarker::new(0, 45, 45)
        ) < 0
    );
    assert!(
        compare_segments(
            &SegmentMarker::new(123, 0, 200),
            &SegmentMarker::new(123, 45, 245)
        ) < 0
    );
    assert!(
        compare_segments(
            &SegmentMarker::new(13, 45, 75),
            &SegmentMarker::new(123, 45, 245)
        ) < 0
    );
    assert!(
        compare_segments(
            &SegmentMarker::new(13, 45, 75),
            &SegmentMarker::new(123, 9, 209)
        ) < 0
    );
}

#[test]
fn compare_segments_should_return_positive_number_if_first_segment_is_after_second() {
    assert!(
        compare_segments(
            &SegmentMarker::new(0, 45, 45),
            &SegmentMarker::new(0, 0, 0)
        ) > 0
    );
    assert!(
        compare_segments(
            &SegmentMarker::new(123, 45, 245),
            &SegmentMarker::new(123, 0, 200)
        ) > 0
    );
    assert!(
        compare_segments(
            &SegmentMarker::new(123, 45, 245),
            &SegmentMarker::new(13, 45, 75)
        ) > 0
    );
    assert!(
        compare_segments(
            &SegmentMarker::new(123, 9, 209),
            &SegmentMarker::new(13, 45, 75)
        ) > 0
    );
}

#[test]
fn offset_segment_should_return_an_identical_marker_if_offset_is_0() {
    let start_of_line_positions =
        compute_start_of_line_positions("012345\n0123456789\r\n012*4567\n0123456");
    let marker = SegmentMarker::new(2, 3, 20);
    assert_eq!(offset_segment(&start_of_line_positions, &marker, 0), marker);
}

#[test]
fn offset_segment_should_return_a_new_marker_offset_by_the_given_chars() {
    let start_of_line_positions =
        compute_start_of_line_positions("012345\n0123456789\r\n012*4567\n0123456");
    let marker = SegmentMarker::new(2, 3, 22);

    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, 1),
        SegmentMarker::new(2, 4, 23)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, 2),
        SegmentMarker::new(2, 5, 24)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, 4),
        SegmentMarker::new(2, 7, 26)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, 6),
        SegmentMarker::new(3, 0, 28)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, 8),
        SegmentMarker::new(3, 2, 30)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, 20),
        SegmentMarker::new(3, 14, 42)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, -1),
        SegmentMarker::new(2, 2, 21)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, -2),
        SegmentMarker::new(2, 1, 20)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, -3),
        SegmentMarker::new(2, 0, 19)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, -4),
        SegmentMarker::new(1, 11, 18)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, -6),
        SegmentMarker::new(1, 9, 16)
    );
    assert_eq!(
        offset_segment(&start_of_line_positions, &marker, -16),
        SegmentMarker::new(0, 6, 6)
    );
}
