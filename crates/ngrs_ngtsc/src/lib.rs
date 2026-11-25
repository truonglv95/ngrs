//! # `ngrs_ngtsc` — Angular TypeScript Compiler in Rust
//!
//! Static analysis, metadata evaluation, scope resolution, validation, and Ivy code generation
//! over `tsrs` TypeScript programs:
//! - Virtual and OS file systems, `NgtscCompilerHost`, resource loading, logging, and perf tracing
//! - TypeScript AST/type-checker reflection, import/alias emission, cycle analysis, and program drivers
//! - Static partial evaluation, `.d.ts` + local metadata registries, `NgModule` & standalone scopes,
//!   and source-file validation rules
//! - Decorator analysis, template type-checking, AST transformation, and JS emission
//!
//! ## Architecture
//!
//! ```text
//! TypeScript Source (tsrs)
//!        │
//!        ▼
//! ┌──────────────────────────┐
//! │ reflection & evaluator   │  Inspect decorators, DI params & static constants
//! └────────────┬─────────────┘
//!              ▼
//! ┌──────────────────────────┐
//! │ metadata & scope         │  Resolve local + .d.ts directives, pipes & modules
//! └────────────┬─────────────┘
//!              ▼
//! ┌──────────────────────────┐
//! │ validation & typecheck   │  Validate initializer APIs, imports & templates
//! └────────────┬─────────────┘
//!              ▼
//! ┌──────────────────────────┐
//! │ annotations & transform  │  Compile & emit Ivy definitions (ɵcmp, ɵdir, ɵfac)
//! └──────────────────────────┘
//! ```
//!
//! ## Reference
//!
//! Original source: `_submodules/angular/packages/compiler-cli/src/ngtsc/`

// Phase 1: Foundation (File System, Diagnostics, Logging, Perf, Utilities, Resources)
pub mod diagnostics;
pub mod file_system;
pub mod logging;
pub mod perf;
pub mod resource;
pub mod util;

// Phase 2: TypeScript Reflection, Imports, Cycles, Program Driver & Entry Points
pub mod cycles;
pub mod entry_point;
pub mod imports;
pub mod program_driver;
pub mod reflection;

// Phase 3: Partial Evaluator, Metadata, Scope Resolution & Source File Validation
pub mod metadata;
pub mod partial_evaluator;
pub mod scope;
pub mod validation;

// Phase 4 & 5: Decorator Annotations, Type Checking, Core Pipeline, Transform, HMR, Source Maps, Indexer, Docs & Shims
pub mod annotations;
pub mod core;
pub mod docs;
pub mod hmr;
pub mod incremental;
pub mod indexer;
pub mod shims;
pub mod sourcemaps;
pub mod transform;
pub mod translator;
pub mod typecheck;

// Phase 6: Top-Level Compiler-CLI Orchestration (`perform_compile`, `perform_watch`, `extract_i18n`, `cli`) & Ivy Linker (`linker`)
pub mod cli;
pub mod extract_i18n;
pub mod linker;
pub mod perform_compile;
pub mod perform_watch;
