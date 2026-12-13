# `@ngrs/build`

[![npm version](https://img.shields.io/npm/v/@ngrs/build.svg)](https://www.npmjs.com/package/@ngrs/build)
[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev/packages/build)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

**100% Rust-powered Angular CLI Builder & Dev-Server** — a drop-in 1:1 replacement for `@angular/build` (`application`, `browser-esbuild`, `browser`, `dev-server`, `unit-test` with Vitest, and `extract-i18n`), powered by [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) (`tsrs` + Rust `ngtsc` + Rust Ivy Linker + native `grass` SCSS) and **Vite 8 (Rolldown + Oxc + LightningCSS)**.

- **11×–20.6× faster** Angular production builds (`ng build`)
- **6×–12× faster** dev-server startup (`ng serve`) with **30–180ms** component HMR
- **40%–73% lower Peak RSS memory** than `@angular/build`
- **Zero Rust toolchain required** — prebuilt native binaries for macOS, Linux, and Windows
- Works with both **Standalone Components** and **NgModule / Angular Material** enterprise apps

---

## Quick Setup (1 Command)

```bash
ng add @ngrs/build
```

Or install manually and run the migration CLI:

```bash
npm install -D @ngrs/build vite@^8.3.8
npx ngrs init
```

Then run your standard Angular CLI commands — zero workflow changes:

```bash
ng build
ng serve
ng test
ng extract-i18n
```

Or invoke the built-in `ngrs` CLI directly:

```bash
npx ngrs new my-app --ssr --zoneless --style scss --bun
npx ngrs g component features/orders
npx ngrs build
npx ngrs serve
npx ngrs test
npx ngrs lint --fix
npx ngrs migrate all --dry-run
npx ngrs lsp --stdio
```

---

## Real-World Benchmarks (`@ngrs/build` vs `@angular/build`)

Measured on Apple Silicon (clean subprocesses, `/usr/bin/time -l` kernel Peak RSS, Angular 21, `strictTemplates: true`):

### Production Build (`ng build --configuration production`)

| Benchmark Project | `@angular/build` (Warm) | **`@ngrs/build` (Warm)** | Speedup | Peak RSS (`ng` → **`ngrs`**) |
|---|---:|---:|---:|---:|
| **NgModule Enterprise** (620 comps, `SharedModule`, `ReactiveForms`, `RxJS`, SCSS) | 9.42s | **0.46s** | **20.6×** | 2,023 → **563 MiB** *(-72%)* |
| **Standalone Mega-Enterprise** (2,000 comps, 200 lazy routes, ~260k LOC) | 16.97s | **0.86s** | **19.8×** | 1,736 → **1,046 MiB** *(-40%)* |
| **Angular Material Enterprise** (600 comps, 19 `@angular/material` modules, M3 SCSS, `moment`, `lodash`) | 15.46s | **1.13s** | **13.7×** | 2,690 → **915 MiB** *(-66%)* |

### Dev-Server (`ng serve`) & Component HMR

| Benchmark Project | `@angular/build` Ready | **`@ngrs/build` Ready** | HMR Edit (`ng` → **`ngrs`**) | Peak RSS (`ng` → **`ngrs`**) |
|---|---:|---:|---:|---:|
| **NgModule Enterprise** (620 comps) | 9.36s | **1.33s–1.81s** *(5.2×–7.0×)* | 6.65s → **38ms** *(175×)* | 1,907 → **1,109 MiB** *(-42%)* |
| **Standalone Mega-Enterprise** (2,000 comps) | 19.89s | **1.63s–1.87s** *(10.6×–12.2×)* | 13.55s → **180ms** *(75×)* | 2,649 → **1,815 MiB** *(-31%)* |
| **Angular Material Enterprise** (600 comps) | 13.79s | **1.70s–1.98s** *(7.0×–8.1×)* | 10.77s → **31ms** *(347×)* | 2,671 → **1,605 MiB** *(-40%)* |

---

## Performance & Memory Tuning Options

Configure in `angular.json` under `architect.build.options` or `architect.serve.options`, or via environment variables:

```json
{
  "serve": {
    "builder": "@ngrs/build:dev-server",
    "options": {
      "typeCheck": true,
      "fast": false,
      "checkers": 2,
      "maxMemory": "4G",
      "bundle": true,
      "prebundle": { "include": ["lodash", "moment"] }
    }
  }
}
```

| Option | Env Variable | Values / Default | Description |
|---|---|---|---|
| `typeCheck` | `NGRS_TYPECHECK` | `true` *(default)* \| `"async"` \| `false` | `true`: full blocking typecheck (`@angular/build` parity); `"async"`: non-blocking background check after server listen; `false`: skip `.ngtypecheck.ts` for max speed |
| `fast` | `NGRS_FAST=1` | `boolean` *(default `false`)* | Enables `tsrs` fast mode (lazy `.d.ts` member parsing + FENNEL locality checker scheduling) |
| `checkers` | `NGRS_CHECKERS` | `number` *(default `2` dev / `4` prod)* | Parallel `tsrs` type-checkers count |
| `maxMemory` | `NGRS_MAX_MEMORY` | `string` *(e.g. `"4G"`, `"6G"`, off by default)* | Target process RSS cap for `tsrs` checker arena recycling |
| `bundle` | — | `boolean` *(default `true`)* | In-memory Rolldown chunk bundling in dev-server (eliminates browser HTTP waterfall) |
| — | `NGRS_TIMING=1` | `1` | Prints exact per-phase build/serve timing breakdown (`open`, `rolldownScan`, `ivyLinker`, `rolldownRenderMinify`, `typecheckTailWait`, `rss`) |

---

## Supported Builders

- `@ngrs/build:application` — Production & development builds (Vite 8 Rolldown + Oxc + LightningCSS or `"bundler": "bun"`, `@angular/ssr` manifests, dynamic `getPrerenderParams` + `appShell`, Google/Adobe Fonts CSS inlining, PWA `serviceWorker`, `.xlf`/`.xlf2`/`.xmb`/`.json`/`.arb` `localize`, `webWorkerTsConfig`)
- `@ngrs/build:browser-esbuild` / `@ngrs/build:browser` — Legacy builder aliases
- `@ngrs/build:dev-server` — Vite 8 dev-server with in-memory Rolldown app bundling, Live Dev-Server SSR, Component HMR, proxy, SSL, and live diagnostics
- `@ngrs/build:ng-packagr` — APF Angular library builder (`ng-package.json` + secondary entry points + `--watch` + `.d.ts` + FESM2022)
- `@ngrs/build:unit-test` — Vitest (`happy-dom`, `jsdom`, or Browser Mode) & Bun (`"runner": "bun"` `--parallel --isolate`) with **Turbo `TestBed`** (`2.2×–10.9×` faster `TestBed` + `shallowComponent()`) and V8 coverage
- `@ngrs/build:extract-i18n` — Native Rust XLIFF / XLIFF2 / XMB / JSON / ARB extractor

---

## Ecosystem

- [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) — Angular CLI builders & `ngrs` CLI
- [`@ngrs/bun`](https://www.npmjs.com/package/@ngrs/bun) — Native Bun bundler, parallel `bun test` runner & `Bun.serve` SSR
- [`@ngrs/module-federation`](https://www.npmjs.com/package/@ngrs/module-federation) — Zero-Webpack Native Federation (ESM + Import Maps) Micro Frontends for Angular CLI & Nx
- [`@ngrs/nx`](https://www.npmjs.com/package/@ngrs/nx) — First-class Nx monorepo plugin, executors & generators
- [`@ngrs/vite`](https://www.npmjs.com/package/@ngrs/vite) — Standalone Vite 8 & Vitest plugins
- [`@ngrs/language-server`](https://www.npmjs.com/package/@ngrs/language-server) — 100% Rust Angular Language Server (`ngrs-lsp`)
- [`@ngrs/lint`](https://www.npmjs.com/package/@ngrs/lint) — Native Rust Angular template & TypeScript linter
- [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) — Native Rust N-API compiler, Ivy linker & Sass bindings

Full documentation & benchmarks: [github.com/truonglv95/ngrs](https://github.com/truonglv95/ngrs)
