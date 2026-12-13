# @ngrs/module-federation

[![npm version](https://img.shields.io/npm/v/@ngrs/module-federation.svg)](https://www.npmjs.com/package/@ngrs/module-federation)
[![license](https://img.shields.io/npm/l/@ngrs/module-federation.svg)](https://github.com/truonglv95/ngrs/blob/main/LICENSE)
[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev/packages/module-federation)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

**Zero-Webpack, Rust-native Micro Frontends (Native Federation) for Angular 17–22 powered by `@ngrs/compiler`, `@ngrs/build`, Vite 8 (Rolldown), and Browser Import Maps.**

`@ngrs/module-federation` brings **Native Federation** (ESM + `<script type="importmap">` + `remoteEntry.json`) directly to the `@ngrs/*` ecosystem — giving you 10–30× faster builds and sub-second dev servers for Angular Micro Frontends without touching Webpack.

- **100% Native ESM & Browser Import Maps** — zero Webpack runtime, zero Module Federation container boilerplate.
- **Rust Ivy Linker + Rolldown Shared Bundling** — pre-bundles shared Angular packages & secondary entry points (`@angular/core`, `@angular/common/http`, `@angular/material/*`, `rxjs/operators`) in milliseconds with a workspace-wide disk cache (`.angular/cache/ngrs-federation/`).
- **1:1 `remoteEntry.json` Compatibility** — wire-compatible with `@angular-architects/native-federation` so `@ngrs` Hosts and Remotes interoperate seamlessly with existing Native Federation apps.
- **Tiny Zero-Dependency Runtime (~2.5 KB)** — automatic semver singleton negotiation, `strictVersion` checks, and `importmap.scopes` isolation for non-singleton packages.
- **One-Command Scaffolding** — `npx ngrs-mf init` automatically generates `federation.config.mjs`, splits `src/main.ts` -> `src/bootstrap.ts`, and updates `angular.json` while preserving JSONC comments.

---

## Installation

```bash
npm install -D @ngrs/module-federation @ngrs/build @ngrs/compiler
```

---

## Quick Start (60 Seconds)

### 1. Initialize a Remote (MFE) or Host (Shell)

```bash
# CLI (works on both angular.json and Nx project.json)
npx ngrs-mf init --type remote --port 4201
npx ngrs-mf init --type shell --port 4200 --remotes mfe-orders=http://localhost:4201/remoteEntry.json

# Or Angular CLI schematic:
ng add @ngrs/module-federation --type=remote --port=4201

# Or Nx generator:
nx g @ngrs/module-federation:init --project=mfe-orders --type=remote --port=4201
```

This creates:
- `federation.config.mjs`
- `public/federation.manifest.json` (for Host / Shell apps)
- `src/bootstrap.ts` (your original `src/main.ts`)
- `src/main.ts` (async `initFederation(...)` -> `import('./bootstrap')`)
- Updates `angular.json` or Nx `project.json` to use `@ngrs/module-federation:build` and `@ngrs/module-federation:dev-server` while preserving JSONC comments.

### 2. Configure the Remote (`federation.config.mjs`)

```js
import { withNativeFederation, shareAll } from '@ngrs/module-federation/config';

export default withNativeFederation({
  name: 'mfe-orders',

  exposes: {
    './Routes': './src/app/orders.routes.ts',
    './Widget': './src/app/order-widget.component.ts',
  },

  shared: {
    ...shareAll({
      singleton: true,
      strictVersion: true,
      requiredVersion: 'auto',
    }),
  },

  skip: [
    'rxjs/ajax',
    'rxjs/fetch',
    'rxjs/testing',
    'rxjs/webSocket',
  ],
});
```

### 3. Bootstrap the Host (`src/main.ts`)

```ts
import { initFederation } from '@ngrs/module-federation/runtime';

initFederation({
  'mfe-orders': 'http://localhost:4201/remoteEntry.json',
})
  .catch((err) => console.error('Federation init failed:', err))
  .then(() => import('./bootstrap'))
  .catch((err) => console.error(err));
```

Or load a dynamic JSON manifest (`public/federation.manifest.json`) for environment-specific URLs:

```ts
initFederation('/federation.manifest.json')
  .then(() => import('./bootstrap'));
```

### 4. Lazy-Load Remote Routes or Standalone Components

```ts
import { Routes } from '@angular/router';
import { loadRemoteModule } from '@ngrs/module-federation/runtime';

export const routes: Routes = [
  {
    path: 'orders',
    loadChildren: () =>
      loadRemoteModule({
        remoteName: 'mfe-orders',
        exposedModule: './Routes',
      }).then((m) => m.ORDERS_ROUTES),
  },
  {
    path: 'widget',
    loadComponent: () =>
      loadRemoteModule('mfe-orders', './Widget').then((m) => m.OrderWidgetComponent),
  },
];
```

### 5. Run Dev Server & Production Build

```bash
# Serve Remote (port 4201) with live CORS, /remoteEntry.json, /@ngrs/shared/* & /@ngrs/exposed/*
ng serve mfe-orders

# Serve Host (port 4200)
ng serve shell

# Production build (emits dist/<app>/browser/remoteEntry.json + shared ESM + exposed chunks)
ng build mfe-orders
```

---

## Nx Monorepo & Shared Workspace Libraries (Opt-In Singletons)

In an **Nx Monorepo**, internal libraries (`@myorg/core`, `@myorg/auth`, `@myorg/ui`) live in `tsconfig.base.json#compilerOptions.paths` (including wildcard mappings like `"@myorg/*": ["libs/*/src/index.ts"]`) rather than `package.json` / `node_modules`.

To keep initial bundle sizes small and preserve tree-shaking for feature libraries, declare **only the core/auth singleton libraries** you want to share directly inside `shared`:

```js
// apps/mfe-orders/federation.config.mjs
import { withNativeFederation, shareAll } from '@ngrs/module-federation/config';

export default withNativeFederation({
  name: 'mfe-orders',
  exposes: {
    './Routes': './src/app/orders.routes.ts',
  },
  shared: {
    ...shareAll({ singleton: true, strictVersion: true, requiredVersion: 'auto' }),
    // Explicitly share ONLY singleton Nx workspace libs (works with exact OR wildcard tsconfig paths!)
    '@myorg/core': { singleton: true },
    '@myorg/auth': { singleton: true },
  },
  features: {
    // Optional: skip bundling npm shared packages that this app never imports
    ignoreUnusedDeps: true,
  },
});
```

How it works:
- **Zero wasted work**: `@ngrs/module-federation` resolves **only** the Nx libraries you declare in `shared` (or `sharedMappings: ['@myorg/core/*']`) against `tsconfig.base.json#paths`, leaving all other feature libraries to be tree-shaken normally.
- **Rust AOT + Bounded Parallel Bundling**: Each shared Nx TS library is compiled directly by **`@ngrs/compiler` (Rust AOT)** and bundled with **Rolldown** + async Rust Ivy Linker (`linkFileAsync`) using bounded concurrency.
- **Zero Duplication**: Cross-dependencies between shared libs (e.g., `@myorg/ui` importing `AuthService` from `@myorg/auth` and `@angular/core`) are **automatically externalized** — guaranteeing a single Angular DI / Signal instance across Shell, Remotes, and shared libraries in both dev and production.
- **Lazy On-Demand Dev Server**: In `ng serve` / `nx serve`, `/remoteEntry.json` is ready in `< 2ms`; shared packages are bundled lazily on first HTTP request with disk caching, and editing any file in `libs/auth/**` automatically rebuilds `/@ngrs/shared/myorg_auth.js` on-the-fly with zero server restarts.
- **Nx Computation Caching**: `@ngrs/nx`'s `createNodesV2` plugin automatically infers `cache: true` and `outputs` for `@ngrs/module-federation:build` targets.

---

## `angular.json` Builders & Nx `project.json` Executors

| Builder / Executor | Description |
| --- | --- |
| `@ngrs/module-federation:build` | Builds the Angular app with `@ngrs/build` (externalizing all `shared` npm packages & Nx `sharedMappings`), pre-bundles shared ESM modules with Rust AOT/Ivy Linker + Rolldown, compiles `exposes` entries, and emits `remoteEntry.json`. |
| `@ngrs/module-federation:dev-server` | Starts the `@ngrs/build` Vite 8 dev server with full cross-origin CORS headers, live `/remoteEntry.json`, `/@ngrs/shared/*` (with live on-demand rebuild for Nx workspace libs), and `/@ngrs/exposed/*`. |

---

## API Reference

### Config (`@ngrs/module-federation/config`)

- **`withNativeFederation(config)`**: Defines `{ name, exposes, shared, skip, features }`.
- **`shareAll({ singleton, strictVersion, requiredVersion, includeSecondaries })`**: Automatically shares all `dependencies` in `package.json` plus their Angular secondary entry points (e.g., `@angular/common/http`, `@angular/material/table`, `rxjs/operators`).
- **`share({ [pkg]: { singleton, strictVersion, requiredVersion } })`**: Explicitly share specific packages.

### Runtime (`@ngrs/module-federation/runtime`)

- **`initFederation(manifestUrlOrRemotes, options?)`**: Fault-tolerantly fetches Host + Remote `remoteEntry.json` manifests via `Promise.allSettled` (optional `timeoutMs`), negotiates singleton versions, isolates non-singleton conflicts into `importmap.scopes`, and injects `<script type="importmap">` (or stages remote HTTP ESM modules onto disk automatically during **Node.js / Bun SSR**!). In dev mode, automatically subscribes to each remote's cross-origin SSE stream (`/@ngrs/mf-hmr`) for live MFE Component HMR (`mfe-hmr`) or soft re-mounting.
- **`loadRemoteModule({ remoteName, exposedModule, remoteEntry?, fallback? })`** or **`loadRemoteModule(remoteName, exposedModule)`**: Dynamically imports an exposed remote ESM module via native `import()`, returning `fallback` gracefully if an offline remote failed during `initFederation`.
- **`getFederationHealth()` / `getFederationState()` / `resetFederationState()`**: Inspect live remote health (`online` vs `degraded`/`offline` remotes) or reset runtime federation state in unit tests.

---

## Ecosystem

- [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) — Drop-in `@angular/build` replacement for Angular CLI (`ng add @ngrs/build`)
- [`@ngrs/bun`](https://www.npmjs.com/package/@ngrs/bun) — Native Bun bundler, parallel `bun test` runner & `Bun.serve` SSR
- [`@ngrs/nx`](https://www.npmjs.com/package/@ngrs/nx) — First-class Nx monorepo plugin, executors & generators (`npx nx add @ngrs/nx`)
- [`@ngrs/vite`](https://www.npmjs.com/package/@ngrs/vite) — Standalone Vite 8 & Vitest plugins
- [`@ngrs/language-server`](https://www.npmjs.com/package/@ngrs/language-server) — 100% Rust Angular Language Server (`ngrs-lsp`)
- [`@ngrs/lint`](https://www.npmjs.com/package/@ngrs/lint) — Native Rust Angular template & TypeScript linter
- [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) — Native Rust N-API compiler, Ivy linker & Sass bindings

---

## License

MIT © [truonglv95](https://github.com/truonglv95/ngrs)
