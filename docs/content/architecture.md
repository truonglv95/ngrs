---
title: Architecture
section: Guide
order: 3
description: Deep dive into the 100% Rust Angular compilation pipeline — tsrs TypeScript analysis, 70-phase Ivy TemplatePipeline, NGRSNAP2 skeleton cache, grass Sass, and Babel-free Partial-Ivy linking.
---

# Architecture & Rust Pipeline

Instead of orchestrating a chain of JavaScript compilers (`tsc` -> `@angular/compiler-cli` -> `@babel/core` -> `sass` -> `postcss` / `beasties`), `ngrs` executes the entire Angular compilation, template type-checking, styling, linking, and language-service pipeline **in-process in native Rust** via **N-API** (`@ngrs/compiler`) or **WebAssembly** (`ngrs_wasm`).

## End-to-End Stage Comparison

| Pipeline Stage | Official Angular Toolchain | `ngrs` Engine | Execution Runtime |
| :--- | :--- | :--- | :--- |
| **TypeScript Parsing, Binding & Type-Checking** | `typescript` (`tsc` in Node V8) | `tsrs` (TypeScript 7 in Rust) + `dts_skeleton` | **Native Rust** (Rayon multi-core) |
| **Angular Decorator Analysis & TCB Synthesis** | `@angular/compiler-cli` (`ngtsc`) | `ngrs_ngtsc` | **Native Rust** |
| **HTML/ICU Lexing, 70+ IR Phases & Ivy Codegen** | `@angular/compiler` | `ngrs_compiler` (`TemplatePipeline`) | **Native Rust** |
| **Component `ShadowCss` & SCSS / Sass** | `sass` (Dart-to-JS) + JS `ShadowCss` | `grass_compiler` + `ngrs_compiler::shadow_css` | **Native Rust** |
| **Critical Above-the-Fold CSS Inlining** | `beasties` / `critters` | `ngrs_compiler::ml_parser` + `styles_pipeline` | **Native Rust** |
| **Partial-Ivy Library Linking (`node_modules`)** | `@babel/core` + linker plugin | `ngrs_ngtsc::linker` (LPT work-stealing) | **Native Rust** (zero Babel) |
| **Bundling, Code-Splitting & Minification** | `esbuild` | Vite 8 (**Rolldown + Oxc + LightningCSS**) or **Bun** | **Rust / Native** |
| **IDE Language Server, Linter, Formatter & Codemods** | `@angular/language-service` + ESLint + Prettier | `ngrs_ngtsc::{lsp, lint, fmt, migrate}` | **Native Rust** |

## Crate & Module Breakdown

### 1. `ngrs_compiler` — HTML/ICU Parser, 70-Phase `TemplatePipeline` & Ivy Emitter

`ngrs_compiler` is a clean-room 1:1 Rust implementation of `@angular/compiler` aligned with Angular `17`–`22.4`:

- **Zero-Copy HTML / XML / ICU & Expression Parsers (`ml_parser`, `expression_parser`)**: Parses Angular templates, `@if` / `@else if` / `@for` / `@switch` / `@defer` / `@let` blocks, `[prop]` / `(event)` / `[(twoWay)]` / `@animation` bindings, pipes, and ICU plural/select i18n messages into compact arenas.
- **70+ Phase Intermediate Representation (`TemplatePipeline`)**: Lowers R3 AST nodes into doubly-linked Xref IR lists using cache-friendly boxed 32-byte `OpNode` instructions (`slot_allocation`, `var_counting`, `temporary_variables`, `track_fn_optimization`, `defer_resolve`, `pure_function_extraction`, `const_collection`, `instruction_merging`), emitting identical `ɵɵdomElementStart`, `ɵɵconditional`, `ɵɵrepeaterCreate`, `ɵɵdefer`, and `ɵɵproperty` instructions to upstream Angular.
- **Native `ShadowCss` & Angular 22 `%NS%` CSS Variables**: Scopes component styles (`[_ngcontent-%COMP%]`, `[_nghost-%COMP%]`), `:host`, `:host-context()`, `::ng-deep`, `@keyframes`, and optional `%NS%` CSS custom property namespacing in a single pass.

### 2. `ngrs_ngtsc` — Reflection, Scope Registries & Parallel TCB Type-Checking

`ngrs_ngtsc` implements Angular's static TypeScript analyzer and compiler driver:

- **All 6 Decorator Handlers**: `@Component`, `@Directive`, `@Pipe`, `@Injectable`, `@NgModule`, and Angular 22 `@Service` (`ɵɵdefineService`), supporting Standalone components, `NgModule` transitive exports, `forwardRef`, `hostDirectives`, Signal inputs (`input()`, `input.required()`, `model()`), Signal outputs (`output()`), and Signal queries (`viewChild()`, `contentChildren()`).
- **Type Check Block (`TCB`) Synthesis & `TemplateTypeChecker`**: Translates every component's HTML template into synthetic TypeScript type-check blocks (`.ngtypecheck.ts`) preserving exact byte-offset mappings back to `.html`, checking strict nullability, generic directive type guards (`ngTemplateContextGuard`), required inputs, and all 19 extended diagnostics (`NG8101`–`NG8119`).
- **Overlapped Background Type-Checking (`deferTypecheck: true`)**: During production builds (`NgrsProgram.openAsync`), Rust emits all Ivy JavaScript modules immediately so Rolldown / Bun starts bundling right away, while spawning a dedicated 64 MiB Rust OS thread to finish full semantic + template type-checking concurrently across CPU cores.

### 3. Unified Binary Disk Cache (`NGRSNAP2` in `.angular/cache/ngrs-cache.bin`)

Cold TypeScript builds normally spend 60%–75% of wall-clock time re-parsing `node_modules/@angular/**/*.d.ts`, `rxjs`, and UI library declarations. `ngrs` eliminates this bottleneck via a single append-log binary store (`.angular/cache/ngrs-cache.bin`):

- **`dts_skeleton` Compaction**: Strips dead method bodies, comments, and private internal trivia from `node_modules/**/*.d.ts` into compact binary skeletons shared across every project in an Nx/Angular monorepo.
- **Namespaced Single-File Store**: Consolidates `program` (`NGRSNAP2` incremental snapshots), `linker-v2` (linked FESM2022 bundles indexed by `(size, mtime_ns)`), `sass` (compiled SCSS + partial dependency lists), and `lint` caches into one atomic file — avoiding thousands of tiny cache files on CI filesystems.
- **Instant Inspection & Compaction**: Managed via `ngrs cache info`, `ngrs cache compact`, and `ngrs cache clean` (or programmatically via `diskCacheStats` / `diskCacheCompact`).

### 4. Multi-Core Partial-Ivy Linker (Zero `@babel/core`)

Published Angular libraries on npm (`@angular/core`, `@angular/material`, `@angular/cdk`, PrimeNG, NgRx, NG-ZORRO) ship **Partial-Ivy** declarations (`ɵɵngDeclareComponent`, `ɵɵngDeclareNgModule`, `ɵɵngDeclareDirective`, etc.).

- `ngrs_ngtsc::linker` parses and links FESM2022 `.mjs` bundles directly in Rust using Rayon **Longest-Processing-Time-First (`LPT`)** scheduling (`linkFilesAsync`), linking monolithic 112-component bundles in ~190 ms (63x–100x faster than `@babel/core`) while flattening 2-hop `.mjs.map -> .ts` source maps when `sourceMapping: true`.
- In production builds (`optimizeForBundling: true`), wraps linked definitions in pure IIFEs (`/* @__PURE__ */`) so Rolldown and Bun tree-shake unused components and directives cleanly.

### 5. Author-Import Reuse & `@defer` Import Elision

To guarantee clean tree-shaking and lazy chunk splitting for `@defer` blocks:

- `ngrs_ngtsc` reuses existing author imports (`import { UserCard } from './user-card'`) directly inside generated Ivy factories and `ɵsetClassMetadata` when safe (verifying no local scope shadowing or `export type` barrel elision).
- `DefaultImportTracker::filter_used_import` narrows mixed declarations (`import { InjectedSvc, DeferredHeavyCmp } from './feature'`) so `InjectedSvc` remains eagerly imported for constructor/DI tokens while `DeferredHeavyCmp` is elided from the eager bundle and emitted exclusively inside a dynamic `() => import('./feature')` chunk.

### 6. Browser WebAssembly Target (`crates/ngrs_wasm`)

Because `ngrs_compiler`, `ngrs_ngtsc`, and `grass_compiler` contain zero OS-specific C/C++ dependencies, the exact same Rust compiler compiles to `wasm32-unknown-unknown` (`ngrs_wasm_bg.wasm`), powering the zero-backend **[Browser Sandbox](/sandbox)** with in-memory `CompilationMode::Local` AOT, Partial-Ivy linking, `.tgz` npm unpacking (`flate2 + tar`), HTML template formatting, and `.html` -> `.ts` Go-to-Definition.
