---
title: Vite 8 & Bun Tooling
section: Integrations
order: 7
description: Complete plugin, bundler, SSR, and test-runner parameter reference for @ngrs/vite (Vite 8 Rolldown + Vitest) and @ngrs/bun (Bun.build + Bun.serve + bun test).
---

# Vite 8 & Bun Tooling

`ngrs` provides first-class integrations for both **Vite 8 (Rolldown + Oxc + LightningCSS)** and **Bun (`Bun.build` + `Bun.serve` + `bun test`)**, sharing the exact same in-process Rust `@ngrs/compiler` engine.

---

## `@ngrs/vite` — Vite 8 & Rolldown Plugin

```ts
import { defineConfig } from 'vite';
import { angular } from '@ngrs/vite';

export default defineConfig({
  plugins: [
    angular({
      tsconfig: 'tsconfig.app.json',
      inlineStyleLanguage: 'scss',
      hmr: true,
      typeCheck: true,
      deferTypecheck: true,
    }),
  ],
});
```

### `angular(options?: AngularVitePluginOptions): Plugin[]`

Returns the coordinated `ngrs:angular-compiler` and `ngrs:ivy-linker` plugin pair.

| Parameter | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `tsconfig` | `string` | `"tsconfig.app.json"` | Path to `tsconfig.app.json` (falls back to `tsconfig.json`). |
| `workspaceRoot` | `string` | `process.cwd()` | Workspace root directory used to resolve relative paths and `.angular/cache`. |
| `hmr` | `boolean` | `true` *(dev)* / `false` *(build)* | Emits live Angular Component HMR modules (`angular:component-update`) and CSS hot-swapping. |
| `inlineStyleLanguage` | `"css" \| "scss" \| "sass" \| "less"` | `"css"` | Language for `@Component({ styles: [...] })` inline style strings. |
| `stylePreprocessorOptions` | `{ includePaths?: string[], sass?: object }` | `{}` | Additional Sass `@use` / `@import` lookup paths passed to Rust `grass_compiler`. |
| `fileReplacements` | `Array<{ replace: string, with: string }>` | `[]` | Build-time source file substitutions (e.g. `environment.ts` -> `environment.prod.ts`). |
| `typeCheck` | `boolean` | `true` | Runs TypeScript semantic + Angular template TCB validation (`false` skips `.ngtypecheck.ts`). |
| `deferTypecheck` | `boolean` | `true` *(build)* | Runs TCB type-checking on a background 64 MiB Rust thread concurrently with Rolldown bundling. |
| `sourceMap` | `boolean` | `true` *(dev)* / `false` *(build)* | Emits V3 source maps for compiled `.ts` components. |
| `vendorSourceMap` | `boolean` | `false` | Flattens 2-hop `.mjs.map -> .ts` source maps when linking `node_modules` FESM bundles. |
| `compilationMode` | `"full" \| "partial" \| "experimental-local"` | `"full"` | Angular output mode (`"partial"` emits APF `ɵɵngDeclare*` library output). |
| `jit` | `boolean` | `false` | Retains `NgModule` `exports` metadata in linked packages (`linkerJitMode`). |
| `optimizeForBundling` | `boolean` | `true` *(prod)* | Wraps linked Partial-Ivy definitions in `/* @__PURE__ */` IIFEs for aggressive tree-shaking. |
| `stripStyles` | `boolean` | `false` | Skips component stylesheet loading/compilation in unit tests for maximum speed. |
| `ignoreDiagnostics` | `boolean` | `false` | Continues bundling even when TypeScript/Angular diagnostics report errors. |
| `onDiagnostics` | `(diags: NgrsDiagnostic[]) => void` | `undefined` | Observer callback invoked after every initial build or watch rebuild. |

### Low-Level Linker & Storybook Helpers

- **`createRolldownLinkerPlugin(options?: AngularLinkerOptions)`** & **`createEsbuildLinkerPlugin(options?: AngularLinkerOptions)`**: Standalone Partial-Ivy linker plugins for custom Rolldown or esbuild pipelines (`{ sourceMapping?, linkerJitMode?, unknownDeclarationVersionHandling?: 'ignore' | 'warn' | 'error', optimizeForBundling?, cacheDir? }`).
- **`withNgrsStorybook(config, options?)`** (`@ngrs/vite/storybook`): Wires `@ngrs/vite` into `.storybook/main.ts` `viteFinal`:

```ts
import { withNgrsStorybook } from '@ngrs/vite/storybook';

export default {
  framework: '@storybook/angular',
  viteFinal: (config) => withNgrsStorybook(config, { tsconfig: '.storybook/tsconfig.json' }),
};
```

---

## `@ngrs/vite/testing` — Vitest 4 & Turbo `TestBed`

```ts
import { defineConfig } from 'vitest/config';
import { angularTesting } from '@ngrs/vite/testing';

export default defineConfig({
  plugins: [
    angularTesting({
      tsconfig: 'tsconfig.spec.json',
      environment: 'happy-dom',
      setupFiles: ['src/test-setup.ts'],
      stripStyles: false,
    }),
  ],
});
```

### `angularTesting(options?: AngularTestingPluginOptions)` Parameters

Inherits all `AngularVitePluginOptions` plus:

| Parameter | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `environment` | `"happy-dom" \| "node"` | `"happy-dom"` | Vitest DOM environment (`jsdom` is also supported). |
| `polyfills` | `string[]` | `[]` | Polyfills loaded before `TestBed` (`"zone.js"` automatically appends `"zone.js/testing"`). |
| `setupFiles` | `string[]` | `[]` | Custom setup modules executed after `TestBed` initialization. |
| `providersFile` | `string` | `undefined` | File default-exporting global `Provider[]` registered in `TestBed`. |
| `initTestBed` | `boolean` | `true` | Automatically initializes `BrowserTestingModule` + **Turbo `TestBed`**. |
| `teardown` | `boolean` | `true` | Destroys Angular fixtures after each test (`destroyAfterEach: true`). |
| `isolate` | `boolean` | `false` | Per-file worker environment isolation (`false` shares `TView` caches for 2x–3x speed). |
| `pool` / `maxWorkers` | `string / number` | `"threads"` / auto | Vitest worker pool strategy and concurrency limit. |
| `browsers` | `string[]` | `undefined` | Enables Vitest Browser Mode with Playwright (e.g. `["chromium"]`). |

---

## `@ngrs/bun` — Native `Bun.build`, Zero-Disk Dev-Server, SSR & `bun test`

### 1. Programmatic `buildAngularWithBun(options)`

```ts
import { buildAngularWithBun } from '@ngrs/bun';

const result = await buildAngularWithBun({
  workspaceRoot: process.cwd(),
  tsconfig: 'tsconfig.app.json',
  entrypoints: ['src/main.ts'],
  outdir: 'dist/browser',
  minify: true,
  splitting: true,
  sourcemap: false,
  styleIncludePaths: ['src/styles'],
});
```

| Parameter | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `workspaceRoot` | `string` | `process.cwd()` | Project root directory. |
| `tsconfig` | `string` | `"tsconfig.app.json"` | TypeScript configuration (resolves multi-level `extends` `paths` aliases). |
| `entrypoints` | `string[]` | `["src/main.ts"]` | Application entry files passed to `Bun.build()`. |
| `outdir` | `string` | `"dist/browser"` | Output directory for bundled chunks. |
| `minify` | `boolean` | `true` | Enables native Bun minification and sets `ngDevMode: false, ngJitMode: false`. |
| `splitting` | `boolean` | `true` | Enables ESM code-splitting for lazy routes and `@defer` blocks. |
| `sourcemap` | `boolean` | `false` | Emits external source maps. |
| `typeCheck` | `boolean` | `true` | Runs concurrent background TCB type-checking (`deferTypecheck`). |
| `fileReplacements` | `FileReplacement[]` | `[]` | Build-time file replacements. |
| `styleIncludePaths` | `string[]` | `[]` | Sass `@use` lookup directories. |
| `external` / `define` | `string[] / Record<string, string>` | `[] / {}` | Externalized imports and compile-time constants. |

### 2. Pure-Bun Zero-Disk Dev-Server (`@ngrs/bun/dev-server`)

Serves compiled bundles directly from in-memory `Blob`s over `Bun.serve()` (`ngrs serve --bun`):

```ts
import { serveAngularWithBun } from '@ngrs/bun/dev-server';

const handle = await serveAngularWithBun({
  root: process.cwd(),
  browser: 'src/main.ts',
  tsconfig: 'tsconfig.app.json',
  styles: ['src/styles.scss'],
  port: 4200,
});
```

### 3. Zero-Copy `Bun.serve` SSR (`@ngrs/bun/ssr`)

Serves hashed static assets via OS `sendfile` (`Bun.file()`) with `max-age=31536000, immutable`, pre-rendered `<route>/index.html` pages when present, and dynamic SSR routes via Web Standard `Request` -> `Response`:

```ts
import { createBunSsrFetchHandler, serveAngularSsrWithBun } from '@ngrs/bun/ssr';

// Option A: Start standalone Bun HTTP server
await serveAngularSsrWithBun({
  distDir: './dist/my-app',
  port: 4000,
});

// Option B: Embed fetch(req) handler into an existing Bun.serve() / Hono / Elysia app
const ssrFetch = await createBunSsrFetchHandler({
  browserDistDir: './dist/my-app/browser',
  serverEntryPath: './dist/my-app/server/server.mjs',
  immutableCacheMaxAge: 31536000,
});
```

### 4. Parallel `bun test` (`@ngrs/bun/preload` & `@ngrs/bun/testing`)

Configure `bunfig.toml` (generated automatically by `npx ngrs init --bun`):

```toml
[test]
preload = ["@ngrs/bun/preload"]
```

Run specs across all CPU cores:

```bash
bun test --parallel=4 --no-isolate   # Shared TView fast mode
bun test --parallel --isolate        # Strict per-file globalThis isolation
```
