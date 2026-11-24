//! Angular compiler diagnostics, chains, fatal errors, and conversion helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/diagnostics/src/error.ts`.

use std::fmt;
use std::sync::Arc;

use ngrs_compiler::util::{
    ParseError, ParseErrorLevel, ParseLocation, ParseSourceFile, ParseSourceSpan,
};
use tsrs_ast::{
    Diagnostic, DiagnosticExt, Node, SourceFile, get_source_file_of_node, new_ad_hoc_message,
    new_diagnostic, new_external_diagnostic,
};
use tsrs_core::{P, TextRange, compute_ecma_line_starts, position_to_line_and_byte_offset};
use tsrs_diagnostics::Category;

use super::error_code::{ErrorCode, ng_error_code};
use crate::util::typescript::{node_start_and_width, skip_trivia};

/// Severity category of an [`NgDiagnostic`], mirroring `ts.DiagnosticCategory` /
/// [`tsrs_diagnostics::Category`].
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum NgDiagnosticCategory {
    Warning = 0,
    #[default]
    Error = 1,
    Suggestion = 2,
    Message = 3,
}

impl NgDiagnosticCategory {
    /// Lowercase label matching TypeScript's category name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Suggestion => "suggestion",
            Self::Message => "message",
        }
    }
}

impl fmt::Display for NgDiagnosticCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<Category> for NgDiagnosticCategory {
    fn from(category: Category) -> Self {
        match category {
            Category::Warning => Self::Warning,
            Category::Error => Self::Error,
            Category::Suggestion => Self::Suggestion,
            Category::Message => Self::Message,
        }
    }
}

impl From<NgDiagnosticCategory> for Category {
    fn from(category: NgDiagnosticCategory) -> Self {
        match category {
            NgDiagnosticCategory::Warning => Self::Warning,
            NgDiagnosticCategory::Error => Self::Error,
            NgDiagnosticCategory::Suggestion => Self::Suggestion,
            NgDiagnosticCategory::Message => Self::Message,
        }
    }
}

impl From<ParseErrorLevel> for NgDiagnosticCategory {
    fn from(level: ParseErrorLevel) -> Self {
        match level {
            ParseErrorLevel::Warning => Self::Warning,
            ParseErrorLevel::Error => Self::Error,
        }
    }
}

impl From<NgDiagnosticCategory> for ParseErrorLevel {
    fn from(category: NgDiagnosticCategory) -> Self {
        match category {
            NgDiagnosticCategory::Warning => Self::Warning,
            NgDiagnosticCategory::Error
            | NgDiagnosticCategory::Suggestion
            | NgDiagnosticCategory::Message => Self::Error,
        }
    }
}

/// Chained diagnostic message node mirroring `ts.DiagnosticMessageChain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NgDiagnosticMessageChain {
    pub message_text: String,
    pub category: NgDiagnosticCategory,
    pub code: i32,
    pub next: Vec<NgDiagnosticMessageChain>,
}

impl NgDiagnosticMessageChain {
    /// Creates a new [`NgDiagnosticMessageChain`] entry.
    pub fn new(
        message_text: impl Into<String>,
        category: NgDiagnosticCategory,
        code: i32,
        next: Vec<NgDiagnosticMessageChain>,
    ) -> Self {
        Self {
            message_text: message_text.into(),
            category,
            code,
            next,
        }
    }

    /// Flattens this message chain into a single string separated by `new_line`, matching
    /// `ts.flattenDiagnosticMessageText`.
    pub fn flatten(&self, new_line: &str) -> String {
        let mut out = String::new();
        flatten_chain_into(self, new_line, 0, &mut out);
        out
    }

    fn to_ts_diagnostic(&self) -> P<Diagnostic> {
        let diag = create_raw_ts_diagnostic(
            None,
            TextRange::synthetic(),
            "",
            self.category.into(),
            self.code,
            &self.message_text,
        );
        if self.next.is_empty() {
            diag
        } else {
            let children: Vec<P<Diagnostic>> =
                self.next.iter().map(Self::to_ts_diagnostic).collect();
            diag.set_message_chain(&children)
        }
    }

    fn from_ts_diagnostic(diag: P<Diagnostic>) -> Self {
        let next = diag
            .message_chain()
            .iter()
            .copied()
            .map(Self::from_ts_diagnostic)
            .collect();
        Self {
            message_text: localize_safe(diag),
            category: diag.category().into(),
            code: diag.code(),
            next,
        }
    }
}

fn flatten_chain_into(
    chain: &NgDiagnosticMessageChain,
    new_line: &str,
    indent: usize,
    out: &mut String,
) {
    if indent > 0 {
        out.push_str(new_line);
        for _ in 0..indent {
            out.push_str("  ");
        }
    }
    out.push_str(&chain.message_text);
    for child in &chain.next {
        flatten_chain_into(child, new_line, indent + 1, out);
    }
}

/// Diagnostic message text, either flat (`String`) or chained ([`NgDiagnosticMessageChain`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NgDiagnosticMessageText {
    Flat(String),
    Chain(NgDiagnosticMessageChain),
}

impl NgDiagnosticMessageText {
    /// Returns the head message text without nested chain children.
    pub fn head_text(&self) -> &str {
        match self {
            Self::Flat(text) => text,
            Self::Chain(chain) => &chain.message_text,
        }
    }

    /// Flattens the message text (matching `ts.flattenDiagnosticMessageText`).
    pub fn flatten(&self, new_line: &str) -> String {
        match self {
            Self::Flat(text) => text.clone(),
            Self::Chain(chain) => chain.flatten(new_line),
        }
    }
}

impl fmt::Display for NgDiagnosticMessageText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.flatten("\n"))
    }
}

impl From<String> for NgDiagnosticMessageText {
    fn from(value: String) -> Self {
        Self::Flat(value)
    }
}

impl From<&str> for NgDiagnosticMessageText {
    fn from(value: &str) -> Self {
        Self::Flat(value.to_owned())
    }
}

impl From<NgDiagnosticMessageChain> for NgDiagnosticMessageText {
    fn from(value: NgDiagnosticMessageChain) -> Self {
        Self::Chain(value)
    }
}

/// Secondary location and message attached to an [`NgDiagnostic`], mirroring
/// `ts.DiagnosticRelatedInformation`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NgRelatedInformation {
    pub category: NgDiagnosticCategory,
    pub code: i32,
    pub file: Option<P<SourceFile>>,
    pub file_name: Option<String>,
    pub start: u32,
    pub length: u32,
    pub message_text: String,
}

impl NgRelatedInformation {
    /// Converts this related information entry into a `tsrs_ast::Diagnostic`.
    pub fn to_ts_diagnostic(&self) -> P<Diagnostic> {
        let loc = TextRange::new(self.start, self.start.saturating_add(self.length));
        create_raw_ts_diagnostic(
            self.file,
            loc,
            "",
            self.category.into(),
            self.code,
            &self.message_text,
        )
    }

    /// Constructs an [`NgRelatedInformation`] from a `tsrs_ast::Diagnostic`.
    pub fn from_ts_diagnostic(diag: P<Diagnostic>) -> Self {
        let file = diag.file();
        Self {
            category: diag.category().into(),
            code: diag.code(),
            file,
            file_name: file.map(|sf| sf.file_name().to_owned()),
            start: diag.pos().unwrap_or(0),
            length: diag.len().unwrap_or(0),
            message_text: localize_safe(diag),
        }
    }
}

/// Angular compiler diagnostic built on `tsrs_ast` and `tsrs_diagnostics`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NgDiagnostic {
    pub category: NgDiagnosticCategory,
    pub code: i32,
    pub file: Option<P<SourceFile>>,
    pub file_name: Option<String>,
    pub start: Option<u32>,
    pub length: Option<u32>,
    pub message_text: NgDiagnosticMessageText,
    pub related_information: Vec<NgRelatedInformation>,
    pub source: &'static str,
    pub reports_unnecessary: bool,
    pub reports_deprecated: bool,
}

impl NgDiagnostic {
    /// Flattens the diagnostic message text using `"\n"`.
    pub fn flatten_message(&self) -> String {
        self.message_text.flatten("\n")
    }

    /// Converts this [`NgDiagnostic`] into a `tsrs_ast` [`P<Diagnostic>`].
    pub fn to_ts_diagnostic(&self) -> P<Diagnostic> {
        let loc = match (self.start, self.length) {
            (Some(start), Some(len)) => TextRange::new(start, start.saturating_add(len)),
            (Some(start), None) => TextRange::new(start, start),
            _ => TextRange::synthetic(),
        };

        let diag = match &self.message_text {
            NgDiagnosticMessageText::Flat(text) => create_raw_ts_diagnostic(
                self.file,
                loc,
                self.source,
                self.category.into(),
                self.code,
                text,
            ),
            NgDiagnosticMessageText::Chain(chain) => {
                let base = create_raw_ts_diagnostic(
                    self.file,
                    loc,
                    self.source,
                    self.category.into(),
                    self.code,
                    &chain.message_text,
                );
                if chain.next.is_empty() {
                    base
                } else {
                    let children: Vec<P<Diagnostic>> = chain
                        .next
                        .iter()
                        .map(NgDiagnosticMessageChain::to_ts_diagnostic)
                        .collect();
                    base.set_message_chain(&children)
                }
            }
        };

        if self.related_information.is_empty() {
            diag
        } else {
            let related: Vec<P<Diagnostic>> = self
                .related_information
                .iter()
                .map(NgRelatedInformation::to_ts_diagnostic)
                .collect();
            diag.set_related_info(&related)
        }
    }

    /// Constructs an [`NgDiagnostic`] from a `tsrs_ast` [`P<Diagnostic>`].
    pub fn from_ts_diagnostic(diag: P<Diagnostic>) -> Self {
        let file = diag.file();
        let head = localize_safe(diag);
        let message_text = if diag.message_chain().is_empty() {
            NgDiagnosticMessageText::Flat(head)
        } else {
            let next = diag
                .message_chain()
                .iter()
                .copied()
                .map(NgDiagnosticMessageChain::from_ts_diagnostic)
                .collect();
            NgDiagnosticMessageText::Chain(NgDiagnosticMessageChain {
                message_text: head,
                category: diag.category().into(),
                code: diag.code(),
                next,
            })
        };
        let related_information = diag
            .related_information()
            .iter()
            .copied()
            .map(NgRelatedInformation::from_ts_diagnostic)
            .collect();

        Self {
            category: diag.category().into(),
            code: diag.code(),
            file,
            file_name: file.map(|sf| sf.file_name().to_owned()),
            start: diag.pos(),
            length: diag.len(),
            message_text,
            related_information,
            source: diag.source(),
            reports_unnecessary: diag.reports_unnecessary(),
            reports_deprecated: diag.reports_deprecated(),
        }
    }

    /// Converts an `ngrs_compiler` [`ParseError`] into an [`NgDiagnostic`] with a specific
    /// [`ErrorCode`] and optional [`SourceFile`].
    pub fn from_parse_error(
        error: &ParseError,
        code: ErrorCode,
        file: Option<P<SourceFile>>,
    ) -> Self {
        let start_offset = error.span.start.offset as u32;
        let end_offset = error.span.end.offset as u32;
        let mut length = end_offset.saturating_sub(start_offset);
        // Match Angular's `getTemplateDiagnostics`: bump zero-length template spans by 1 when
        // within file bounds so TypeScript displays the position properly.
        if length == 0 && (error.span.start.offset < error.span.start.file.content.len()) {
            length = 1;
        }

        let message_text = match &error.related_error {
            Some(related) => NgDiagnosticMessageText::Chain(make_diagnostic_chain(
                error.msg.clone(),
                Some(vec![make_diagnostic_chain(related.clone(), None)]),
            )),
            None => NgDiagnosticMessageText::Flat(error.msg.clone()),
        };

        let file_name = file
            .map(|sf| sf.file_name().to_owned())
            .or_else(|| Some(error.span.start.file.url.clone()));

        Self {
            category: error.level.into(),
            code: ng_error_code(code),
            file,
            file_name,
            start: Some(start_offset),
            length: Some(length),
            message_text,
            related_information: Vec::new(),
            source: "ngtsc",
            reports_unnecessary: false,
            reports_deprecated: false,
        }
    }

    /// Converts this [`NgDiagnostic`] into an `ngrs_compiler` [`ParseError`].
    pub fn to_parse_error(&self) -> ParseError {
        let (content, url) = match self.file {
            Some(sf) => (sf.text().to_owned(), sf.file_name().to_owned()),
            None => (
                String::new(),
                self.file_name.clone().unwrap_or_default(),
            ),
        };
        let start_offset = self.start.unwrap_or(0);
        let end_offset = start_offset.saturating_add(self.length.unwrap_or(0));

        let (start_line, start_col, end_line, end_col) = if content.is_empty() {
            (0, start_offset as usize, 0, end_offset as usize)
        } else {
            let line_starts = match self.file {
                Some(sf) => sf.ecma_line_map().to_vec(),
                None => compute_ecma_line_starts(&content),
            };
            let clamped_start = start_offset.min(content.len() as u32);
            let clamped_end = end_offset.min(content.len() as u32);
            let (sl, sc) = position_to_line_and_byte_offset(clamped_start, &line_starts);
            let (el, ec) = position_to_line_and_byte_offset(clamped_end, &line_starts);
            (sl, sc as usize, el, ec as usize)
        };

        let parse_file = Arc::new(ParseSourceFile::new(content, url));
        let start_loc = ParseLocation::new(
            Arc::clone(&parse_file),
            start_offset as usize,
            start_line,
            start_col,
        );
        let end_loc = ParseLocation::new(parse_file, end_offset as usize, end_line, end_col);
        let span = ParseSourceSpan::new(start_loc, end_loc);

        let (msg, related_error) = match &self.message_text {
            NgDiagnosticMessageText::Flat(text) => (text.clone(), None),
            NgDiagnosticMessageText::Chain(chain) => {
                let related = if chain.next.is_empty() {
                    None
                } else {
                    let parts: Vec<String> =
                        chain.next.iter().map(|c| c.flatten("\n")).collect();
                    Some(parts.join("\n"))
                };
                (chain.message_text.clone(), related)
            }
        };

        ParseError::with_related_error(span, msg, self.category.into(), related_error)
    }
}

impl From<&NgDiagnostic> for P<Diagnostic> {
    fn from(diag: &NgDiagnostic) -> Self {
        diag.to_ts_diagnostic()
    }
}

impl From<NgDiagnostic> for P<Diagnostic> {
    fn from(diag: NgDiagnostic) -> Self {
        diag.to_ts_diagnostic()
    }
}

impl From<P<Diagnostic>> for NgDiagnostic {
    fn from(diag: P<Diagnostic>) -> Self {
        Self::from_ts_diagnostic(diag)
    }
}

impl From<&ParseError> for NgDiagnostic {
    fn from(err: &ParseError) -> Self {
        Self::from_parse_error(err, ErrorCode::TemplateParseError, None)
    }
}

impl From<ParseError> for NgDiagnostic {
    fn from(err: ParseError) -> Self {
        Self::from_parse_error(&err, ErrorCode::TemplateParseError, None)
    }
}

impl From<&NgDiagnostic> for ParseError {
    fn from(diag: &NgDiagnostic) -> Self {
        diag.to_parse_error()
    }
}

impl From<NgDiagnostic> for ParseError {
    fn from(diag: NgDiagnostic) -> Self {
        diag.to_parse_error()
    }
}

/// Fatal diagnostic error raised when analysis/resolution of an Angular declaration cannot proceed.
///
/// Mirrors `FatalDiagnosticError` from `@angular/compiler-cli/src/ngtsc/diagnostics/src/error.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FatalDiagnosticError {
    pub code: ErrorCode,
    pub node: P<Node>,
    pub diagnostic_message: NgDiagnosticMessageText,
    pub related_information: Vec<NgRelatedInformation>,
}

impl FatalDiagnosticError {
    /// Creates a new [`FatalDiagnosticError`] without related information.
    pub fn new(
        code: ErrorCode,
        node: P<Node>,
        diagnostic_message: impl Into<NgDiagnosticMessageText>,
    ) -> Self {
        Self {
            code,
            node,
            diagnostic_message: diagnostic_message.into(),
            related_information: Vec::new(),
        }
    }

    /// Creates a new [`FatalDiagnosticError`] with related information.
    pub fn with_related_information(
        code: ErrorCode,
        node: P<Node>,
        diagnostic_message: impl Into<NgDiagnosticMessageText>,
        related_information: Vec<NgRelatedInformation>,
    ) -> Self {
        Self {
            code,
            node,
            diagnostic_message: diagnostic_message.into(),
            related_information,
        }
    }

    /// Converts this fatal error into an [`NgDiagnostic`].
    pub fn to_diagnostic(&self) -> NgDiagnostic {
        make_diagnostic(
            self.code,
            self.node,
            self.diagnostic_message.clone(),
            if self.related_information.is_empty() {
                None
            } else {
                Some(self.related_information.clone())
            },
        )
    }

    /// Converts this fatal error directly into a `tsrs_ast` [`P<Diagnostic>`].
    pub fn to_ts_diagnostic(&self) -> P<Diagnostic> {
        self.to_diagnostic().to_ts_diagnostic()
    }
}

impl fmt::Display for FatalDiagnosticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "FatalDiagnosticError: Code: {}, Message: {}",
            self.code.raw_value(),
            self.diagnostic_message.flatten("\n")
        )
    }
}

impl std::error::Error for FatalDiagnosticError {}

/// Creates an [`NgDiagnostic`] with category [`NgDiagnosticCategory::Error`] anchored at `node`.
pub fn make_diagnostic(
    code: ErrorCode,
    node: P<Node>,
    message_text: impl Into<NgDiagnosticMessageText>,
    related_information: Option<Vec<NgRelatedInformation>>,
) -> NgDiagnostic {
    make_diagnostic_with_category(
        code,
        node,
        message_text,
        related_information,
        NgDiagnosticCategory::Error,
    )
}

/// Creates an [`NgDiagnostic`] with an explicit [`NgDiagnosticCategory`] anchored at `node`.
pub fn make_diagnostic_with_category(
    code: ErrorCode,
    node: P<Node>,
    message_text: impl Into<NgDiagnosticMessageText>,
    related_information: Option<Vec<NgRelatedInformation>>,
    category: NgDiagnosticCategory,
) -> NgDiagnostic {
    let file = get_source_file_of_node(node);
    let (start, length) = match node_start_and_width(node, file) {
        Some((s, w)) => (Some(s), Some(w)),
        None => (None, None),
    };

    NgDiagnostic {
        category,
        code: ng_error_code(code),
        file,
        file_name: file.map(|sf| sf.file_name().to_owned()),
        start,
        length,
        message_text: message_text.into(),
        related_information: related_information.unwrap_or_default(),
        source: "",
        reports_unnecessary: false,
        reports_deprecated: false,
    }
}

/// Creates an [`NgDiagnosticMessageChain`] with category [`NgDiagnosticCategory::Message`] and code `0`.
pub fn make_diagnostic_chain(
    message_text: impl Into<String>,
    next: Option<Vec<NgDiagnosticMessageChain>>,
) -> NgDiagnosticMessageChain {
    NgDiagnosticMessageChain {
        message_text: message_text.into(),
        category: NgDiagnosticCategory::Message,
        code: 0,
        next: next.unwrap_or_default(),
    }
}

/// Creates an [`NgRelatedInformation`] entry anchored at `node`.
pub fn make_related_information(
    node: P<Node>,
    message_text: impl Into<String>,
) -> NgRelatedInformation {
    let file = get_source_file_of_node(node);
    let (start, length) = node_start_and_width(node, file).unwrap_or((0, 0));
    NgRelatedInformation {
        category: NgDiagnosticCategory::Message,
        code: 0,
        file,
        file_name: file.map(|sf| sf.file_name().to_owned()),
        start,
        length,
        message_text: message_text.into(),
    }
}

/// Appends diagnostic chain items to an existing flat or chained [`NgDiagnosticMessageText`].
pub fn add_diagnostic_chain(
    message_text: impl Into<NgDiagnosticMessageText>,
    add: Vec<NgDiagnosticMessageChain>,
) -> NgDiagnosticMessageChain {
    match message_text.into() {
        NgDiagnosticMessageText::Flat(text) => make_diagnostic_chain(text, Some(add)),
        NgDiagnosticMessageText::Chain(mut chain) => {
            chain.next.extend(add);
            chain
        }
    }
}

/// Returns whether `diagnostic` represents an error related to local compilation mode.
pub fn is_local_compilation_diagnostic(diagnostic: &NgDiagnostic) -> bool {
    diagnostic.code == ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        || diagnostic.code == ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
}

/// Returns whether a `tsrs_ast` [`P<Diagnostic>`] represents an error related to local compilation mode.
pub fn is_local_compilation_ts_diagnostic(diagnostic: P<Diagnostic>) -> bool {
    diagnostic.code() == ng_error_code(ErrorCode::LocalCompilationUnresolvedConst)
        || diagnostic.code() == ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
}

fn create_raw_ts_diagnostic(
    file: Option<P<SourceFile>>,
    loc: TextRange,
    source: &str,
    category: Category,
    code: i32,
    message_text: &str,
) -> P<Diagnostic> {
    if message_text.is_empty() {
        // `Diagnostic::localize` panics if both `message` is `None` and `message_text` is empty;
        // `new_ad_hoc_message("")` supplies a `Some(message)` while preserving empty text.
        if code == -1 && category == Category::Error && source.is_empty() {
            return new_diagnostic(file, loc.is_valid().then_some(loc), new_ad_hoc_message(""), &[]);
        }
        let diag = new_external_diagnostic(file, loc, source, category, code, " ");
        let _ = skip_trivia; // keep import used cleanly
        return diag.set_external_data(source, "");
    }
    new_external_diagnostic(file, loc, source, category, code, message_text)
}

fn localize_safe(diag: P<Diagnostic>) -> String {
    if diag.message().is_none() && diag.message_text().is_empty() && diag.message_key().is_empty() {
        return String::new();
    }
    diag.localize()
}
