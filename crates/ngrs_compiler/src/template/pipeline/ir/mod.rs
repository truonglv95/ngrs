//! Port of `@angular/compiler/src/template/pipeline/ir/index.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/index.ts`

pub mod enums;
pub mod expression;
pub mod handle;
pub mod operations;
pub mod ops;
pub mod traits;
pub mod variable;

pub use enums::*;
pub use expression::*;
pub use handle::*;
pub use operations::*;
pub use ops::*;
pub use traits::*;
pub use variable::*;
