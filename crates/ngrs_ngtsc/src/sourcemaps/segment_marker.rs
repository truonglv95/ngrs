//! Segment markers and line/column offset arithmetic for Source Map flattening.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/sourcemaps/src/segment_marker.ts`.

use std::sync::Arc;

/// A marker indicating the start of a segment in a mapping, optionally linked to the next
/// segment marker in the same original source file.
///
/// Mirrors `SegmentMarker` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/segment_marker.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentMarker {
    pub line: usize,
    pub column: usize,
    pub position: usize,
    pub next: Option<Arc<SegmentMarker>>,
}

impl Drop for SegmentMarker {
    fn drop(&mut self) {
        let mut cursor = self.next.take();
        while let Some(arc) = cursor {
            match Arc::try_unwrap(arc) {
                Ok(mut inner) => cursor = inner.next.take(),
                Err(_) => break,
            }
        }
    }
}

impl SegmentMarker {
    /// Creates a [`SegmentMarker`] with `next: None`.
    pub const fn new(line: usize, column: usize, position: usize) -> Self {
        Self {
            line,
            column,
            position,
            next: None,
        }
    }

    /// Creates a [`SegmentMarker`] linked to `next`.
    pub fn with_next(line: usize, column: usize, position: usize, next: SegmentMarker) -> Self {
        Self {
            line,
            column,
            position,
            next: Some(Arc::new(next)),
        }
    }

    /// Returns a copy of `self` with `next` cleared to `None`.
    #[must_use]
    pub const fn without_next(&self) -> Self {
        Self {
            line: self.line,
            column: self.column,
            position: self.position,
            next: None,
        }
    }
}

/// Compares two [`SegmentMarker`]s by `position`:
/// returns `< 0` if `a` precedes `b`, `> 0` if `a` follows `b`, and `0` if equal.
///
/// Mirrors `compareSegments` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/segment_marker.ts`.
#[inline]
pub fn compare_segments(a: &SegmentMarker, b: &SegmentMarker) -> isize {
    (a.position as isize) - (b.position as isize)
}

/// Returns a new [`SegmentMarker`] offset by `offset` UTF-16 code units along
/// `start_of_line_positions`.
///
/// When `offset == 0`, returns a clone of `marker` (preserving `next`).
///
/// Mirrors `offsetSegment` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/segment_marker.ts`.
pub fn offset_segment(
    start_of_line_positions: &[usize],
    marker: &SegmentMarker,
    offset: isize,
) -> SegmentMarker {
    if offset == 0 {
        return marker.clone();
    }

    let mut line = marker.line.min(start_of_line_positions.len().saturating_sub(1));
    let position = (marker.position as isize + offset).max(0) as usize;

    while line + 1 < start_of_line_positions.len()
        && start_of_line_positions[line + 1] <= position
    {
        line += 1;
    }
    while line > 0 && start_of_line_positions[line] > position {
        line -= 1;
    }

    let column = position.saturating_sub(start_of_line_positions[line]);
    SegmentMarker {
        line,
        column,
        position,
        next: None,
    }
}
