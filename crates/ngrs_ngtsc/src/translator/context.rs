//! Translator traversal context (`Context`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/context.ts`.

/// The current context of a translator visitor as it traverses the Output AST tree.
///
/// Tracks whether we are in the process of outputting a statement or an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Context {
    /// Whether the visitor is currently in statement mode (`true`) or expression mode (`false`).
    pub is_statement: bool,
}

impl Context {
    /// Creates a new [`Context`].
    #[inline]
    pub const fn new(is_statement: bool) -> Self {
        Self { is_statement }
    }

    /// Creates a [`Context`] in expression mode (`is_statement = false`).
    #[inline]
    pub const fn expression() -> Self {
        Self {
            is_statement: false,
        }
    }

    /// Creates a [`Context`] in statement mode (`is_statement = true`).
    #[inline]
    pub const fn statement() -> Self {
        Self { is_statement: true }
    }

    /// Returns a [`Context`] in expression mode (`is_statement = false`).
    #[inline]
    #[must_use]
    pub const fn with_expression_mode(self) -> Self {
        if self.is_statement {
            Self {
                is_statement: false,
            }
        } else {
            self
        }
    }

    /// Returns a [`Context`] in statement mode (`is_statement = true`).
    #[inline]
    #[must_use]
    pub const fn with_statement_mode(self) -> Self {
        if !self.is_statement {
            Self { is_statement: true }
        } else {
            self
        }
    }
}
