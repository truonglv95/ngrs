# `@ngrs/lint`

[![npm version](https://img.shields.io/npm/v/@ngrs/lint.svg)](https://www.npmjs.com/package/@ngrs/lint)
[![license](https://img.shields.io/npm/l/@ngrs/lint.svg)](https://github.com/truonglv95/ngrs/blob/main/LICENSE)
[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev/packages/lint)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

**Zero-ESLint, multi-core 100% Rust Angular Component & Template Linter** — powered by [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) (**50×–100× faster** than JS/TS AST linters, with safe `--fix` auto-fixes, Accessibility checks, and SARIF 2.1.0 output).

---

## Installation & Migration

```bash
npm install -D @ngrs/lint
# Or migrate @angular-eslint/builder:lint / @nx/eslint:lint automatically:
npx ngrs init --lint
npx nx g @ngrs/nx:init --migrate-lint
```

---

## Built-in Rules (`@angular-eslint` Parity)

### TypeScript Component & Directive Rules
- `@angular-eslint/prefer-on-push-component-change-detection` *(auto-fixable with `--fix`)*
- `@angular-eslint/prefer-standalone`
- `@angular-eslint/contextual-lifecycle`
- `@angular-eslint/no-empty-lifecycle-method` *(auto-fixable with `--fix`)*
- `@angular-eslint/no-async-lifecycle-method`
- `@angular-eslint/no-output-native`
- `@angular-eslint/unused-standalone-imports`

### HTML Template & Accessibility (A11y) Rules
- `@angular-eslint/template/prefer-control-flow`
- `@angular-eslint/template/prefer-self-closing-tags` *(auto-fixable with `--fix`)*
- `@angular-eslint/template/no-negated-async`
- `@angular-eslint/template/banana-in-box` *(auto-fixable with `--fix`)*
- `@angular-eslint/template/alt-text` *(A11y)*
- `@angular-eslint/template/elements-content` *(A11y)*
- `@angular-eslint/template/click-events-have-key-events` *(A11y)*
- `@angular-eslint/template/label-has-associated-control` *(A11y)*

---

## CLI Usage

```bash
# Lint workspace or specific tsconfig and apply safe AST auto-fixes
npx ngrs-lint -p tsconfig.app.json --fix

# Report errors only (--quiet) or fail CI when warnings exceed threshold
npx ngrs-lint -p tsconfig.app.json --quiet --max-warnings 0

# Export SARIF 2.1.0 report for GitHub Code Scanning / GitLab SAST
npx ngrs-lint -p tsconfig.app.json --format sarif -o reports/ngrs-lint.sarif

# Override individual rule severities
npx ngrs-lint --rule prefer-on-push-component-change-detection=error
```

---

## Angular CLI (`angular.json`) & Nx (`project.json`) Builder

`@ngrs/lint:lint` is 1:1 drop-in compatible with `@angular-eslint/builder:lint` and `@nx/eslint:lint` (including existing `lintFilePatterns`, `maxWarnings`, `quiet`, `fix`, `format`, and `outputFile` options):

```json
{
  "lint": {
    "builder": "@ngrs/lint:lint",
    "options": {
      "tsConfig": "tsconfig.app.json",
      "maxWarnings": 0
    }
  }
}
```

---

## Ecosystem

- [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) — Drop-in `@angular/build` replacement for Angular CLI (`ng add @ngrs/build`)
- [`@ngrs/bun`](https://www.npmjs.com/package/@ngrs/bun) — Native Bun bundler, parallel test runner & SSR adapter
- [`@ngrs/nx`](https://www.npmjs.com/package/@ngrs/nx) — First-class Nx monorepo plugin, executors & generators
- [`@ngrs/language-server`](https://www.npmjs.com/package/@ngrs/language-server) — 100% Rust Angular Language Server (`ngrs-lsp`)
- [`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler) — Native Rust N-API compiler, Ivy linker & Sass bindings

Full documentation & benchmarks: [github.com/truonglv95/ngrs](https://github.com/truonglv95/ngrs)
