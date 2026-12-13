# `@ngrs/vite`

[![npm version](https://img.shields.io/npm/v/@ngrs/vite.svg)](https://www.npmjs.com/package/@ngrs/vite)
[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev/packages/vite)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

**Native Rust Angular compiler, Component HMR, SCSS preprocessor & Partial-Ivy linker plugin for Vite 8 (Rolldown) and Vitest** — powered by [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) (`tsrs` + Rust `ngtsc` + Rust Ivy Linker + native `grass` SCSS).

- **11×–20.6× faster** Angular AOT builds than `@angular/build` / `@analogjs/vite-plugin-angular`
- **30–180ms** Angular Component HMR on `.html`, `.scss`, and `.ts` edits
- **Zero Babel / Zero `sass` required** — native multi-core Rust Ivy linking and SCSS compilation
- First-class **Vitest** testing plugin (`@ngrs/vite/testing`) with `happy-dom` or `jsdom` and V8 coverage

---

## Install

```bash
npm install -D @ngrs/vite vite@^8.3.8
```

---

## Usage with Vite (`vite.config.ts`)

```ts
import { defineConfig } from 'vite';
import { angular } from '@ngrs/vite';

export default defineConfig({
  plugins: [
    angular({
      tsconfig: 'tsconfig.app.json',
      inlineStyleLanguage: 'scss',
      hmr: true,
      typeCheck: true, // true | false
      fast: false,     // enable tsrs lazy .d.ts + FENNEL locality
    }),
  ],
});
```

---

## Usage with Vitest (`vitest.config.mts`)

```ts
import { defineConfig } from 'vitest/config';
import { angularTesting } from '@ngrs/vite/testing';

export default defineConfig({
  plugins: [
    angularTesting({
      tsconfig: 'tsconfig.spec.json',
      inlineStyleLanguage: 'scss',
    }),
  ],
});
```

Run tests with:

```bash
npx vitest run
```

### Turbo `TestBed` & Zero-JIT `shallowComponent()`

`@ngrs/vite/testing` automatically installs **Turbo `TestBed`** (`2.3×–2.6×` faster NgModule & Standalone `TestBed` execution via zero-`eval` `TurboCompilerFacade`, WeakMap reflection caching, static dependency graph memoization, and NgModule `TView` preservation) plus the `shallowComponent()` helper (**7.6× faster** than `TestBed.overrideComponent` with zero `@angular/compiler` JIT):

```ts
import { TestBed } from '@angular/core/testing';
import { shallowComponent } from '@ngrs/vite/testing';
import { DashboardComponent } from './dashboard.component';

it('renders DashboardComponent shallowly without JIT recompilation', () => {
  shallowComponent(DashboardComponent, {
    replace: [[HeavyChartComponent, StubChartComponent]],
  });
  const fixture = TestBed.createComponent(DashboardComponent);
  fixture.detectChanges();
});
```

---

## Key Features

- **Full AOT + Strict Template Type-Checking** powered by Rust `ngrs_ngtsc` + `tsrs`
- **Native Rust Partial-Ivy Linker** (`createRolldownLinkerPlugin`) for `@angular/*`, `@angular/material`, PrimeNG, NgRx, and third-party APF libraries — **100×+ faster than Babel**
- **Native Rust SCSS Compilation** (`grass_compiler`) with persistent disk caching (`.angular/cache/ngrs-sass-v1`), `@use` / `@forward`, `includePaths`, and `node_modules` resolution
- **Angular Component HMR** (`angular:component-update`) with zero full-page reload on template & style edits
- **Vitest TestBed Support**: automatic `TestBed` setup, `happy-dom` / `jsdom` detection, circular `NgModule` support, and V8 coverage parity

---

## Performance Snapshot (Angular 21, 600–2,000 Components)

| Benchmark | `@angular/build` | **`@ngrs` (Rust + Vite 8)** | Speedup |
|---|---:|---:|---:|
| 620-comp NgModule Prod Build (Warm) | 9.42s | **0.46s** | **20.6×** |
| 2,000-comp Standalone Prod Build (Warm) | 16.97s | **0.86s** | **19.8×** |
| 600-comp Angular Material Prod Build (Warm) | 15.46s | **1.13s** | **13.7×** |
| Dev-Server HMR (`.html` edit) | 6.65s–13.55s | **31ms–180ms** | **75×–347×** |

---

### Storybook (`@ngrs/vite/storybook`)

```ts
// .storybook/main.ts
import { withNgrsStorybook } from '@ngrs/vite/storybook';

export default {
  framework: '@storybook/angular',
  viteFinal: (config) => withNgrsStorybook(config, { tsconfig: '.storybook/tsconfig.json' }),
};
```

---

## Ecosystem

- [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) — Drop-in `@angular/build` replacement for Angular CLI (`ng add @ngrs/build`)
- [`@ngrs/bun`](https://www.npmjs.com/package/@ngrs/bun) — Native Bun bundler, isolated parallel `bun test` runner & `Bun.serve` SSR
- [`@ngrs/module-federation`](https://www.npmjs.com/package/@ngrs/module-federation) — Zero-Webpack Native Federation (ESM + Import Maps) Micro Frontends for Angular CLI & Nx
- [`@ngrs/nx`](https://www.npmjs.com/package/@ngrs/nx) — First-class Nx monorepo plugin & executors (`npx nx add @ngrs/nx`)
- [`@ngrs/language-server`](https://www.npmjs.com/package/@ngrs/language-server) — 100% Rust Angular Language Server (`ngrs-lsp`)
- [`@ngrs/lint`](https://www.npmjs.com/package/@ngrs/lint) — Native Rust Angular template & TypeScript linter
- [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) — Native Rust N-API compiler, Ivy linker & Sass bindings

Full documentation & benchmarks: [github.com/truonglv95/ngrs](https://github.com/truonglv95/ngrs)
