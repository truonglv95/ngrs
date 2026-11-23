//! Port of `@angular/compiler/src/chars.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/chars.ts`

#![allow(non_upper_case_globals)]

pub const EOF: u32 = 0;
pub const BSPACE: u32 = 8;
pub const TAB: u32 = 9;
pub const LF: u32 = 10;
pub const VTAB: u32 = 11;
pub const FF: u32 = 12;
pub const CR: u32 = 13;
pub const SPACE: u32 = 32;
pub const BANG: u32 = 33;
pub const DQ: u32 = 34;
pub const HASH: u32 = 35;
/// `$` (`$$` in Angular TS source)
pub const DOLLAR: u32 = 36;
pub const PERCENT: u32 = 37;
pub const AMPERSAND: u32 = 38;
pub const SQ: u32 = 39;
pub const LPAREN: u32 = 40;
pub const RPAREN: u32 = 41;
pub const STAR: u32 = 42;
pub const PLUS: u32 = 43;
pub const COMMA: u32 = 44;
pub const MINUS: u32 = 45;
pub const PERIOD: u32 = 46;
pub const SLASH: u32 = 47;
pub const COLON: u32 = 58;
pub const SEMICOLON: u32 = 59;
pub const LT: u32 = 60;
pub const EQ: u32 = 61;
pub const GT: u32 = 62;
pub const QUESTION: u32 = 63;

/// `'0'` (`$0` in Angular TS source)
pub const CHAR_0: u32 = 48;
/// `'7'` (`$7` in Angular TS source)
pub const CHAR_7: u32 = 55;
/// `'9'` (`$9` in Angular TS source)
pub const CHAR_9: u32 = 57;

pub const A: u32 = 65;
pub const E: u32 = 69;
pub const F: u32 = 70;
pub const X: u32 = 88;
pub const Z: u32 = 90;

pub const LBRACKET: u32 = 91;
pub const BACKSLASH: u32 = 92;
pub const RBRACKET: u32 = 93;
pub const CARET: u32 = 94;
/// `'_'` (`$_` in Angular TS source)
pub const UNDERSCORE: u32 = 95;

pub const a: u32 = 97;
pub const b: u32 = 98;
pub const e: u32 = 101;
pub const f: u32 = 102;
pub const n: u32 = 110;
pub const r: u32 = 114;
pub const t: u32 = 116;
pub const u: u32 = 117;
pub const v: u32 = 118;
pub const x: u32 = 120;
pub const z: u32 = 122;

pub const LBRACE: u32 = 123;
pub const BAR: u32 = 124;
pub const RBRACE: u32 = 125;
pub const NBSP: u32 = 160;

pub const PIPE: u32 = 124;
pub const TILDA: u32 = 126;
pub const AT: u32 = 64;

pub const BT: u32 = 96;

pub const fn is_whitespace(code: u32) -> bool {
    (code >= TAB && code <= SPACE) || code == NBSP
}

pub const fn is_digit(code: u32) -> bool {
    CHAR_0 <= code && code <= CHAR_9
}

pub const fn is_ascii_letter(code: u32) -> bool {
    (code >= a && code <= z) || (code >= A && code <= Z)
}

pub const fn is_ascii_hex_digit(code: u32) -> bool {
    (code >= a && code <= f) || (code >= A && code <= F) || is_digit(code)
}

pub const fn is_new_line(code: u32) -> bool {
    code == LF || code == CR
}

pub const fn is_octal_digit(code: u32) -> bool {
    CHAR_0 <= code && code <= CHAR_7
}

pub const fn is_quote(code: u32) -> bool {
    code == SQ || code == DQ || code == BT
}
