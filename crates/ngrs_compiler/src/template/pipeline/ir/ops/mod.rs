//! Port of `@angular/compiler/src/template/pipeline/ir/src/ops/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/ops/`

pub mod create;
pub mod host;
pub mod shared;
pub mod update;

pub use create::*;
pub use host::*;
pub use shared::*;
pub use update::*;
