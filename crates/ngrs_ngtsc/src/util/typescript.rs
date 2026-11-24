//! TypeScript AST inspection and position utilities built directly on `tsrs_ast`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/util/src/typescript.ts`.

use tsrs_ast::{
    Kind, ModifierFlags, Node, SourceFile, Symbol, get_source_file_of_node, has_syntactic_modifier,
    is_binary_expression, is_class_declaration, is_enum_declaration, is_function_declaration,
    is_identifier, is_interface_declaration, is_type_alias_declaration, is_variable_declaration,
    is_variable_declaration_list,
};
use tsrs_core::stringutil::{decode_rune, is_line_break, is_white_space_single_line};
use tsrs_core::tspath::resolve_path;
use tsrs_core::{CompilerOptions, P, position_to_line_and_byte_offset, utf16_len};

use crate::file_system::{
    AbsoluteFsPath, NgtscCompilerHost, get_file_system, is_file_system_configured,
};

/// Returns `true` if `symbol` has a value declaration and at least one declaration.
#[inline]
pub fn is_symbol_with_value_declaration(symbol: Option<P<Symbol>>) -> bool {
    symbol.is_some_and(|s| s.value_declaration().is_some() && !s.declarations().is_empty())
}

/// Returns `true` if `file_path` ends with `.d.ts` (case-insensitive), matching `/\.d\.ts$/i`.
#[inline]
pub fn is_dts_path(file_path: &str) -> bool {
    let bytes = file_path.as_bytes();
    bytes.len() >= 5 && bytes[bytes.len() - 5..].eq_ignore_ascii_case(b".d.ts")
}

/// Returns `true` if `file_path` ends with `.ts` or `.tsx` (case-insensitive), excluding `.d.ts`.
#[inline]
pub fn is_non_declaration_ts_path(file_path: &str) -> bool {
    let bytes = file_path.as_bytes();
    let is_ts_or_tsx = (bytes.len() >= 3 && bytes[bytes.len() - 3..].eq_ignore_ascii_case(b".ts"))
        || (bytes.len() >= 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".tsx"));
    is_ts_or_tsx && !is_dts_path(file_path)
}

/// Returns `true` if `node` belongs to a `.d.ts` declaration [`SourceFile`].
#[inline]
pub fn is_from_dts_file(node: P<Node>) -> bool {
    get_source_file_of_node(node).is_some_and(|sf| sf.is_declaration_file())
}

/// Returns the containing [`SourceFile`] of `node`, if attached.
#[inline]
pub fn get_source_file(node: P<Node>) -> Option<P<SourceFile>> {
    get_source_file_of_node(node)
}

/// Returns the [`Kind::Identifier`] name node of `decl`, if it has one.
#[inline]
pub fn identifier_of_node(decl: P<Node>) -> Option<P<Node>> {
    decl.name().filter(|&name| is_identifier(name))
}

/// Returns a human-readable name for `node` in error messages: its identifier text if named,
/// or `"<Kind>@<line>:<character>"` otherwise.
///
/// Mirrors `nodeNameForError` in `@angular/compiler-cli/src/ngtsc/util/src/typescript.ts`.
pub fn node_name_for_error(node: P<Node>) -> String {
    if let Some(ident) = identifier_of_node(node) {
        return ident.text().to_owned();
    }

    let kind = node.kind_string();
    if let Some(sf) = get_source_file_of_node(node) {
        let start = node_start(node, Some(sf)).unwrap_or(0);
        let (line, character) = line_and_character_of_position(&sf, start);
        format!("{kind}@{line}:{character}")
    } else {
        format!("{kind}@0:0")
    }
}

/// Returns debug location info `[<fileName>: <Kind> @ <line>:<character>]` for `node`.
pub fn node_debug_info(node: P<Node>) -> String {
    let kind = node.kind_string();
    if let Some(sf) = get_source_file_of_node(node) {
        let pos = node.pos().source_offset().unwrap_or(0);
        let (line, character) = line_and_character_of_position(&sf, pos);
        format!("[{}: {kind} @ {line}:{character}]", sf.file_name())
    } else {
        format!("[<synthetic>: {kind} @ 0:0]")
    }
}

/// Returns `true` if `node` is a value or type declaration recognized by `ngtsc` (`class`,
/// `function`, `var`/`let`/`const`, `enum`, `type`, or `interface`).
#[inline]
pub fn is_declaration(node: P<Node>) -> bool {
    is_value_declaration(node) || is_type_declaration(node)
}

/// Returns `true` if `node` is a `ClassDeclaration`, `FunctionDeclaration`, or
/// `VariableDeclaration`.
#[inline]
pub fn is_value_declaration(node: P<Node>) -> bool {
    is_class_declaration(node) || is_function_declaration(node) || is_variable_declaration(node)
}

/// Returns `true` if `node` is an `EnumDeclaration`, `TypeAliasDeclaration`, or
/// `InterfaceDeclaration`.
#[inline]
pub fn is_type_declaration(node: P<Node>) -> bool {
    is_enum_declaration(node) || is_type_alias_declaration(node) || is_interface_declaration(node)
}

/// Returns `true` if `node` has an identifier name (`node.name` is `Kind::Identifier`).
#[inline]
pub fn is_named_declaration(node: P<Node>) -> bool {
    identifier_of_node(node).is_some()
}

/// Returns `true` if `node` is a `ClassDeclaration` with an identifier name.
#[inline]
pub fn is_named_class_declaration(node: P<Node>) -> bool {
    is_class_declaration(node) && identifier_of_node(node).is_some()
}

/// Returns `true` if `node` (or its enclosing `VariableStatement` when `node` is a
/// `VariableDeclaration`) carries the syntactic `export` modifier.
pub fn has_export_modifier(node: P<Node>) -> bool {
    let top_level = if is_variable_declaration(node)
        && let Some(parent) = node.parent()
        && is_variable_declaration_list(parent)
        && let Some(grand_parent) = parent.parent()
    {
        grand_parent
    } else {
        node
    };
    has_syntactic_modifier(top_level, ModifierFlags::Export)
}

/// Alias of [`has_export_modifier`] matching Angular's `isExported`.
#[inline]
pub fn is_exported(node: P<Node>) -> bool {
    has_export_modifier(node)
}

/// Returns `true` if `node` is a binary assignment expression (`lhs = rhs`).
#[inline]
pub fn is_assignment(node: P<Node>) -> bool {
    is_binary_expression(node) && node.as_binary_expression().operator_token.kind() == Kind::EqualsToken
}

/// Minimal host surface consumed by [`get_root_dirs`], mirroring
/// `Pick<ts.CompilerHost, 'getCurrentDirectory' | 'getCanonicalFileName'>`.
pub trait RootDirsHost {
    fn get_current_directory(&self) -> String;
    fn get_canonical_file_name(&self, file_name: &str) -> String;
}

impl<H: RootDirsHost + ?Sized> RootDirsHost for &H {
    fn get_current_directory(&self) -> String {
        (**self).get_current_directory()
    }

    fn get_canonical_file_name(&self, file_name: &str) -> String {
        (**self).get_canonical_file_name(file_name)
    }
}

impl RootDirsHost for NgtscCompilerHost {
    fn get_current_directory(&self) -> String {
        Self::get_current_directory(self)
    }

    fn get_canonical_file_name(&self, file_name: &str) -> String {
        Self::get_canonical_file_name(self, file_name)
    }
}

/// Resolves the project root directories from `options` (`rootDirs`, `rootDir`, or `cwd`).
///
/// Mirrors `getRootDirs` in `@angular/compiler-cli/src/ngtsc/util/src/typescript.ts`.
pub fn get_root_dirs<H: RootDirsHost + ?Sized>(
    host: &H,
    options: &CompilerOptions,
) -> Vec<AbsoluteFsPath> {
    let cwd = host.get_current_directory();
    let raw_dirs: Vec<&str> = if let Some(root_dirs) = &options.root_dirs {
        root_dirs.iter().map(String::as_str).collect()
    } else if !options.root_dir.is_empty() {
        vec![options.root_dir.as_str()]
    } else {
        vec![cwd.as_str()]
    };

    if is_file_system_configured() {
        let fs = get_file_system();
        raw_dirs
            .into_iter()
            .map(|root_dir| {
                let canonical = host.get_canonical_file_name(root_dir);
                fs.resolve(&[&cwd, &canonical])
            })
            .collect()
    } else {
        raw_dirs
            .into_iter()
            .map(|root_dir| {
                let canonical = host.get_canonical_file_name(root_dir);
                AbsoluteFsPath::new_unchecked(resolve_path(&cwd, &[&canonical]))
            })
            .collect()
    }
}

/// Finds the deepest AST node in `sf` whose span contains `pos` (0-based byte offset).
pub fn get_token_at_position(sf: P<SourceFile>, pos: u32) -> P<Node> {
    let mut current = sf.as_node();
    loop {
        let mut next_child = None;
        current.for_each_child(&mut |child| {
            let Some(child_pos) = child.pos().source_offset() else {
                return false;
            };
            let Some(child_end) = child.end().source_offset() else {
                return false;
            };
            if pos >= child_pos && (pos < child_end || (pos == child_end && child.kind() == Kind::EndOfFile)) {
                next_child = Some(child);
                return true;
            }
            false
        });
        match next_child {
            Some(child) => current = child,
            None => return current,
        }
    }
}

/// Computes the 0-based `(line, utf16_character)` of byte offset `pos` in `sf`, matching
/// `ts.getLineAndCharacterOfPosition`.
pub fn line_and_character_of_position(sf: &SourceFile, pos: u32) -> (usize, u32) {
    let text = sf.text();
    let clamped_pos = pos.min(text.len() as u32);
    let line_starts = sf.ecma_line_map();
    let (line, _) = position_to_line_and_byte_offset(clamped_pos, line_starts);
    let line_start = line_starts[line] as usize;
    let end_idx = clamp_char_boundary(text, clamped_pos as usize);
    let start_idx = clamp_char_boundary(text, line_start).min(end_idx);
    let character = utf16_len(&text[start_idx..end_idx]);
    (line, character)
}

/// Computes `node.getStart()` (byte offset after leading trivia) if `node` has a non-synthetic position.
pub fn node_start(node: P<Node>, sf: Option<P<SourceFile>>) -> Option<u32> {
    let pos = node.pos().source_offset()?;
    let end = node.end().source_offset()?;
    let sf = sf.or_else(|| get_source_file_of_node(node));
    match sf {
        Some(file) => Some(skip_trivia(file.text(), pos).min(end)),
        None => Some(pos),
    }
}

/// Computes `(start, width)` of `node` (skipping leading trivia, matching `node.getStart()` and
/// `node.getWidth()`).
pub fn node_start_and_width(node: P<Node>, sf: Option<P<SourceFile>>) -> Option<(u32, u32)> {
    let end = node.end().source_offset()?;
    let start = node_start(node, sf)?;
    Some((start, end.saturating_sub(start)))
}

/// Skips TypeScript/ECMAScript leading trivia (whitespace, line breaks, `//` and `/* */` comments,
/// and `#!` shebang at offset 0) starting at `pos`.
pub fn skip_trivia(text: &str, mut pos: u32) -> u32 {
    let bytes = text.as_bytes();
    let len = bytes.len() as u32;

    while pos < len {
        let b = bytes[pos as usize];
        match b {
            b' ' | b'\t' | 0x0b | 0x0c | b'\r' | b'\n' => {
                pos += 1;
            }
            b'/' if pos + 1 < len => {
                let next = bytes[(pos + 1) as usize];
                if next == b'/' {
                    pos += 2;
                    while pos < len {
                        let (ch, size) = decode_rune(&bytes[pos as usize..]);
                        if is_line_break(ch) {
                            break;
                        }
                        pos += size as u32;
                    }
                } else if next == b'*' {
                    pos += 2;
                    while pos < len {
                        if bytes[pos as usize] == b'*'
                            && pos + 1 < len
                            && bytes[(pos + 1) as usize] == b'/'
                        {
                            pos += 2;
                            break;
                        }
                        let (_, size) = decode_rune(&bytes[pos as usize..]);
                        pos += size as u32;
                    }
                } else {
                    break;
                }
            }
            b'#' if pos == 0 && pos + 1 < len && bytes[1] == b'!' => {
                pos += 2;
                while pos < len {
                    let (ch, size) = decode_rune(&bytes[pos as usize..]);
                    if is_line_break(ch) {
                        break;
                    }
                    pos += size as u32;
                }
            }
            _ if b >= 0x80 => {
                let (ch, size) = decode_rune(&bytes[pos as usize..]);
                if is_line_break(ch) || is_white_space_single_line(ch) {
                    pos += size as u32;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }

    pos
}

fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}
