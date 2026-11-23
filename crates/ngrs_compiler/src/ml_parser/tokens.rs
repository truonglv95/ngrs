//! Port of `@angular/compiler/src/ml_parser/tokens.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/tokens.ts`

use std::fmt;

use crate::util::ParseSourceSpan;

/// Token types produced by the HTML/template lexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenType {
    TagOpenStart,
    TagOpenEnd,
    TagOpenEndVoid,
    TagClose,
    IncompleteTagOpen,
    Text,
    EscapableRawText,
    RawText,
    Interpolation,
    EncodedEntity,
    CommentStart,
    CommentEnd,
    InElementComment,
    CdataStart,
    CdataEnd,
    AttrName,
    AttrQuote,
    AttrValueText,
    AttrValueInterpolation,
    DocType,
    ExpansionFormStart,
    ExpansionCaseValue,
    ExpansionCaseExpStart,
    ExpansionCaseExpEnd,
    ExpansionFormEnd,
    BlockOpenStart,
    BlockOpenEnd,
    BlockClose,
    BlockParameter,
    IncompleteBlockOpen,
    LetStart,
    LetValue,
    LetEnd,
    IncompleteLet,
    ProcessingInstruction,
    Eof,
}

impl fmt::Display for TokenType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TagOpenStart => write!(f, "TAG_OPEN_START"),
            Self::TagOpenEnd => write!(f, "TAG_OPEN_END"),
            Self::TagOpenEndVoid => write!(f, "TAG_OPEN_END_VOID"),
            Self::TagClose => write!(f, "TAG_CLOSE"),
            Self::IncompleteTagOpen => write!(f, "INCOMPLETE_TAG_OPEN"),
            Self::Text => write!(f, "TEXT"),
            Self::EscapableRawText => write!(f, "ESCAPABLE_RAW_TEXT"),
            Self::RawText => write!(f, "RAW_TEXT"),
            Self::Interpolation => write!(f, "INTERPOLATION"),
            Self::EncodedEntity => write!(f, "ENCODED_ENTITY"),
            Self::CommentStart => write!(f, "COMMENT_START"),
            Self::CommentEnd => write!(f, "COMMENT_END"),
            Self::InElementComment => write!(f, "IN_ELEMENT_COMMENT"),
            Self::CdataStart => write!(f, "CDATA_START"),
            Self::CdataEnd => write!(f, "CDATA_END"),
            Self::AttrName => write!(f, "ATTR_NAME"),
            Self::AttrQuote => write!(f, "ATTR_QUOTE"),
            Self::AttrValueText => write!(f, "ATTR_VALUE_TEXT"),
            Self::AttrValueInterpolation => write!(f, "ATTR_VALUE_INTERPOLATION"),
            Self::DocType => write!(f, "DOC_TYPE"),
            Self::ExpansionFormStart => write!(f, "EXPANSION_FORM_START"),
            Self::ExpansionCaseValue => write!(f, "EXPANSION_CASE_VALUE"),
            Self::ExpansionCaseExpStart => write!(f, "EXPANSION_CASE_EXP_START"),
            Self::ExpansionCaseExpEnd => write!(f, "EXPANSION_CASE_EXP_END"),
            Self::ExpansionFormEnd => write!(f, "EXPANSION_FORM_END"),
            Self::BlockOpenStart => write!(f, "BLOCK_OPEN_START"),
            Self::BlockOpenEnd => write!(f, "BLOCK_OPEN_END"),
            Self::BlockClose => write!(f, "BLOCK_CLOSE"),
            Self::BlockParameter => write!(f, "BLOCK_PARAMETER"),
            Self::IncompleteBlockOpen => write!(f, "INCOMPLETE_BLOCK_OPEN"),
            Self::LetStart => write!(f, "LET_START"),
            Self::LetValue => write!(f, "LET_VALUE"),
            Self::LetEnd => write!(f, "LET_END"),
            Self::IncompleteLet => write!(f, "INCOMPLETE_LET"),
            Self::ProcessingInstruction => write!(f, "PROCESSING_INSTRUCTION"),
            Self::Eof => write!(f, "EOF"),
        }
    }
}

/// A single token produced by the lexer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub token_type: TokenType,
    pub parts: Vec<String>,
    pub source_span: ParseSourceSpan,
}

impl Token {
    /// Creates a new [`Token`].
    pub fn new(token_type: TokenType, parts: Vec<String>, source_span: ParseSourceSpan) -> Self {
        Self {
            token_type,
            parts,
            source_span,
        }
    }
}

/// A token that is part of interpolated text: Text, Interpolation, or `EncodedEntity`.
pub type InterpolatedTextToken = Token;

/// A token that is part of an interpolated attribute value.
pub type InterpolatedAttributeToken = Token;
