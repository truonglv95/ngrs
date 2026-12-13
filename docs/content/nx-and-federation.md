---
title: Nx & Native Federation
section: Integrations
order: 8
description: Complete configuration, executor, generator, and runtime API reference for @ngrs/nx monorepos and @ngrs/module-federation Micro Frontends.
---

# Nx Monorepos & Native Federation

`ngrs` scales cleanly from single-project repositories to multi-hundred-project **Nx Monorepos** (`@ngrs/nx`) and **Zero-Webpack Micro Frontends** (`@ngrs/module-federation`).

---

## `@ngrs/nx` — Nx Monorepo Plugin

### One-Command Setup

```bash
npx nx add @ngrs/nx
# Or offline / zero-prompt CLI:
npx ngrs-nx init
```

Registers `@ngrs/nx/plugin` (`createNodesV2`) in `nx.json`, inferring `cache: true` and exact `outputs` for all Angular applications, libraries, and federated remotes while migrating `project.json` targets.

### Available `@ngrs/nx` Executors

| Executor | Replaces | Description |
| :--- | :--- | :--- |
| `@ngrs/nx:application` | `@nx/angular:application`, `@angular/build:application` | Production browser, SSR, and SSG builds via Rust `NgrsProgram` + Rolldown / Bun. |
| `@ngrs/nx:dev-server` | `@nx/angular:dev-server`, `@angular/build:dev-server` | Vite 8 or Bun dev-server with 30–180 ms Component HMR. |
| `@ngrs/nx:package` | `@nx/angular:package`, `@nx/angular:ng-packagr-lite` | Builds Angular libraries + secondary entry points into APF (`fesm2022` + `.d.ts`). |
| `@ngrs/nx:unit-test` | `@nx/jest:jest`, `@angular/build:unit-test` | Runs unit tests via Vitest or `bun test` with V8 coverage. |
| `@ngrs/nx:extract-i18n` | `@angular/build:extract-i18n` | Fast Rust i18n message extraction. |
| `@ngrs/nx:browser` / `browser-esbuild` | `@nx/angular:browser-esbuild` | Legacy browser schema compatibility facades. |

### Nx Generators & Flags

```bash
# Migrate existing Nx projects (with optional Karma/Jest/ESLint/Bun upgrades)
npx nx g @ngrs/nx:init --migrate-karma --migrate-jest --migrate-lint --bun

# Generate new standalone applications, buildable APF libraries, and MFE Hosts/Remotes
npx nx g @ngrs/nx:application shop --ssr --style scss --bun
npx nx g @ngrs/nx:library shared-ui --buildable
npx nx g @ngrs/nx:host shell --remotes orders,billing
npx nx g @ngrs/nx:remote checkout --host shell --port 4203
```

---

## `@ngrs/module-federation` — Zero-Webpack Native Federation

Implements **Native Federation** (100% standard ESM + `<script type="importmap">` + `remoteEntry.json`) wire-compatible with `@angular-architects/native-federation` — powered by Rust AOT, Rust Partial-Ivy Linker, and Rolldown.

### 1. Scaffolding (`ngrs-mf init`)

```bash
npx ngrs-mf init --type remote --port 4201
npx ngrs-mf init --type shell --port 4200 --remotes mfe-orders=http://localhost:4201/remoteEntry.json
```

### 2. Configuration API (`@ngrs/module-federation/config`)

```js
// federation.config.mjs
import { withNativeFederation, shareAll, share } from '@ngrs/module-federation/config';

export default withNativeFederation({
  name: 'mfe-orders',
  exposes: {
    './Routes': './src/app/orders.routes.ts',
    './OrderCard': './src/app/order-card.component.ts',
  },
  shared: {
    ...shareAll({
      singleton: true,
      strictVersion: true,
      requiredVersion: 'auto',
      includeSecondaries: true,
    }),
    // Opt-in Nx workspace singleton TS libraries (resolved from tsconfig.base.json#paths):
    ...share({
      '@myorg/auth': { singleton: true, strictVersion: true },
      '@myorg/core': { singleton: true },
    }),
  },
  skip: ['rxjs/ajax', 'rxjs/fetch', 'rxjs/testing', 'rxjs/webSocket'],
  features: {
    ignoreUnusedDeps: true,
  },
});
```

#### `withNativeFederation(config)` Parameters

| Property | Type | Description |
| :--- | :--- | :--- |
| `name` | `string` | Unique federated application/remote identifier emitted in `remoteEntry.json`. |
| `exposes` | `Record<string, string>` | Map of public exposed keys (`"./Routes"`) to local TypeScript entry files. |
| `shared` | `Record<string, SharedConfig>` | Shared npm packages and opt-in Nx `tsconfig.base.json#paths` workspace libraries. |
| `skip` | `string[] \| (pkg: string) => boolean` | Package names or secondary entry points excluded from `shareAll`. |
| `sharedMappings` | `string[]` | Explicit Nx workspace library names to share as singletons across Host and Remotes. |
| `features.ignoreUnusedDeps` | `boolean` | Skips bundling `package.json` dependencies that are never imported in the application graph. |

#### `SharedConfig` Properties (`share` & `shareAll`)

- `singleton?: boolean` (`true`) — Negotiates a single shared module instance across Host and all Remotes.
- `strictVersion?: boolean` (`true`) — Throws/warns when Host and Remote `requiredVersion` ranges are incompatible.
- `requiredVersion?: string` (`"auto"`) — Semver range read automatically from `package.json`.
- `includeSecondaries?: boolean` (`true`) — Automatically discovers APF secondary entry points (`@angular/common/http`, `@angular/material/*`).
- `eager?: boolean` (`false`) — Emits `<link rel="modulepreload">` hints for critical shared singletons.

---

### 3. Browser & SSR Runtime API (`@ngrs/module-federation/runtime`)

The zero-dependency runtime (~2.5 KB) handles fault-tolerant manifest loading, semver singleton negotiation, `importmap.scopes` isolation, **Node/Bun HTTP SSR staging**, and **live Cross-Origin Component HMR**:

```ts
// src/main.ts (Host / Shell)
import {
  initFederation,
  getFederationHealth,
} from '@ngrs/module-federation/runtime';

await initFederation('/federation.manifest.json', {
  timeoutMs: 4000,
  onRemoteUpdate: (event) => {
    console.info('Remote hot-updated:', event.remoteName, event.exposedModule);
  },
});

console.log('Federation health:', getFederationHealth());
await import('./bootstrap');
```

```ts
// src/app/app.routes.ts
import { Routes } from '@angular/router';
import { loadRemoteModule } from '@ngrs/module-federation/runtime';
import { OfflineFallbackComponent } from './offline-fallback.component';

export const routes: Routes = [
  {
    path: 'orders',
    loadChildren: () =>
      loadRemoteModule({
        remoteName: 'mfe-orders',
        exposedModule: './Routes',
        fallback: [],
      }).then((m) => m.ORDERS_ROUTES ?? m),
  },
  {
    path: 'card',
    loadComponent: () =>
      loadRemoteModule({
        remoteName: 'mfe-orders',
        exposedModule: './OrderCard',
        fallback: { OrderCardComponent: OfflineFallbackComponent },
      }).then((m) => m.OrderCardComponent),
  },
];
```

| Runtime Function | Signature & Behavior |
| :--- | :--- |
| `initFederation(remotesOrUrl, options?)` | Accepts `Record<string, string>` or a manifest URL string. Options: `{ timeoutMs?: number, cacheTag?: string, liveReload?: boolean, onRemoteUpdate?: (ev) => void }`. Uses `Promise.allSettled` so an offline remote never crashes the Host Shell! |
| `loadRemoteModule(optsOrRemote, exposed?)` | Dynamically loads an exposed remote module via native `import()`. If the remote was unreachable during `initFederation` and `fallback` is supplied, returns `fallback` gracefully. |
| `getFederationHealth()` | Returns `{ status: 'healthy' \| 'degraded', onlineRemotes: string[], failedRemotes: Array<{ name: string, url: string, error: string }> }`. |
| `resetFederationState()` | Resets cached manifests and import maps between unit test runs. |

### 4. True Cross-Origin Component HMR (`/@ngrs/mf-hmr`) & Multi-Locale i18n

- **Cross-Origin Component HMR**: When running `@ngrs/module-federation:dev-server`, editing `.html` or `.scss` inside a Remote MFE broadcasts `event: mfe-hmr` over `/@ngrs/mf-hmr` SSE and serves updated metadata from `/@ng/component`, hot-patching the live component inside the Shell (`port 4200`) with **zero full-page reload and zero Signal state loss**.
- **Multi-Locale MFE Builds**: When `localize` + `i18n` are enabled in `angular.json`, `@ngrs/module-federation:build` pre-bundles shared ESM once, translates `$localize` across all `exposed-*.js` chunks per locale, and emits per-locale `browser/<locale>/remoteEntry.json`.
