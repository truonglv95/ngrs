//! Port of `@angular/compiler/src/template/pipeline/src/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/`

pub mod compilation;
pub mod conversion;
pub mod emit;
pub mod ingest;
pub mod instruction;
pub mod namespaces;
pub mod phases;
pub mod util;

pub use compilation::*;
pub use conversion::*;
pub use emit::*;
pub use ingest::*;
pub use namespaces::*;
