//! Port of `@angular/compiler/src/render3/view/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/`

pub mod api;
pub mod config;
pub mod i18n;
pub mod query_generation;
pub mod t2_api;
pub mod t2_binder;
pub mod util;

pub use api::*;
pub use config::*;
pub use query_generation::*;
pub use t2_api::*;
pub use t2_binder::*;
pub use util::*;
