# `@ngrs/nx`

[![npm version](https://img.shields.io/npm/v/@ngrs/nx.svg)](https://www.npmjs.com/package/@ngrs/nx)
[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev/packages/nx)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

**First-class Nx Monorepo plugin, executors, and generators for Angular**, powered by 100% Rust [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) (`tsrs` + Rust `ngtsc` + Rust Ivy Linker + native `grass` SCSS) and **Vite 8 (Rolldown + Oxc + LightningCSS)**.

- **11×–20.6× faster** Angular app & library builds (`nx build`, `nx affected -t build`)
- **6×–12× faster** `nx serve` startup with **30–180ms** Component HMR
- **40%–73% lower Peak RSS memory** — ideal for large Nx monorepos and CI runners
- Full **APF library packaging** (`@ngrs/nx:package`) with secondary entry points
- Native **Nx `createNodesV2` plugin** for automatic `cache: true` and `outputs` inference

---

## Quick Setup (1 Command)

```bash
# Option A: Standard Nx CLI
npx nx add @ngrs/nx

# Option B: Direct zero-prompt CLI (works offline / behind corporate proxies)
npm install -D @ngrs/nx vite@^8.3.8
npx ngrs-nx init
```

Then run your standard Nx commands as usual:

```bash
npx nx build my-app
npx nx serve my-app
npx nx test my-app
npx nx affected -t build,test
```

---

## What `init` Configures Automatically

While preserving JSONC comments and existing `jsdom` or `happy-dom` setups:

- Installs `@ngrs/nx` and `vite@^8.3.8` in workspace `devDependencies`.
- Registers `@ngrs/nx/plugin` (`createNodesV2`) in `nx.json` for automatic `cache: true` and `outputs` inference.
- Migrates `nx.json` `targetDefaults` and all Angular `apps/**/project.json` + `libs/**/project.json` targets (`application`, `browser-esbuild`, `browser`, `dev-server`, `unit-test`, `extract-i18n`, `package`) with `{projectRoot}`, `{workspaceRoot}`, and `{projectName}` token support.

### Optional Generator Flags & Workspace Scaffolding

```bash
npx nx g @ngrs/nx:init --project my-app      # Migrate a single Nx project
npx nx g @ngrs/nx:init --migrate-karma       # Migrate Karma targets to @ngrs/nx:unit-test
npx nx g @ngrs/nx:init --migrate-jest        # Migrate Jest targets to @ngrs/nx:unit-test
npx nx g @ngrs/nx:init --migrate-lint        # Migrate ESLint targets to @ngrs/lint:lint
npx nx g @ngrs/nx:init --bun                 # Configure Bun bundler & test runner (@ngrs/bun)
npx nx g @ngrs/nx:init --no-plugin           # Skip adding @ngrs/nx/plugin to nx.json

# Scaffold new Nx Angular applications, libraries, and Native Federation MFEs
npx nx g @ngrs/nx:application shop --ssr --style scss --bun
npx nx g @ngrs/nx:library shared-ui --buildable
npx nx g @ngrs/nx:host shell --remotes orders,billing
npx nx g @ngrs/nx:remote checkout --host shell --port 4203
```

---

## Available Executors

| Executor | Replaces | Description |
|---|---|---|
| `@ngrs/nx:application` | `@angular/build:application`, `@nx/angular:application` | Direct native Rust Rolldown + `ngrs` AOT production & dev builds |
| `@ngrs/nx:dev-server` | `@angular/build:dev-server`, `@nx/angular:dev-server` | Vite 8 dev-server with in-memory Rolldown bundling & Component HMR |
| `@ngrs/nx:unit-test` | `@angular/build:unit-test`, `@nx/jest:jest` | Vitest + `happy-dom` / `jsdom` with V8 coverage |
| `@ngrs/nx:package` | `@nx/angular:package`, `@nx/angular:ng-packagr-lite` | Fast Rust APF library builds with secondary entry points |
| `@ngrs/nx:extract-i18n` | `@angular/build:extract-i18n` | Native Rust i18n message extraction |
| `@ngrs/nx:browser` / `browser-esbuild` | Legacy browser builders | Drop-in compatibility aliases |

---

## Real-World Benchmarks (`@ngrs` vs `@angular/build`)

| Benchmark Project | `@angular/build` (Warm) | **`@ngrs` (Warm)** | Speedup | Peak RSS (`ng` → **`ngrs`**) |
|---|---:|---:|---:|---:|
| **NgModule Enterprise** (620 comps, `SharedModule`, `ReactiveForms`, `RxJS`, SCSS) | 9.42s | **0.46s** | **20.6×** | 2,023 → **563 MiB** *(-72%)* |
| **Standalone Mega-Enterprise** (2,000 comps, 200 lazy routes) | 16.97s | **0.86s** | **19.8×** | 1,736 → **1,046 MiB** *(-40%)* |
| **Angular Material Enterprise** (600 comps, 19 Material modules, M3 SCSS, `moment`, `lodash`) | 15.46s | **1.13s** | **13.7×** | 2,690 → **915 MiB** *(-66%)* |

---

## Ecosystem

- [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) — Angular CLI builders (`ng add @ngrs/build`)
- [`@ngrs/bun`](https://www.npmjs.com/package/@ngrs/bun) — Native Bun bundler, parallel `bun test` runner & `Bun.serve` SSR
- [`@ngrs/module-federation`](https://www.npmjs.com/package/@ngrs/module-federation) — Zero-Webpack Native Federation (ESM + Import Maps) Micro Frontends for Angular CLI & Nx
- [`@ngrs/vite`](https://www.npmjs.com/package/@ngrs/vite) — Vite 8 & Vitest plugins
- [`@ngrs/language-server`](https://www.npmjs.com/package/@ngrs/language-server) — 100% Rust Angular Language Server (`ngrs-lsp`)
- [`@ngrs/lint`](https://www.npmjs.com/package/@ngrs/lint) — Native Rust Angular template & TypeScript linter
- [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) — Native Rust N-API compiler, Ivy linker & Sass bindings

Full documentation & benchmarks: [github.com/truonglv95/ngrs](https://github.com/truonglv95/ngrs)
