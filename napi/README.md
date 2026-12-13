# `@ngrs/compiler`

[![npm version](https://img.shields.io/npm/v/@ngrs/compiler.svg)](https://www.npmjs.com/package/@ngrs/compiler)
[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev/packages/compiler)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

**Native Rust Angular compiler (`ngtsc`), strict template type-checker, Partial-Ivy linker, and SCSS preprocessor N-API bindings for Node.js**, powered by `tsrs` (TypeScript in Rust), `ngrs_ngtsc`, `grass_compiler`, and NAPI-RS.

- **Zero Rust toolchain required** — prebuilt native binaries are installed automatically via `optionalDependencies` for macOS (`arm64`, `x64`), Linux (`x64`/`arm64`, glibc & musl), and Windows (`x64`, `arm64`).
- Most Angular CLI, Nx, and Vite users should install one of the high-level integrations:
  - **Angular CLI**: [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) (`ng add @ngrs/build`)
  - **Bun Bundler, Test & SSR**: [`@ngrs/bun`](https://www.npmjs.com/package/@ngrs/bun)
  - **Nx Monorepo**: [`@ngrs/nx`](https://www.npmjs.com/package/@ngrs/nx) (`npx nx add @ngrs/nx`)
  - **Vite 8 / Vitest**: [`@ngrs/vite`](https://www.npmjs.com/package/@ngrs/vite)
  - **Language Server & Linter**: [`@ngrs/language-server`](https://www.npmjs.com/package/@ngrs/language-server) & [`@ngrs/lint`](https://www.npmjs.com/package/@ngrs/lint)

---

## Install

```bash
npm install -D @ngrs/compiler
```

---

## Programmatic Node.js API

### 1. Stateful Incremental Angular Compiler (`NgrsProgram`)

```ts
import { NgrsProgram } from '@ngrs/compiler';

const program = await NgrsProgram.openAsync('./tsconfig.app.json', {
  hmr: true,
  sourceMap: true,
  compilationMode: 'full',
  deferTypecheck: true,
  fast: false, // true enables tsrs lazy .d.ts + FENNEL locality
});

// Read emitted Ivy JavaScript & sourcemap directly from memory
const mod = program.getEmittedModule('/abs/path/to/src/app/app.component.ts');
console.log(mod?.code);

// Run background TypeScript + Angular template diagnostics
program.startDeferredTypecheck();
const diagnostics = await program.finishDeferredTypecheckAsync();

// Fast incremental rebuild on file change
const rebuilt = await program.rebuildAsync(['/abs/path/to/src/app/app.component.html']);
```

### 2. Multi-Core Rust Partial-Ivy Linker (`linkFile` / `linkFilesAsync`)

Replaces `@babel/core` + `@angular/compiler-cli/linker/babel` with **100×+ faster** native Rust linking:

```ts
import { needsLinking, linkFile, linkFilesAsync } from '@ngrs/compiler';

if (needsLinking(filePath, sourceCode)) {
  const result = linkFile(filePath, sourceCode, {
    sourceMapping: true,
    optimizeForBundling: true,
  });
  console.log(result.code);
}

// Multi-core Rayon batch linking across all CPU cores
const batch = await linkFilesAsync(
  [{ path: filePath, content: sourceCode }],
  { sourceMapping: false, optimizeForBundling: true },
);
```

### 3. Native Rust SCSS Preprocessor (`compileSassWithDeps`)

```ts
import { compileSassWithDeps } from '@ngrs/compiler';

const { css, loadedFiles, warnings } = compileSassWithDeps(
  '/abs/path/to/src/styles.scss',
  ['/abs/path/to/src/styles'],
  true, // minify
);
```

### 4. Language Server, Linter & Codemod Migrator (`runLspStdio`, `lintProject`, `migrateProject`)

```ts
import { runLspStdio, lintProject, migrateProject } from '@ngrs/compiler';

// Lint Angular TypeScript & HTML templates in Rust
const lintReport = lintProject({ workspaceRoot: process.cwd(), fix: true });

// Run bulk Angular Signal / Control-Flow / inject() AST codemods
const migrationReport = migrateProject({
  schematic: 'all',
  workspaceRoot: process.cwd(),
  dryRun: true,
});
```

---

## Supported Platforms (Prebuilt Binaries)

| Platform | Architecture | Package |
|---|---|---|
| macOS | Apple Silicon (`arm64`) | `@ngrs/darwin-arm64` |
| macOS | Intel (`x64`) | `@ngrs/darwin-x64` |
| Linux (glibc) | `x64`, `arm64` | `@ngrs/linux-x64-gnu`, `@ngrs/linux-arm64-gnu` |
| Linux (musl / Alpine) | `x64`, `arm64` | `@ngrs/linux-x64-musl`, `@ngrs/linux-arm64-musl` |
| Windows (MSVC) | `x64`, `arm64` | `@ngrs/win32-x64`, `@ngrs/win32-arm64` |

---

## Ecosystem

- [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) — Drop-in `@angular/build` replacement for Angular CLI (`ng add @ngrs/build`)
- [`@ngrs/bun`](https://www.npmjs.com/package/@ngrs/bun) — Native Bun bundler, parallel `bun test` runner & `Bun.serve` SSR
- [`@ngrs/module-federation`](https://www.npmjs.com/package/@ngrs/module-federation) — Zero-Webpack Native Federation (ESM + Import Maps) Micro Frontends for Angular CLI & Nx
- [`@ngrs/nx`](https://www.npmjs.com/package/@ngrs/nx) — First-class Nx monorepo plugin, executors & generators (`npx nx add @ngrs/nx`)
- [`@ngrs/vite`](https://www.npmjs.com/package/@ngrs/vite) — Standalone Vite 8 & Vitest plugins
- [`@ngrs/language-server`](https://www.npmjs.com/package/@ngrs/language-server) — 100% Rust Angular Language Server (`ngrs-lsp`)
- [`@ngrs/lint`](https://www.npmjs.com/package/@ngrs/lint) — Native Rust Angular template & TypeScript linter

Full documentation & benchmarks: [github.com/truonglv95/ngrs](https://github.com/truonglv95/ngrs)
