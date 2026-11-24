//! Re-export descriptor.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/reexport.ts`.

/// Describes a symbol re-export (`export { symbolName as asAlias } from 'fromModule'`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Reexport {
    pub symbol_name: String,
    pub as_alias: String,
    pub from_module: String,
}

impl Reexport {
    /// Creates a new [`Reexport`].
    pub fn new(
        symbol_name: impl Into<String>,
        as_alias: impl Into<String>,
        from_module: impl Into<String>,
    ) -> Self {
        Self {
            symbol_name: symbol_name.into(),
            as_alias: as_alias.into(),
            from_module: from_module.into(),
        }
    }
}
