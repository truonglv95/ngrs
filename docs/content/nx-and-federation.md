---
title: Nx & Native Federation
section: Integrations
order: 5
description: Zero-config Nx monorepo graph inference (@ngrs/nx) and zero-Webpack Module Federation (@ngrs/module-federation).
---

# Nx & Native Federation

## `@ngrs/nx` Monorepo Plugin

Register `@ngrs/nx` in `nx.json` to infer build, serve, test, lint, and package targets with automatic computation caching (`createNodesV2`):

```json
{
  "plugins": [
    "@ngrs/nx/plugin"
  ]
}
```

- Includes `batchPackageExecutor` and `batchLintExecutor` (`computeTaskGraphWaves`) for parallel DAG wave execution across monorepo libraries.
- Provides generators for `application`, `library`, `host`, and auto-wired `remote` MFEs.

## `@ngrs/module-federation` (Native Federation)

Build and serve Angular Micro Frontends with **ESM Import Maps** instead of Webpack runtime boilerplate:

- Supports both Vite 8 (Rolldown) and Pure-Bun MFE builds.
- Emits `remoteEntry.json`, shared singleton chunk deduplication (`@angular/core`, `@angular/common`, `@angular/router`), `eager: true` `modulepreload`, and Node SSR hydration support.
