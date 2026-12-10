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

// Phase 6: Top-Level Compiler-CLI Orchestration (`perform_compile`, `perform_watch`, `extract_i18n`, `cli`), Ivy Linker (`linker`), Formatter (`fmt`), Language Server (`lsp`), Linter (`lint`) & Migrator (`migrate`)
#[cfg(not(target_arch = "wasm32"))]
pub mod cli;
#[cfg(not(target_arch = "wasm32"))]
pub mod extract_i18n;
pub mod fmt;
pub mod linker;
pub mod lint;
pub mod lsp;
pub mod migrate;
pub mod perform_compile;
#[cfg(not(target_arch = "wasm32"))]
pub mod perform_watch;

/// Dedicated Rayon worker pool for `ngrs` parallel analysis, template compilation, Sass/resource
/// loading, and JS/DTS emission.
///
/// **Why separate from `tsrs_compiler::worker_pool()`?**
/// `tsrs_compiler`'s `CheckerPoolImpl::create_checkers()` initializes a `OnceLock<PoolState>` and,
/// while holding that `OnceLock`, calls `tsrs_compiler::worker_pool().broadcast(...)`. If `ngrs`
/// runs parallel jobs on `tsrs_compiler::worker_pool()` and two worker threads simultaneously
/// trigger lazy `CheckerPoolImpl` initialization on `orig_program` (e.g. while reflecting `.d.ts`
/// `NgModule` exports), the second worker blocks inside `OnceLock::get_or_init` while the first
/// worker's `broadcast(...)` waits for all `tsrs_compiler` workers to join — causing an AB-BA
/// deadlock. Running `ngrs` tasks on a separate `ThreadPool` keeps `tsrs_compiler::worker_pool()`
/// free to service internal `broadcast` / `run_work_group` calls at all times.
pub fn worker_pool() -> &'static rayon::ThreadPool {
    static NGRS_POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    if tsrs_core::NO_THREADS {
        return tsrs_compiler::worker_pool();
    }
    NGRS_POOL.get_or_init(|| {
        const THREAD_CAP: usize = 32;
        let threads = std::env::var("RAYON_NUM_THREADS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&n| n > 0)
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map_or(1, std::num::NonZero::get)
                    .min(THREAD_CAP)
            });
        rayon::ThreadPoolBuilder::new()
            .thread_name(|idx| format!("ngrs-worker-{idx}"))
            .num_threads(threads)
            .stack_size(64 << 20)
            .build()
            .expect("failed to build ngrs_ngtsc Rayon worker pool")
    })
}
