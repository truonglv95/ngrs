---
title: Migration Guide
section: Guide
order: 2
description: Step-by-step migration from @angular/build and @angular-devkit/build-angular to @ngrs/build with zero application code changes.
---

# Migration Guide

`@ngrs/build` implements the official Angular Architect builder schemas 1:1. Most Angular `17`–`22` applications migrate in under a minute without changing a single line of TypeScript, HTML, or SCSS.

## Automated Migration

Run `ng add` or `ngrs init` from the root of your workspace:

```bash
# Preview changes without modifying disk:
npx @ngrs/build init --dry-run

# Apply migration across all projects in angular.json:
npx @ngrs/build init

# Migrate a single project in a monorepo:
npx @ngrs/build init my-portal

# Also enable native Bun bundling/testing and @ngrs/lint:
npx @ngrs/build init --bun --lint
```

## Builder Mapping Matrix

`ngrs init` and `ng add @ngrs/build` automatically rewrite the following builders in `angular.json` or `workspace.json`:

| Previous Builder | Migrated `@ngrs` Builder | Notes |
| :--- | :--- | :--- |
| `@angular/build:application` | `@ngrs/build:application` | Browser, SSR (`server` + `ssr`), and SSG (`prerender`) |
| `@angular-devkit/build-angular:application` | `@ngrs/build:application` | Drop-in schema parity |
| `@angular-devkit/build-angular:browser-esbuild` | `@ngrs/build:browser-esbuild` | Accepts legacy `main` + `polyfills` options |
| `@angular-devkit/build-angular:browser` | `@ngrs/build:browser` | Legacy browser-builder compatibility facade |
| `@angular/build:dev-server` | `@ngrs/build:dev-server` | Vite 8 HMR, SCSS live reload, `proxyConfig` |
| `@angular-devkit/build-angular:dev-server` | `@ngrs/build:dev-server` | Supports both `buildTarget` and `browserTarget` |
| `@angular/build:unit-test` | `@ngrs/build:unit-test` | Vitest 4 or `bun test` runner + V8 coverage |
| `@angular-devkit/build-angular:karma` | `@ngrs/build:unit-test` | Auto-adds `happy-dom` if `jsdom` is absent |
| `@angular/build:extract-i18n` | `@ngrs/build:extract-i18n` | XLF 1.2, XLF 2.0, XMB, JSON, ARB |
| `@angular/build:ng-packagr` | `@ngrs/build:ng-packagr` | Secondary entry points + APF FESM2022 output |
| `@angular-eslint/builder:lint` | `@ngrs/lint:lint` | Enabled when passing `--lint` |

## Automated Code Modernization (`ngrs migrate`)

Once your build uses `ngrs`, you can also run Rust-powered AST codemods to modernize legacy Angular patterns:

```bash
# Preview available migrations in dry-run mode:
npx ngrs migrate --dry-run

# Migrate *ngIf / *ngFor / *ngSwitch templates to @if / @for / @switch:
npx ngrs migrate control-flow

# Convert @Input() / @Output() / @ViewChild() decorators to Signals:
npx ngrs migrate signals

# Convert NgModule declarations into Standalone components:
npx ngrs migrate standalone
```

## Troubleshooting Common Edge Cases

- **Global SCSS `@use` paths**: `@ngrs/build` honors `stylePreprocessorOptions.includePaths` in `angular.json` automatically via the in-process Rust `grass_compiler` Sass engine.
- **Tailwind CSS v3 / v4 & PostCSS**: Existing `postcss.config.*` or `@tailwindcss/postcss` configurations are auto-detected and applied to both global stylesheets and component styles.
- **Third-Party Partial-Ivy Libraries**: Angular Material (`@angular/material`), CDK (`@angular/cdk`), NgRx, PrimeNG, and NG-ZORRO are linked on-the-fly by the Rust Partial-Ivy linker (`ngrs_ngtsc::linker`) with zero `@babel/core` overhead.
