---
title: Vite 8 & Bun Tooling
section: Integrations
order: 4
description: Use @ngrs/vite with Vite 8 Rolldown or @ngrs/bun for Bun.build, Bun.serve SSR, and isolated bun test.
---

# Vite 8 & Bun Tooling

`ngrs` gives you first-class integrations for both **Vite 8 (Rolldown)** and **Bun**, sharing the exact same Rust Ivy compiler and linker.

## `@ngrs/vite` (Vite 8 + Rolldown)

Add the Angular plugin to `vite.config.ts`:

```ts
import { defineConfig } from 'vite';
import { angular } from '@ngrs/vite';

export default defineConfig({
  plugins: [angular()],
});
```

- Resolves workspace `.d.ts` path mappings cleanly to runtime `fesm2022` bundles.
- Links Partial-Ivy `node_modules` libraries in Rust during Rolldown/esbuild pre-bundling.
- Sends `angular:component-update` HMR payloads over WebSocket with zero full-page reload on `.html` and `.scss` edits.
- Includes `@ngrs/vite/storybook` (`withNgrsStorybook`) and `@ngrs/vite/testing` (`shallowComponent`, `TurboTestBed`).

## `@ngrs/bun` (Bundler, SSR & `bun test`)

Use `runner: "bun"` or `bundler: "bun"` in `angular.json`, or import `@ngrs/bun` directly:

```json
{
  "test": {
    "builder": "@ngrs/build:unit-test",
    "options": {
      "runner": "bun",
      "tsConfig": "tsconfig.spec.json",
      "setupFiles": ["src/test-setup.ts"]
    }
  }
}
```

- Provides Vitest `vi.*` compatibility, cross-spec `vi.mock()` isolation, `happy-dom` / `jsdom` DOM parity, and `ɵflushModuleScopingQueueAsMuchAsPossible` for sequential NgModule specs under `isolate: false`.
- Tested end-to-end against real Angular 21 `@angular/material` (`MatDialog`, `MatMenu`, `MatCard`, `MatFormField`, `MatCheckbox`) and `@angular/cdk` (`OverlayContainer`, `LiveAnnouncer`).
