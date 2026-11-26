# `@ngrs/nx`

First-class **Nx Monorepo** plugin, executors (`application`, `browser-esbuild`, `browser`, `dev-server`, `unit-test`, `extract-i18n`, `package`), and `init` generator for `ngrs`.

## Quick Setup (1 Command)

```bash
npx nx add @ngrs/nx
```

Automatically migrates `nx.json` and all `apps/**/project.json` + `libs/**/project.json` targets to `@ngrs/nx:*` with `happy-dom` Vitest unit tests and Nx Computation Caching (`createNodesV2`).
