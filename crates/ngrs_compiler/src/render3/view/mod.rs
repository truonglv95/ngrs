//! Render3 view template parser, binder, query generator, and full component/directive compiler.
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/`

pub mod api;
pub mod compiler;
pub mod config;
pub mod i18n;
pub mod query_generation;
pub mod t2_api;
pub mod t2_binder;
pub mod template;
pub mod util;

pub use api::*;
pub use compiler::*;
pub use config::*;
pub use query_generation::*;
pub use t2_api::*;
pub use t2_binder::*;
pub use template::*;
pub use util::*;
