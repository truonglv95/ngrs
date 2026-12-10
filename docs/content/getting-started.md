---
title: Getting Started
section: Guide
order: 1
description: Install ngrs and drop-in replace @angular/build & ngc with a 100% Rust compiler, linker, and Vite 8 / Bun bundler.
---

# Getting Started

`ngrs` is an end-to-end **Rust-powered Angular compiler, Ivy linker, Language Server, Linter, Vite 8 / Bun bundler, Nx plugin, and Native Federation toolchain** — built to be a fast drop-in replacement for the official TypeScript Angular toolchain.

## Prerequisites

- **Node.js** `>= 20.19` (or `22` / `24` LTS)
- **Angular** `17` – `22` (`@angular/core`, `@angular/compiler-cli` compatibility)
- **Optional**: **Bun** `>= 1.2` if you want native Bun bundling, `bun test --parallel`, or `Bun.serve` SSR

## Instant Migration (`ngrs init`)

In any existing Angular CLI or Nx workspace, run the zero-config initializer:

```bash
npm install -D @ngrs/build @ngrs/compiler
npx ngrs init
```

This updates `angular.json` builders from `@angular/build:application` / `@angular/build:dev-server` to `@ngrs/build:application` and `@ngrs/build:dev-server` while preserving your existing JSONC comments and options.

## Manual Installation

If you prefer manual setup, install the packages for your stack:

```bash
# Angular CLI drop-in builders + CLI
npm install -D @ngrs/build @ngrs/compiler

# Vite 8 (Rolldown) plugin + Vitest testing helper
npm install -D @ngrs/vite @ngrs/compiler

# Optional: Bun, Nx, Lint, Module Federation, Language Server
npm install -D @ngrs/bun @ngrs/nx @ngrs/lint @ngrs/module-federation @ngrs/language-server
```

Update `angular.json`:

```json
{
  "architect": {
    "build": {
      "builder": "@ngrs/build:application",
      "options": {
        "outputPath": "dist/app",
        "index": "src/index.html",
        "browser": "src/main.ts",
        "tsConfig": "tsconfig.app.json"
      }
    },
    "serve": {
      "builder": "@ngrs/build:dev-server",
      "options": {
        "buildTarget": "app:build"
      }
    }
  }
}
```

## Verify Your First Build

```bash
npx ngrs build
npx ngrs serve
```

> [!TIP]
> You can switch back or compare output side-by-side at any time — `ngrs` emits standard Angular Ivy JS (`ɵfac`, `ɵcmp`, `ɵdir`, `ɵpipe`, `ɵinj`) and standard `.d.ts` declarations.
