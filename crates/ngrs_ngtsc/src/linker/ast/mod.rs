//! AST host abstractions, `tsrs_ast` host, and `LinkerAstFactory` for the Ivy Linker.
//!
//! Reference:
//! - `_submodules/angular/packages/compiler-cli/linker/src/ast/`
//! - `_submodules/angular/packages/compiler-cli/linker/babel/src/ast/`

pub mod ast_host;
pub mod ast_value;
pub mod linker_ast_factory;
pub mod typescript_ast_host;
pub mod utils;

pub use ast_host::{AstHost, Range};
pub use ast_value::{AstObject, AstValue};
pub use linker_ast_factory::{
    LinkerAstFactory, LinkerLineCol, LinkerSourceMapLocation, is_ts_source_path,
};
pub use typescript_ast_host::TypeScriptAstHost;
pub use utils::assert;
