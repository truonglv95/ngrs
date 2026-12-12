---
title: CLI & Builders
section: Reference
order: 4
description: Complete reference for the 15-command ngrs CLI, schematic generators, and 1:1 angular.json Architect builders.
---

# CLI & Builders

The unified `ngrs` CLI provides **15 built-in commands** covering workspace initialization, scaffolding, building, serving, testing, linting, formatting, i18n extraction, Partial-Ivy linking, codemod migrations, and IDE language services.

## CLI Command Overview

```bash
ngrs init [project] [--dry-run] [--bun] [--lint]   # Migrate angular.json & package.json to @ngrs/build
ngrs new <name> [--ssr] [--zoneless]               # Scaffold standalone Angular 21+ workspace
ngrs generate <schematic> <name>                   # Generate component, service, pipe, directive, guard, interceptor
ngrs build [project] [-c production] [--analyze]   # Production browser / SSR / SSG build
ngrs serve [project] [--port 4200] [--hmr]         # Vite 8 or Bun dev-server with Component HMR
ngrs test [project] [--coverage] [--runner bun]    # Unit tests via Vitest or Bun
ngrs compile [-p tsconfig.app.json]                # Direct ngc-compatible AOT compilation
ngrs watch [-p tsconfig.app.json]                  # Incremental Rust AOT watch pipeline
ngrs link <dir-or-file>                            # Link Partial-Ivy FESM2022 libraries (zero Babel)
ngrs xi18n [project] [--format xlf2]               # Extract XLF 1.2 / XLF 2.0 / XMB / JSON / ARB messages
ngrs lint [project] [--fix]                        # Native Rust Angular template & TypeScript linter
ngrs fmt [--check] [paths...]                      # Fast Angular HTML & @if/@for control-flow formatter
ngrs migrate <control-flow|signals|standalone>     # AST codemods for modern Angular idioms
ngrs lsp                                           # Start stdio Angular Language Server (LSP 3.17)
ngrs cache <info|clean>                            # Inspect or clean .angular/cache/ngrs-cache.bin
```

## Useful Build & Analysis Flags

| Flag | Description |
| :--- | :--- |
| `-c, --configuration <name>` | Select `angular.json` configuration (`production`, `development`, etc.) |
| `--analyze [stats.html]` | Emit an interactive zero-dependency HTML bundle treemap report |
| `--stats-json` | Write Rollup/Vite-compatible `stats.json` into the output directory |
| `--bun` / `--bundler bun` | Delegate bundling or dev-serving to the native Bun pipeline (`@ngrs/bun`) |
| `--subresource-integrity` | Compute and inject SHA-384 `integrity` attributes on `<script>` and `<link>` tags |
| `--output-hashing <mode>` | `all`, `bundles`, `media`, or `none` |

## Schematic Code Generation (`ngrs generate` / `ngrs g`)

Generate idiomatic standalone Angular 21+ artifacts without waiting for heavy Schematics cold starts:

```bash
ngrs g component features/checkout
ngrs g service core/auth
ngrs g pipe shared/currency-short
ngrs g directive shared/auto-focus
ngrs g guard core/admin
ngrs g interceptor core/auth-token
```

## `@ngrs/build` Architect Builders

All builders work identically whether invoked via `npx ngrs <cmd>` or `npx ng <cmd>`:

- **`@ngrs/build:application`** — Full browser + SSR (`@angular/ssr` manifest injection) + static SSG prerendering (`prerender: true` or `routesFile`), budgets enforcement, service worker (`ngsw-config.json`), and Rust critical CSS inlining.
- **`@ngrs/build:browser-esbuild` & `@ngrs/build:browser`** — Drop-in compatibility facades accepting legacy `main` and `browserTarget` options.
- **`@ngrs/build:dev-server`** — Instant Vite 8 dev server with WebSocket Component HMR, SCSS `@use` graph invalidation, HTTPS (`--ssl`), and `proxy.conf.json` / `.mjs`.
- **`@ngrs/build:unit-test`** — Runs specs in Vitest 4 (`happy-dom` / `jsdom`) or `bun test` with V8 coverageparity.
- **`@ngrs/build:ng-packagr`** — Compiles Angular libraries with secondary entry points into Angular Package Format (APF `fesm2022` + `.d.ts`).
- **`@ngrs/build:extract-i18n`** — High-speed `$localize` and template `i18n` attribute extractor.
