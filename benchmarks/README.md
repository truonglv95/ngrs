# `ngrs` Real-World Performance Benchmark Suite

Head-to-head, apples-to-apples performance benchmarks comparing **`ngrs`** (100% Rust Angular compiler + `tsrs` + pure-Rust `grass_compiler` Sass + native Rust Ivy Linker + Vite 8 Rolldown + Oxc + LightningCSS) against the **official TypeScript Angular toolchain** (`@angular/compiler-cli` + `typescript` + `@babel/core` Linker + `sass` + `@angular/build`).

All official Angular baseline packages (`@angular/core`, `@angular/common`, `@angular/router`, `@angular/forms`, `@angular/platform-browser`, `@angular/compiler`, `@angular/compiler-cli`, `@angular/build`, `@babel/core`, `typescript`, `rxjs`, `zone.js`, `sass`) are isolated inside `benchmarks/package.json` (`private: true`, outside root npm workspaces) so the root workspace remains dependency-free of `@babel/core` and TypeScript compiler toolchains.

---

## Benchmark Suites

[`run-benchmarks.mjs`](./run-benchmarks.mjs) runs four end-to-end suites on identical generated inputs with `strict: true`, `strictTemplates: true`, `strictInjectionParameters: true`, and `strictInputAccessModifiers: true`:

1. **Suite 1 — Full AOT Compilation + Strict Template Type-Checking (`ngrs -p` vs `ngc -p`)**
   - Compiles realistic standalone Angular 21 applications importing published `@angular/core` & `@angular/common` `.d.ts` files (`input()`, `output()`, `signal()`, `computed()`, `inject()`, `@if`, `@for`, `@switch`, `@defer (on viewport)`, custom pipes, host-bound attribute directives, external `.html` templates, and `.css` component styles), emitting both `.js` and `.d.ts` files:
     - **Small App**: 25 components (~3,255 lines of `.ts` / `.html` / `.css`)
     - **Medium App**: 150 components across 15 feature areas (~19,469 lines)
     - **Large Enterprise App**: 500 components across 50 feature areas (~64,864 lines)
     - **Enterprise App**: 1,000 components across 100 feature areas (~129,714 lines)
   - Measures clean subprocess wall-clock time (ms) and kernel-reported Peak RSS (MiB via `/usr/bin/time -l` on macOS).

2. **Suite 2 — Partial Ivy Library Linking (`@ngrs/compiler` vs `@babel/core` + `@angular/compiler-cli/linker/babel`)**
   - Scans and links all 40 official FESM2022 `.mjs` bundles (1.89 MiB total; 21 matching `needsLinking`, 20 containing `ɵɵngDeclare*` partial declarations) across `@angular/{core,common,router,forms,platform-browser}` using both multi-core Rayon `linkFiles` and single-core `linkFile`:
     - **Case 2A**: `sourceMapping: false`
     - **Case 2B**: `sourceMapping: true` (full 2-hop `.mjs.map -> 273 .ts` source-map flattening)
   - Verifies zero errors, flattened TypeScript `sources`, and zero unlinked `ɵɵngDeclare*` calls in both outputs.

3. **Suite 3 — Incremental Rebuild Latency (150-Component Medium App — In-Memory Dev Loop)**
   - Compares stateful `@ngrs/compiler` `NgrsProgram` (`open` + `rebuild([changedFile])`) against official `@angular/compiler-cli` `NgtscProgram` incremental reuse (`new NgtscProgram(rootNames, options, host, prevProgram)`):
     - **Case 3A**: Single component `.html` template edit
     - **Case 3B**: Single component `.ts` class edit

4. **Suite 4 — Full Production Application Build (`@ngrs/build` vs `@angular/build`)**
   - Builds two realistic Angular CLI (`angular.json`) production applications (`bootstrapApplication`, `provideRouter` with lazy-loaded feature routes, global `styles.scss`, component style encapsulation, asset copying, production tree-shaking, code-splitting, JS/CSS minification, and Brotli estimated transfer size calculation):
     - **Case 4A (`prod-100-css`)**: 100-component Angular CLI app (`13,029` lines across 10 lazy routes with `.css` component styles)
     - **Case 4B (`prod-250-scss`)**: 250-`.scss` component Angular CLI app (`32,492` lines across 25 lazy routes with shared `src/styles/_tokens.scss` `@use` partials and `@mixin`s)
     - **`@ngrs/build` (Cold & Warm `.angular/cache/ngrs-linker`)**: Rust `ngrs` AOT (`NgrsProgram.openAsync` one-shot fast path) + `grass_compiler` Sass (with shared thread-safe FS cache) + native Rust Ivy Linker + direct native Rust Rolldown + Oxc + LightningCSS
     - **`@angular/build`**: TypeScript `ngtsc` AOT + `sass` + `@babel/core` Linker + `esbuild`
   - Measures clean subprocess wall-clock build time (ms), Peak RSS memory (MiB), and emitted `dist/.../browser` JS/CSS raw & gzipped bundle sizes (kB).

---

## Reproducing the Benchmarks

### 1. Build Release-Optimized Native Binaries (`opt-level = 3`, `lto = "fat"`)

From the repository root:

```bash
npm install
cargo build --release -p ngrs
npm run build:napi
```

### 2. Install Isolated Angular Baseline Dependencies

```bash
npm --prefix benchmarks install --no-package-lock
```

### 3. Run the Suite

```bash
# Fast 1-iteration smoke/verification run across all 4 suites
node benchmarks/run-benchmarks.mjs --quick

# Full benchmark run (warmup + 5–10 measured iterations; writes benchmarks/results.json)
node benchmarks/run-benchmarks.mjs
```

Machine-readable results (system specs, tool versions, per-iteration samples, median/min/max latencies, Peak RSS MiB, and bundle sizes) are written to [`results.json`](./results.json).
