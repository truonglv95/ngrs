//! # `ngrs_compiler` — Angular Template Compiler in Rust
//!
//! Port of `@angular/compiler`. Responsible for:
//! - Parsing Angular HTML templates and expressions
//! - Transforming templates through the 67-phase IR pipeline
//! - Generating Ivy-compatible JavaScript output
//!
//! ## Compilation Pipeline
//!
//! ```text
//! Template String
//!       │
//!       ▼
//! ┌─────────────┐
//! │ ml_parser    │  HTML Lexer → HTML AST
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ template_    │  HTML AST → R3 AST
//! │ parser       │  (+ expression_parser for bindings)
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ template/    │  R3 AST → IR (ingest)
//! │ pipeline     │  → 67 phases → Output AST (emit)
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ output/      │  Output AST → JavaScript string
//! └─────────────┘
//! ```
//!
//! ## Reference
//!
//! Original source: `_submodules/angular/packages/compiler/src/`

pub mod chars;
pub mod config;
pub mod core;
pub mod util;
pub mod schema;
pub mod ml_parser;
pub mod expression_parser;
pub mod template_parser;
pub mod render3;
pub mod template;
pub mod output;
pub mod i18n;
pub mod typecheck;
pub mod shadow_css;
pub mod constant_pool;
pub mod directive_matching;
pub mod property_mapping;
pub mod style_url_resolver;
pub mod combined_visitor;
pub mod injectable_compiler_2;
pub mod resource_loader;
pub mod service_compiler;
pub mod legacy_optional_chaining_default;
