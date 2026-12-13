---
title: Getting Started
section: Guide
order: 1
description: Install ngrs and drop-in replace @angular/build & ngc with a 100% Rust compiler, linker, and Vite 8 / Bun bundler.
---

# Getting Started

`ngrs` is an end-to-end **Rust-powered Angular compiler, Ivy linker, Language Server, Linter, Formatter, Vite 8 / Bun bundler, Nx plugin, and Native Federation toolchain** — built as a 1:1 drop-in replacement for the official TypeScript Angular toolchain.

## Prerequisites

- **Node.js** `>= 20.19` (or `22` / `24` LTS)
- **Angular** `17` – `22` (`@angular/core`, standalone or `NgModule` architectures)
- **Optional**: **Bun** `>= 1.2` if you want native `Bun.build` bundling, `bun test --parallel`, or `Bun.serve` SSR

## Option A: One-Command Migration (`ng add` / `ngrs init`)

In any existing Angular CLI (`@angular/build` or `@angular-devkit/build-angular`) or Nx workspace, migrate automatically in one command:

```bash
# Via Angular CLI schematics:
ng add @ngrs/build

# Or directly via npx:
npm install -D @ngrs/build @ngrs/compiler
npx ngrs init
```

`ngrs init` updates `angular.json` / `workspace.json` builders while preserving JSONC comments and indentation, pins `@ngrs/build`, ensures `vite` (`^8.3.8`) and `happy-dom` (unless `jsdom` is already present), and supports `--dry-run`, `--bun`, and `--lint` flags.

## Option B: Scaffold a New Workspace (`create-ngrs`)

Start a fresh Angular 21+ standalone, zoneless, SSR-ready workspace prewired with `@ngrs/build`:

```bash
npm create ngrs@latest my-app
# or: bun create ngrs my-app
cd my-app
npm run start
```

## Option C: Manual Installation

Install only the packages you need for your stack:

```bash
# Angular CLI drop-in builders + unified 14-command CLI
npm install -D @ngrs/build @ngrs/compiler

# Vite 8 (Rolldown) plugin + Vitest testing helper
npm install -D @ngrs/vite @ngrs/compiler

# Optional: Bun, Nx, Lint, Module Federation, Language Server
npm install -D @ngrs/bun @ngrs/nx @ngrs/lint @ngrs/module-federation @ngrs/language-server
```

Configure `angular.json`:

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
    },
    "test": {
      "builder": "@ngrs/build:unit-test",
      "options": {
        "tsConfig": "tsconfig.spec.json"
      }
    }
  }
}
```

## Verify Your First Build

```bash
npx ngrs build          # Production AOT bundle + critical CSS + SSG/SSR
npx ngrs serve          # Vite 8 Dev-Server with live Component HMR
npx ngrs test           # Parallel Vitest / Bun unit tests
npx ngrs lint           # Rust Angular template & TS linter
```

> [!TIP]
> You can switch back or compare output side-by-side at any time — `ngrs` emits standard Angular Ivy instructions (`ɵfac`, `ɵcmp`, `ɵdir`, `ɵpipe`, `ɵinj`, `ɵmod`) and standard `.d.ts` declarations, and works seamlessly with `ng build` / `ng serve` as well as `ngrs build` / `ngrs serve`.
