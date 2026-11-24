//! Line-start computation and byte-offset-to-line/column lookup for template sources.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/line_mappings.ts`.

/// 0-based line and column offset returned by [`get_line_and_character_from_position`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineAndCharacter {
    pub line: usize,
    pub character: usize,
}

/// Computes the byte-offset line-starts map of `text`, handling `\r\n`, `\r`, `\n`,
/// `\u{2028}` (`LINE SEPARATOR`), and `\u{2029}` (`PARAGRAPH SEPARATOR`).
///
/// Mirrors `computeLineStartsMap` in `@angular/compiler-cli/src/ngtsc/typecheck/src/line_mappings.ts`.
pub fn compute_line_starts_map(text: &str) -> Vec<usize> {
    let mut result = vec![0];
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut pos = 0;

    while pos < len {
        let b = bytes[pos];
        if b == b'\r' {
            pos += 1;
            if pos < len && bytes[pos] == b'\n' {
                pos += 1;
            }
            result.push(pos);
        } else if b == b'\n' {
            pos += 1;
            result.push(pos);
        } else if b == 0xe2
            && pos + 2 < len
            && bytes[pos + 1] == 0x80
            && (bytes[pos + 2] == 0xa8 || bytes[pos + 2] == 0xa9)
        {
            // U+2028 (E2 80 A8) or U+2029 (E2 80 A9)
            pos += 3;
            result.push(pos);
        } else {
            pos += 1;
        }
    }

    result.push(pos);
    result
}

/// Resolves the 0-based [`LineAndCharacter`] for `position` using a precomputed `line_starts_map`.
///
/// Mirrors `getLineAndCharacterFromPosition` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/line_mappings.ts`.
pub fn get_line_and_character_from_position(
    line_starts_map: &[usize],
    position: usize,
) -> LineAndCharacter {
    if line_starts_map.is_empty() {
        return LineAndCharacter {
            line: 0,
            character: position,
        };
    }
    let line_index = find_closest_line_start_position(line_starts_map, position);
    let line_start = line_starts_map[line_index];
    LineAndCharacter {
        line: line_index,
        character: position.saturating_sub(line_start),
    }
}

fn find_closest_line_start_position(lines_map: &[usize], position: usize) -> usize {
    let mut low = 0usize;
    let mut high = lines_map.len();

    // Note: `compute_line_starts_map` appends an extra sentinel `pos` at the end, matching TS;
    // ignore the trailing duplicate sentinel when `lines_map.len() > 1` and `position == last`.
    if high > 1 && lines_map[high - 1] == lines_map[high - 2] {
        high -= 1;
    }

    while low < high {
        let mid = low + (high - low) / 2;
        if lines_map[mid] <= position {
            low = mid + 1;
        } else {
            high = mid;
        }
    }

    low.saturating_sub(1)
}
