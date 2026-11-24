//! # `ngrs_ngtsc` — Angular Compiler CLI in Rust
//!
//! Port of `@angular/compiler-cli/src/ngtsc/`. Responsible for:
//! - Reading TypeScript source files (via `tsrs`)
//! - Analyzing Angular decorators (`@Component`, `@Directive`, etc.)
//! - Orchestrating the compilation pipeline
//! - Emitting transformed JavaScript output
//!
//! ## Architecture
//!
//! ```text
//! TypeScript Source
//!       │
//!       ▼
//! ┌─────────────┐
//! │ reflection   │  Read decorators from TS AST
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ annotations  │  Analyze @Component, @Directive, @Pipe
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ core         │  NgCompiler: analyze → resolve → emit
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ transform    │  Insert ɵcmp, ɵdir, ɵfac into output
//! └─────────────┘
//! ```
//!
//! ## Reference
//!
//! Original source: `_submodules/angular/packages/compiler-cli/src/ngtsc/`

pub mod core;
pub mod annotations;
pub mod reflection;
pub mod partial_evaluator;
pub mod scope;
pub mod metadata;
pub mod imports;
pub mod transform;
pub mod translator;
pub mod typecheck;
pub mod incremental;
pub mod file_system;
pub mod diagnostics;
pub mod cycles;
pub mod hmr;
pub mod resource;
pub mod sourcemaps;
pub mod validation;
pub mod util;
pub mod logging;
pub mod perf;
pub mod program_driver;
pub mod entry_point;
