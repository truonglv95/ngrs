---
title: CLI & Builders
section: Reference
order: 3
description: Unified 14-command ngrs CLI and 1:1 angular.json builders for application, dev-server, unit-test, and extract-i18n.
---

# CLI & Builders

The unified `ngrs` CLI ships with **14 built-in commands** covering building, serving, testing, linting, formatting, i18n extraction, linking, and IDE language services.

## CLI Commands

```bash
ngrs build          # Production build (Vite 8 + Rolldown or --bun)
ngrs serve          # Live dev-server with Component HMR
ngrs test           # Unit tests (Vitest or Bun runner)
ngrs compile        # Direct AOT ngc-compatible TypeScript + Ivy compilation
ngrs watch          # Incremental AOT watch mode
ngrs link           # Partial-Ivy FESM2022 linker (zero Babel)
ngrs xi18n          # Extract XLF 1.2 / XLF 2.0 / XMB / ARB translation bundles
ngrs lsp            # Start stdio Angular Language Server
ngrs lint           # Native Rust Angular template & TypeScript linter
ngrs fmt            # Fast Angular HTML & control-flow formatter
ngrs migrate        # Automated codemods (standalone, control-flow, signals)
ngrs cache info     # Inspect or compact .angular/cache/ngrs-cache.bin
ngrs new            # Scaffold standalone SSR + zoneless workspace
ngrs generate       # Generate component, service, pipe, guard, interceptor
```

## `@ngrs/build` Builders

`@ngrs/build` implements the Angular Architect builder contract 1:1:

- `@ngrs/build:application` — Production browser, SSR (`@angular/ssr` manifest injection), and static SSG prerendering (`prerender: true` / `outputMode: "static"`).
- `@ngrs/build:dev-server` — Vite 8 dev server with WebSocket Component HMR, SCSS live invalidation, and `proxy.conf.*` support.
- `@ngrs/build:unit-test` — Supports both `vitest` and `bun` runners with V8 coverage and shared snapshot caching.
- `@ngrs/build:extract-i18n` — Fast Rust-based message extraction.
