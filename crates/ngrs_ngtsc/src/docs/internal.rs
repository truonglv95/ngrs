//! Detection of `@internal` `JSDoc` tags and leading comments on class/interface members.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/internal.ts`.

use tsrs_ast::{Node, get_source_file_of_node};
use tsrs_core::P;
use tsrs_core::stringutil::{decode_rune, is_line_break, is_white_space_single_line};

use crate::util::typescript::node_start;

use super::jsdoc_extractor::extract_jsdoc_tags;

/// Returns `true` if `member` has a `JSDoc` `@internal` tag or a leading `// @internal` / `/* @internal */` comment.
pub fn is_internal(member: P<Node>) -> bool {
    extract_jsdoc_tags(member)
        .iter()
        .any(|tag| tag.name == "internal")
        || has_leading_internal_comment(member)
}

/// Checks leading comment ranges before `member` (matching `ts.reduceEachLeadingCommentRange`).
fn has_leading_internal_comment(member: P<Node>) -> bool {
    let Some(sf) = get_source_file_of_node(member) else {
        return false;
    };
    let Some(full_start) = member.pos().source_offset() else {
        return false;
    };
    let Some(start) = node_start(member, Some(sf)) else {
        return false;
    };

    let text = sf.text();
    let bytes = text.as_bytes();
    let mut pos = (full_start as usize).min(bytes.len());
    let limit = (start as usize).min(bytes.len());

    // Match TypeScript's `reduceEachLeadingCommentRange`: when `full_start > 0`, any comment on
    // the same line as the preceding token (before the first line break) is trailing trivia of the
    // preceding token rather than a leading comment of `member`.
    let mut collect_comments = pos == 0;

    while pos < limit {
        let b = bytes[pos];
        match b {
            b'\r' | b'\n' => {
                collect_comments = true;
                pos += 1;
            }
            b' ' | b'\t' | 0x0b | 0x0c => {
                pos += 1;
            }
            b'/' if pos + 1 < limit && bytes[pos + 1] == b'/' => {
                let comment_start = pos;
                pos += 2;
                while pos < limit {
                    let (ch, size) = decode_rune(&bytes[pos..]);
                    if is_line_break(ch) {
                        break;
                    }
                    pos += size;
                }
                if collect_comments && text[comment_start..pos].contains("@internal") {
                    return true;
                }
            }
            b'/' if pos + 1 < limit && bytes[pos + 1] == b'*' => {
                let comment_start = pos;
                pos += 2;
                while pos < limit {
                    if bytes[pos] == b'*' && pos + 1 < limit && bytes[pos + 1] == b'/' {
                        pos += 2;
                        break;
                    }
                    let (_, size) = decode_rune(&bytes[pos..]);
                    pos += size;
                }
                if collect_comments && text[comment_start..pos].contains("@internal") {
                    return true;
                }
            }
            _ if b >= 0x80 => {
                let (ch, size) = decode_rune(&bytes[pos..]);
                if is_line_break(ch) {
                    collect_comments = true;
                    pos += size;
                } else if is_white_space_single_line(ch) {
                    pos += size;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }

    false
}
