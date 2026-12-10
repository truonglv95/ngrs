---
title: Architecture
section: Guide
order: 2
description: How ngrs replaces Babel, ngc, TypeScript tsc, sass, and beasties with an in-process Rust pipeline.
---

# Architecture

Instead of spawning multiple JS compilers (`tsc`, `@angular/compiler-cli`, `@babel/core`, `sass`, `beasties`), `ngrs` runs the entire Angular compilation, linking, styling, and diagnostics pipeline **in-process in Rust** via **`tsrs`** (TypeScript in Rust) and **N-API**.

## End-to-End Rust Pipeline

| Stage | Engine | Language |
| :--- | :--- | :--- |
| **TypeScript Analysis & Parallel TCB Type-Checking** | `ngrs_ngtsc` + `tsrs` + `dts_skeleton` | **Rust** |
| **Angular Ivy Template, Defer, i18n & ShadowCss** | `ngrs_compiler` | **Rust** |
| **Inline & External SCSS / Sass + Critical CSS Inlining** | `grass_compiler` + `styles_pipeline` | **Rust** |
| **Partial-Ivy Library Linking (`node_modules`)** | `ngrs_ngtsc::linker` | **Rust** (zero Babel) |
| **Bundling & Minification** | Vite 8 (Rolldown + Oxc + LightningCSS) / Bun | **Rust / Native** |
| **IDE Language Server, Formatter, Linter & Codemods** | `ngrs_ngtsc::lsp` / `fmt` / `lint` / `migrate` | **Rust** |

## Shared `.d.ts` Skeleton Cache (`NGRSNAP2`)

In large workspaces and monorepos, parsing `node_modules/@angular/*/index.d.ts` and third-party `.d.ts` typings repeatedly dominates cold-start time. `ngrs` maintains a unified binary `.d.ts` skeleton and incremental graph cache inside `.angular/cache/ngrs-cache.bin`, allowing sibling projects and incremental builds to skip re-parsing unchanged library declarations.

## Author-Import Reuse & `@defer` Elision

`ngrs_ngtsc` aligns 1:1 with Angular `22.4.0-next.0`:

- Reuses author imports (`import { Foo } from './foo'`) directly in generated Ivy factories and `ɵsetClassMetadata` when safe (verified against scope shadowing and `export type` / `export type *` barrels).
- Narrows shared `@defer` import declarations via `DefaultImportTracker::filter_used_import`, retaining DI-injected bindings while dropping deferred-only symbols into dynamic `import()`.
