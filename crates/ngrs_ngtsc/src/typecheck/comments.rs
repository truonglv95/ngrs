//! TCB trivia comment scanning (`/*start,end*/`, `/*T:...*/`, `/*D:ignore*/` / `/*ignore*/`) and
//! AST node search helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/comments.ts`.

pub use ngrs_compiler::typecheck::comments::{
    CommentTriviaType, ExpressionIdentifier, IGNORE_FOR_DIAGNOSTICS_MARKER,
    format_absolute_span_comment, format_expression_identifier_body, format_parse_span_comment,
    format_span_comment_body, has_expression_identifier_comment, is_ignore_for_diagnostics_comment,
    parse_directive_id_from_comment, parse_span_comment,
};
use ngrs_compiler::expression_parser::ast::AbsoluteSourceSpan;
use ngrs_compiler::typecheck::ops::codegen::SpanInfo;
use tsrs_ast::{Node, SourceFile, get_source_file_of_node};
use tsrs_core::P;
use tsrs_core::stringutil::{decode_rune, is_line_break, is_white_space_single_line};

/// Kind of comment trivia range yielded by [`for_each_trailing_comment_range`] and
/// [`for_each_leading_comment_range`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScannedCommentKind {
    SingleLine,
    MultiLine,
}

/// Scans trailing comments immediately following `pos` on the same line in `text`, matching
/// `ts.forEachTrailingCommentRange`.
pub fn for_each_trailing_comment_range<R, F>(text: &str, pos: usize, mut cb: F) -> Option<R>
where
    F: FnMut(usize, usize, ScannedCommentKind, bool) -> Option<R>,
{
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = pos.min(len);

    while i < len {
        let b = bytes[i];
        match b {
            b' ' | b'\t' | 0x0b | 0x0c => {
                i += 1;
            }
            b'\r' | b'\n' => {
                break;
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                let comment_start = i;
                i += 2;
                while i < len {
                    let (ch, size) = decode_rune(&bytes[i..]);
                    if is_line_break(ch) {
                        break;
                    }
                    i += size;
                }
                let has_trailing_new_line = i < len;
                if let Some(res) = cb(
                    comment_start,
                    i,
                    ScannedCommentKind::SingleLine,
                    has_trailing_new_line,
                ) {
                    return Some(res);
                }
                break;
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                let comment_start = i;
                i += 2;
                let mut has_line_break_inside = false;
                while i < len {
                    let b_cur = bytes[i];
                    if b_cur == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    if b_cur == b'\n' || b_cur == b'\r' {
                        has_line_break_inside = true;
                        i += 1;
                    } else if b_cur < 0x80 {
                        i += 1;
                    } else {
                        let (ch, size) = decode_rune(&bytes[i..]);
                        if is_line_break(ch) {
                            has_line_break_inside = true;
                        }
                        i += size;
                    }
                }
                let comment_end = i;
                let has_trailing_new_line = has_line_break_inside
                    || has_following_new_line_after_horizontal_ws(bytes, i);
                if let Some(res) = cb(
                    comment_start,
                    comment_end,
                    ScannedCommentKind::MultiLine,
                    has_trailing_new_line,
                ) {
                    return Some(res);
                }
                if has_line_break_inside {
                    break;
                }
            }
            _ if b >= 0x80 => {
                let (ch, size) = decode_rune(&bytes[i..]);
                if is_white_space_single_line(ch) {
                    i += size;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }

    None
}

/// Scans leading comments starting at `pos` (typically `node.pos()`) in `text`, matching
/// `ts.forEachLeadingCommentRange`.
pub fn for_each_leading_comment_range<R, F>(text: &str, pos: usize, mut cb: F) -> Option<R>
where
    F: FnMut(usize, usize, ScannedCommentKind, bool) -> Option<R>,
{
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = pos.min(len);

    // Skip optional shebang at file start (`#!...`)
    if i == 0 && len >= 2 && bytes[0] == b'#' && bytes[1] == b'!' {
        i += 2;
        while i < len {
            let (ch, size) = decode_rune(&bytes[i..]);
            if is_line_break(ch) {
                break;
            }
            i += size;
        }
    }

    while i < len {
        let b = bytes[i];
        match b {
            b' ' | b'\t' | 0x0b | 0x0c | b'\r' | b'\n' => {
                i += 1;
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                let comment_start = i;
                i += 2;
                while i < len {
                    let (ch, size) = decode_rune(&bytes[i..]);
                    if is_line_break(ch) {
                        break;
                    }
                    i += size;
                }
                let comment_end = i;
                let has_trailing_new_line = i < len;
                if let Some(res) = cb(
                    comment_start,
                    comment_end,
                    ScannedCommentKind::SingleLine,
                    has_trailing_new_line,
                ) {
                    return Some(res);
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                let comment_start = i;
                i += 2;
                while i < len {
                    if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                let comment_end = i;
                let has_trailing_new_line = has_following_new_line_after_horizontal_ws(bytes, i);
                if let Some(res) = cb(
                    comment_start,
                    comment_end,
                    ScannedCommentKind::MultiLine,
                    has_trailing_new_line,
                ) {
                    return Some(res);
                }
            }
            _ if b >= 0x80 => {
                let (ch, size) = decode_rune(&bytes[i..]);
                if is_line_break(ch) || is_white_space_single_line(ch) {
                    i += size;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }

    None
}

fn has_following_new_line_after_horizontal_ws(bytes: &[u8], mut pos: usize) -> bool {
    let len = bytes.len();
    while pos < len {
        let b = bytes[pos];
        match b {
            b' ' | b'\t' | 0x0b | 0x0c => pos += 1,
            b'\r' | b'\n' => return true,
            _ if b >= 0x80 => {
                let (ch, size) = decode_rune(&bytes[pos..]);
                if is_line_break(ch) {
                    return true;
                } else if is_white_space_single_line(ch) {
                    pos += size;
                } else {
                    return false;
                }
            }
            _ => return false,
        }
    }
    false
}

fn multiline_comment_inner(text: &str, start: usize, end: usize) -> Option<&str> {
    if end >= start + 4 && text.as_bytes().get(end - 2..end) == Some(b"*/") {
        Some(&text[start + 2..end - 2])
    } else {
        None
    }
}

/// Reads the trailing comments of `node` and returns the first `/*start,end*/` comment as an
/// [`AbsoluteSourceSpan`].
///
/// Mirrors `readSpanComment` in `@angular/compiler-cli/src/ngtsc/typecheck/src/comments.ts`.
pub fn read_span_comment(
    node: P<Node>,
    source_file: Option<P<SourceFile>>,
) -> Option<AbsoluteSourceSpan> {
    let sf = source_file.or_else(|| get_source_file_of_node(node))?;
    let end = node.end().source_offset()? as usize;
    let text = sf.text();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = end.min(len);

    // Fast path for generated TCB span comments (`/*123,456*/`): >90% of TCB AST nodes have no
    // trailing comment at `end`, and 99.9% of TCB span comments are the very first `/*digits,digits*/`.
    while i < len && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i >= len || bytes[i] != b'/' {
        if i >= len || bytes[i] < 0x80 {
            return None;
        }
    } else if i + 6 < len && bytes[i + 1] == b'*' && bytes[i + 2].is_ascii_digit() {
        let mut p = i + 2;
        let mut start_val = 0usize;
        while p < len && bytes[p].is_ascii_digit() {
            start_val = start_val
                .saturating_mul(10)
                .saturating_add((bytes[p] - b'0') as usize);
            p += 1;
        }
        if p < len && bytes[p] == b',' && p + 1 < len && bytes[p + 1].is_ascii_digit() {
            p += 1;
            let mut end_val = 0usize;
            while p < len && bytes[p].is_ascii_digit() {
                end_val = end_val
                    .saturating_mul(10)
                    .saturating_add((bytes[p] - b'0') as usize);
                p += 1;
            }
            if p + 1 < len && bytes[p] == b'*' && bytes[p + 1] == b'/' {
                return Some(AbsoluteSourceSpan::new(start_val, end_val));
            }
        }
    }

    for_each_trailing_comment_range(text, end, |c_start, c_end, kind, _| {
        if kind != ScannedCommentKind::MultiLine {
            return None;
        }
        let body = multiline_comment_inner(text, c_start, c_end)?;
        parse_span_comment(body)
    })
}

/// Returns `true` if `node` carries a trailing `/*D:ignore*/` or `/*ignore*/` comment marker
/// instructing diagnostics translation to suppress errors on `node`.
///
/// Mirrors `hasIgnoreForDiagnosticsMarker` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/comments.ts`.
pub fn has_ignore_for_diagnostics_marker(node: P<Node>, source_file: P<SourceFile>) -> bool {
    let Some(end) = node.end().source_offset() else {
        return false;
    };
    let text = source_file.text();
    for_each_trailing_comment_range(text, end as usize, |c_start, c_end, kind, _| {
        if kind != ScannedCommentKind::MultiLine {
            return None;
        }
        let body = multiline_comment_inner(text, c_start, c_end)?.trim();
        if is_ignore_for_diagnostics_comment(body) || body == "ignore" {
            Some(true)
        } else {
            None
        }
    })
    .unwrap_or(false)
}

/// Returns `true` if `node` carries a trailing `/*T:<identifier>*/` or `/*T:<identifier>:<id>*/`
/// comment.
pub fn has_expression_identifier(
    source_file: P<SourceFile>,
    node: P<Node>,
    identifier: ExpressionIdentifier,
) -> bool {
    let Some(end) = node.end().source_offset() else {
        return false;
    };
    let text = source_file.text();
    for_each_trailing_comment_range(text, end as usize, |c_start, c_end, kind, _| {
        if kind != ScannedCommentKind::MultiLine {
            return None;
        }
        let body = multiline_comment_inner(text, c_start, c_end)?;
        if has_expression_identifier_comment(body, identifier) {
            Some(true)
        } else {
            None
        }
    })
    .unwrap_or(false)
}

/// Extracts the numeric directive index from a trailing `/*T:DIR:<id>*/` or `/*T:HOSTDIR:<id>*/`
/// comment on `node`.
pub fn read_directive_id_from_comment(source_file: P<SourceFile>, node: P<Node>) -> Option<usize> {
    let end = node.end().source_offset()? as usize;
    let text = source_file.text();
    let mut found = None;
    let _: Option<()> =
        for_each_trailing_comment_range(text, end, |c_start, c_end, kind, _| {
            if kind == ScannedCommentKind::MultiLine
                && let Some(body) = multiline_comment_inner(text, c_start, c_end)
                && let Some(id) = parse_directive_id_from_comment(body)
            {
                found = Some(id);
            }
            None
        });
    found
}

/// Criteria passed to [`find_first_matching_node`] and [`find_all_matching_nodes`].
pub struct FindOptions<F> {
    pub filter: F,
    pub with_expression_identifier: Option<ExpressionIdentifier>,
    pub with_span: Option<AbsoluteSourceSpan>,
}

impl<F> FindOptions<F>
where
    F: Fn(P<Node>) -> bool,
{
    pub fn new(filter: F) -> Self {
        Self {
            filter,
            with_expression_identifier: None,
            with_span: None,
        }
    }

    #[must_use]
    #[allow(clippy::needless_pass_by_value)]
    pub fn with_span(mut self, span: impl SpanInfo) -> Self {
        let (start, end) = span.span_offsets();
        self.with_span = Some(AbsoluteSourceSpan::new(start, end));
        self
    }

    #[must_use]
    pub fn with_expression_identifier(mut self, identifier: ExpressionIdentifier) -> Self {
        self.with_expression_identifier = Some(identifier);
        self
    }
}

fn node_matches_options<F>(node: P<Node>, sf: P<SourceFile>, opts: &FindOptions<F>) -> bool
where
    F: Fn(P<Node>) -> bool,
{
    if !(opts.filter)(node) {
        return false;
    }
    if let Some(expected_span) = opts.with_span {
        let Some(actual) = read_span_comment(node, Some(sf)) else {
            return false;
        };
        if actual != expected_span {
            return false;
        }
    }
    if let Some(ident) = opts.with_expression_identifier
        && !has_expression_identifier(sf, node, ident)
    {
        return false;
    }
    true
}

/// Finds the first descendant of `tcb` matching `opts` in depth-first pre-order.
///
/// Mirrors `findFirstMatchingNode` in `@angular/compiler-cli/src/ngtsc/typecheck/src/comments.ts`.
pub fn find_first_matching_node<F>(tcb: P<Node>, opts: &FindOptions<F>) -> Option<P<Node>>
where
    F: Fn(P<Node>) -> bool,
{
    let sf = get_source_file_of_node(tcb)?;
    let mut found = None;
    tcb.for_each_child(&mut |child| {
        if let Some(hit) = find_first_recursive(child, sf, opts) {
            found = Some(hit);
            true
        } else {
            false
        }
    });
    found
}

fn find_first_recursive<F>(
    node: P<Node>,
    sf: P<SourceFile>,
    opts: &FindOptions<F>,
) -> Option<P<Node>>
where
    F: Fn(P<Node>) -> bool,
{
    if node_matches_options(node, sf, opts) {
        return Some(node);
    }
    let mut found = None;
    node.for_each_child(&mut |child| {
        if let Some(hit) = find_first_recursive(child, sf, opts) {
            found = Some(hit);
            true
        } else {
            false
        }
    });
    found
}

/// Finds all nodes in `tcb` (including `tcb` itself and its descendants) matching `opts`.
///
/// Mirrors `findAllMatchingNodes` in `@angular/compiler-cli/src/ngtsc/typecheck/src/comments.ts`.
pub fn find_all_matching_nodes<F>(tcb: P<Node>, opts: &FindOptions<F>) -> Vec<P<Node>>
where
    F: Fn(P<Node>) -> bool,
{
    let Some(sf) = get_source_file_of_node(tcb) else {
        return Vec::new();
    };
    let mut results = Vec::new();
    collect_matching_nodes(tcb, sf, opts, &mut results);
    results
}

fn collect_matching_nodes<F>(
    node: P<Node>,
    sf: P<SourceFile>,
    opts: &FindOptions<F>,
    results: &mut Vec<P<Node>>,
) where
    F: Fn(P<Node>) -> bool,
{
    if !(opts.filter)(node) {
        node.for_each_child(&mut |child| {
            collect_matching_nodes(child, sf, opts, results);
            false
        });
        return;
    }

    if let Some(expected_span) = opts.with_span {
        let span_matches = read_span_comment(node, Some(sf)) == Some(expected_span);
        if !span_matches {
            node.for_each_child(&mut |child| {
                collect_matching_nodes(child, sf, opts, results);
                false
            });
            return;
        }
    }

    if let Some(ident) = opts.with_expression_identifier
        && !has_expression_identifier(sf, node, ident)
    {
        return;
    }

    results.push(node);
}
