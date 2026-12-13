---
title: Benchmarks
section: Performance
order: 11
description: Full methodology, hardware specs, Cold vs Warm timings, Peak RSS memory profiles, and reproduction commands across all 6 ngrs benchmark suites.
---

# Benchmarks & Methodology

Every benchmark in the `ngrs` repository compares **`ngrs`** head-to-head against the **official TypeScript Angular toolchain** on **100% identical Angular source code** with strict compiler settings enabled (`strict: true`, `strictTemplates: true`, `strictInjectionParameters: true`, `strictInputAccessModifiers: true`).

## Test Environment & Toolchain Versions

- **Hardware**: Apple M2 (8-core CPU: 4 performance + 4 efficiency cores, 16 GiB unified RAM, macOS)
- **Angular Application Runtime**: Angular `21.2.26` (`@angular/core`, `@angular/common`, `@angular/router`, `@angular/forms`, `@angular/material`, `@angular/cdk`)
- **`ngrs` Stack**: `rustc 1.100.0` (`opt-level = 3`, `lto = "fat"`, `mimalloc-safe` v3), `tsrs 7.1.0-beta.tsrs9`, `grass_compiler` (Rust Sass), Vite `8.3.8`, Rolldown `1.2.19`, Oxc + LightningCSS, Bun `1.2+`
- **Official Baseline Stack**: `@angular/build@21.2.31`, `@angular/compiler-cli@21.2.26`, `typescript@5.9.3`, `@babel/core@7.29.13`, `sass` (Dart Sass), `esbuild`
- **Memory Accounting**: Kernel-reported **Peak Resident Set Size (Peak RSS)** captured via `/usr/bin/time -l` across clean subprocesses (accounting for both V8 heap and native Rust allocations).

---

## Suite 1: Enterprise CLI Production Builds, Dev-Server & HMR

Evaluates three realistic enterprise architectures (`benchmarks/bench-ngmodule.mjs`, `benchmarks/bench-dev-and-build.mjs`, `benchmarks/bench-material-enterprise.mjs`):

1. **NgModule Enterprise (620 components)**: 120 shared UI components/directives/pipes in `SharedModule` (`CommonModule`, `FormsModule`, `ReactiveFormsModule`, `RouterModule`) imported across 50 lazy-loaded Feature `NgModule`s with `RxJS` streams and component SCSS.
2. **Standalone Mega-App (2,000 components, ~260,000 LOC)**: 2,000 standalone OnPush Signal components split across 200 lazy-loaded feature routes with SCSS `@use` partials.
3. **Angular Material Enterprise (600 components)**: Imports 19 `@angular/material` modules (`MatTableModule`, `MatDialogModule`, `MatMenuModule`, `MatSelectModule`, `MatDatepickerModule`, `MatPaginatorModule`, etc.), `@angular/cdk`, Material M3 SCSS theme (`@use '@angular/material' as mat`), `moment`, and `lodash`.

| Enterprise Workload | `@ngrs/build` | `@angular/build` (Official) | Speedup | Peak RSS (`ngrs` vs Official) |
| :--- | ---: | ---: | ---: | ---: |
| **NgModule Prod Build (620 cmps — Warm)** | **0.46 s** | 9.42 s | **20.63x** | **563 MiB** vs 2,023 MiB (**3.59x lower**) |
| **NgModule Prod Build (620 cmps — Cold)** | **0.56 s** | 9.01 s | **16.10x** | **563 MiB** vs 2,023 MiB (**3.59x lower**) |
| **Standalone Prod Build (2,000 cmps — Warm)** | **0.86 s** | 16.97 s | **19.78x** | **1,046 MiB** vs 1,736 MiB (**1.66x lower**) |
| **Standalone Prod Build (2,000 cmps — Cold)** | **1.21 s** | 18.16 s | **15.00x** | **1,046 MiB** vs 1,736 MiB (**1.66x lower**) |
| **Angular Material Prod Build (600 cmps — Warm)** | **1.13 s** | 15.46 s | **13.72x** | **915 MiB** vs 2,690 MiB (**2.94x lower**) |
| **Angular Material Prod Build (600 cmps — Cold)** | **1.41 s** | 15.31 s | **10.88x** | **915 MiB** vs 2,690 MiB (**2.94x lower**) |
| **NgModule Dev-Server Ready (620 cmps)** | **1.33 s – 1.81 s** | 9.36 s | **5.2x – 7.0x** | **1,109 MiB** vs 1,907 MiB (**1.72x lower**) |
| **Standalone Dev-Server Ready (2,000 cmps)** | **1.63 s – 1.87 s** | 19.89 s | **10.6x – 12.2x** | **1,815 MiB** vs 2,649 MiB (**1.46x lower**) |
| **Angular Material Dev-Server Ready (600 cmps)** | **1.70 s – 1.98 s** | 13.79 s | **7.0x – 8.1x** | **1,605 MiB** vs 2,671 MiB (**1.66x lower**) |
| **Live Component HMR (`.html` template edit)** | **31 ms – 180 ms** | 6.65 s – 13.55 s | **75x – 347x** | Flat steady RSS (no GC spikes) |

---

## Suite 2: Direct AOT Compilation + Strict TCB Type-Checking (`ngrs` vs `ngc`)

Compiles standalone Angular 21 applications using `input()`, `output()`, `signal()`, `computed()`, `inject()`, `@if`, `@for`, `@switch`, `@defer (on viewport)`, custom pipes, host directives, external `.html` templates, and `.css` encapsulation (`benchmarks/run-benchmarks.mjs`), emitting both `.js` and `.d.ts`:

| App Scale | Source Size | `ngrs` (Rust Multi-Core) | Official `ngc` (TS) | Speedup | Peak RSS (`ngrs` vs `ngc`) |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **Small (25 cmps)** | 3,255 LOC | **43.08 ms** *(min 42.09 ms)* | 1,125.99 ms | **26.14x** | **66.6 MiB** vs 427.2 MiB (**6.42x lower**) |
| **Medium (150 cmps)** | 19,469 LOC | **89.19 ms** *(min 88.10 ms)* | 2,503.64 ms | **28.07x** | **110.9 MiB** vs 590.5 MiB (**5.32x lower**) |
| **Large (500 cmps)** | 64,864 LOC | **215.38 ms** *(min 211.18 ms)* | 6,077.68 ms | **28.22x** | **208.3 MiB** vs 888.1 MiB (**4.26x lower**) |
| **Enterprise (1,000 cmps)** | 129,714 LOC | **410.11 ms** *(min 386.23 ms)* | 10,974.52 ms | **26.76x** | **332.1 MiB** vs 1,436.3 MiB (**-1.08 GiB**) |

---

## Suite 3: Partial-Ivy Linker, SCSS Graph & Incremental Rebuilds

| Specific Engine Workload | `ngrs` (Rust) | Official Baseline | Speedup | Peak RSS (`ngrs` vs Official) |
| :--- | ---: | ---: | ---: | ---: |
| **Partial-Ivy Linker — 40 `@angular/*` FESM2022 (`sourceMapping: false`)** | **10.19 ms** *(min 9.98 ms)* | 318.27 ms (`@babel/core`) | **31.23x** | **127.3 MiB** vs 399.1 MiB (**3.13x lower**) |
| **Partial-Ivy Linker — 40 FESM2022 (`sourceMapping: true`, 273 `.ts` sources flattened)** | **14.27 ms** *(min 13.58 ms)* | 344.88 ms (`@babel/core`) | **24.17x** | **127.3 MiB** vs 399.1 MiB (**3.13x lower**) |
| **Monolithic 112-Component UI Library FESM Bundle Link** | **~190 ms** | 12,000 – 20,000 ms | **63x – 100x** | **215 MiB** vs 8,000+ MiB |
| **In-Memory Dev Cold Open (`NgrsProgram` — 150 cmps)** | **91.29 ms** | 2,382.05 ms (`NgtscProgram`) | **26.09x** | **193.4 MiB** vs 650.3 MiB (**3.36x lower**) |
| **Incremental `.html` Template Edit (150 cmps)** | **2.04 ms** *(min 1.92 ms)* | 442.64 ms | **216.98x** | **193.4 MiB** vs 650.3 MiB |
| **Incremental `.ts` Component Class Edit (150 cmps)** | **8.29 ms** *(min 8.05 ms)* | 420.25 ms | **50.69x** | **193.4 MiB** vs 650.3 MiB |
| **Prod CLI Build — 100 CSS Components (10 lazy routes)** | **288.69 ms** *(313 ms cold)* | 3,373.28 ms | **11.68x** | **339.1 MiB** vs 1,518.9 MiB (**4.48x lower**) |
| **Prod CLI Build — 250 SCSS `@use` Components (25 lazy routes)** | **349.84 ms** *(388 ms cold)* | 5,215.84 ms | **14.91x** | **433.0 MiB** vs 1,904.8 MiB (**-1.44 GiB**) |

---

## Suite 4: Unit-Test Execution & Pure-Bun Dev-Server

- **`@ngrs/bun` Parallel Unit Testing (`benchmarks/bench-unit-test.mjs`, 50 SCSS + DI `TestBed` components)**:
  - Runs existing Angular `.spec.ts` suites **3.1x – 7.3x faster** than Node + Vitest (`@angular/build:unit-test`), with **Turbo `TestBed`** accelerating `TestBed.configureTestingModule` + `createComponent` by **2.2x – 10.9x** and `shallowComponent()` accelerating shallow rendering by **7.6x – 10.8x** over JIT `TestBed.overrideComponent`.
- **Pure-Bun Zero-Disk Dev-Server (`ngrs serve --bun`)**:
  - **1.2x – 1.8x faster** server startup, **18x – 33x faster** initial browser HTTP load (~2.3 ms over C++ uWebSockets), **2.0x – 3.4x faster** Component HMR, and **30% – 34% lower** Peak RSS compared to Node + Vite 8.

---

## Why `ngrs` Is Faster at Every Phase

1. **Zero V8 JIT Warmup & Zero AST Re-Serialization**: TypeScript parsing, Angular decorator reflection, TCB type-checking, Sass compilation, `ShadowCss`, and Ivy JS emission happen in one shared native address space without converting ASTs between `tsc`, Babel, and esbuild.
2. **`NGRSNAP2` `.d.ts` Skeleton Cache**: Compacts `node_modules/**/*.d.ts` once into binary skeletons in `.angular/cache/ngrs-cache.bin`, eliminating repetitive library parsing on subsequent runs and sibling monorepo targets.
3. **Single Bulk N-API Crossing (`getAllEmittedModules`) & Overlapped TCB**: Bundlers fetch all emitted JS modules in a single FFI call while `startDeferredTypecheck()` verifies template types in parallel on a separate 64 MiB Rust thread.
4. **Resource-Only Incremental Rebuilds (`2.04 ms`)**: Editing an external `.html` or `.scss` file skips TypeScript program recreation entirely — re-running only `TemplatePipeline` + `grass_compiler` for the owning component and serving a surgical `ɵɵreplaceMetadata` HMR module.

---

## Reproducing All Benchmarks Locally

All benchmark generators and runners live in `benchmarks/` with zero hidden fixtures:

```bash
# 1. Build release-optimized Rust CLI & N-API addon (lto = "fat")
npm install
cargo build --release -p ngrs
npm run build:napi

# 2. Install isolated official @angular/build + Babel baseline in benchmarks/
npm --prefix benchmarks install --no-package-lock

# 3. Quick verification pass (Suites 1–4) or full multi-iteration run (-> benchmarks/results.json)
node benchmarks/run-benchmarks.mjs --quick
node benchmarks/run-benchmarks.mjs

# 4. Enterprise Standalone (2,000 cmps), NgModule (620 cmps) & Material (600 cmps) suites
BENCH_COMPONENTS=2000 node benchmarks/bench-dev-and-build.mjs
node benchmarks/bench-ngmodule.mjs
node benchmarks/bench-material-enterprise.mjs

# 5. Unit-Test runner benchmark (Official Vitest vs @ngrs Vitest vs @ngrs Bun)
BENCH_UNIT_COMPONENTS=50 node benchmarks/bench-unit-test.mjs
```
