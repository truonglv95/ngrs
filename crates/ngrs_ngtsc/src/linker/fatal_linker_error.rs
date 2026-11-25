//! Unrecoverable linker errors (`FatalLinkerError`, `is_fatal_linker_error`, and `LinkerError`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/fatal_linker_error.ts`.

use std::any::Any;
use std::fmt;

use tsrs_ast::Node;
use tsrs_core::P;

/// An unrecoverable error during linking, carrying the AST node where the error occurred.
///
/// Mirrors `FatalLinkerError` in `@angular/compiler-cli/linker/src/fatal_linker_error.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FatalLinkerError {
    /// The AST node where the error occurred, if associated with a `tsrs_ast::Node`.
    pub node: Option<P<Node>>,
    /// Description of the error.
    pub message: String,
}

impl FatalLinkerError {
    /// Discriminator tag matching TypeScript's `readonly type = 'FatalLinkerError'`.
    pub const TYPE: &'static str = "FatalLinkerError";

    /// Creates a new [`FatalLinkerError`] with an optional AST `node`.
    pub fn new(node: Option<P<Node>>, message: impl Into<String>) -> Self {
        Self {
            node,
            message: message.into(),
        }
    }

    /// Creates a new [`FatalLinkerError`] attached to a specific `tsrs_ast` [`Node`].
    pub fn with_node(node: P<Node>, message: impl Into<String>) -> Self {
        Self::new(Some(node), message)
    }

    /// Creates a new [`FatalLinkerError`] without an AST node.
    pub fn without_node(message: impl Into<String>) -> Self {
        Self::new(None, message)
    }

    /// Returns `"FatalLinkerError"`, matching `error.type` in TypeScript.
    #[inline]
    pub const fn error_type(&self) -> &'static str {
        Self::TYPE
    }
}

impl fmt::Display for FatalLinkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FatalLinkerError {}

/// Unified error type returned by high-level linker entry points (`FileLinker`,
/// `PartialLinkerSelector`, `link_file`), distinguishing [`FatalLinkerError`] (which carries the
/// offending inner AST node) from general `Error` messages (such as invalid argument counts or
/// unsupported version errors).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkerError {
    /// An unrecoverable AST/metadata error (`FatalLinkerError` in TypeScript).
    Fatal(FatalLinkerError),
    /// A general non-`FatalLinkerError` exception (`new Error(...)` in TypeScript).
    Error(String),
}

impl LinkerError {
    /// Creates a general non-fatal-node [`LinkerError::Error`].
    pub fn message(msg: impl Into<String>) -> Self {
        Self::Error(msg.into())
    }

    /// Returns the error message string.
    #[inline]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Fatal(err) => &err.message,
            Self::Error(msg) => msg,
        }
    }

    /// Returns `true` if this error is a [`FatalLinkerError`].
    #[inline]
    pub const fn is_fatal(&self) -> bool {
        matches!(self, Self::Fatal(_))
    }

    /// Returns a reference to the inner [`FatalLinkerError`], if this is [`Self::Fatal`].
    #[inline]
    pub const fn as_fatal(&self) -> Option<&FatalLinkerError> {
        match self {
            Self::Fatal(err) => Some(err),
            Self::Error(_) => None,
        }
    }
}

impl From<FatalLinkerError> for LinkerError {
    fn from(err: FatalLinkerError) -> Self {
        Self::Fatal(err)
    }
}

impl fmt::Display for LinkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::error::Error for LinkerError {}

/// Returns `true` if `err` is a [`FatalLinkerError`] (or [`LinkerError::Fatal`]).
///
/// Mirrors `isFatalLinkerError` in `@angular/compiler-cli/linker/src/fatal_linker_error.ts`.
pub fn is_fatal_linker_error(err: &dyn Any) -> bool {
    if err.is::<FatalLinkerError>() {
        return true;
    }
    if let Some(linker_err) = err.downcast_ref::<LinkerError>() {
        return linker_err.is_fatal();
    }
    false
}
