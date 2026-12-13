---
title: API Reference (@ngrs/compiler)
section: Reference
order: 6
description: Complete JavaScript / TypeScript N-API reference for @ngrs/compiler (NgrsProgram, Partial-Ivy Linker, Sass, Critical CSS, Linter, Formatter, Migrator, Disk Cache) and @ngrs/build.
---

# Programmatic API Reference

Framework authors, custom build pipelines, and monorepo tooling can call the native Rust engine directly via **`@ngrs/compiler`** (zero-IPC Node.js & Bun N-API bindings) and **`@ngrs/build`**.

---

## 1. `NgrsProgram` — Stateful Incremental Project Compiler

`NgrsProgram` manages a full TypeScript + Angular Ivy compilation session backed by the OS filesystem, in-memory output caches, and `.angular/cache/ngrs-cache.bin` (`NGRSNAP2`) persistence.

```ts
import { NgrsProgram } from '@ngrs/compiler';

const program = await NgrsProgram.openAsync('tsconfig.app.json', {
  workspaceRoot: process.cwd(),
  hmr: false,
  sourceMap: true,
  deferTypecheck: true,
  inlineStyleLanguage: 'scss',
  styleIncludePaths: ['src/styles'],
});

// Bulk-fetch all emitted Ivy JS modules in a single FFI call:
const modules = program.getAllEmittedModules(true);

// Join concurrent background TCB type-checker thread:
const diagnostics = await program.finishDeferredTypecheckAsync();

// Incremental watch-mode rebuild on file save (2ms for .html, 8ms for .ts):
const update = program.rebuild(['/abs/path/src/app/app.component.html']);
```

### `NgrsProgram` Methods

| Method | Signature | Description |
| :--- | :--- | :--- |
| `NgrsProgram.open` | `(tsconfigPath: string, options?: NgrsProgramOptions) => NgrsProgram` | Synchronously opens and compiles an Angular `tsconfig.json` project. |
| `NgrsProgram.openAsync` | `(tsconfigPath: string, options?: NgrsProgramOptions) => Promise<NgrsProgram>` | Opens the project asynchronously on a dedicated 64 MiB Rust thread without blocking Node's event loop. |
| `getAllEmittedModules` | `(includeMaps?: boolean) => SourceEmittedModule[]` | Bulk-fetches `{ path, code, map? }` for all compiled `.ts` files in one N-API call. |
| `getEmittedModule` / `getEmittedCode` | `(filePath: string) => EmittedModule \| string \| null` | Fetches `{ code, map }` or code-only string for a single `.ts` file. |
| `getEmittedJsFingerprint` | `(filePath: string) => string \| null` | Returns a 128-bit FNV-1a hex digest of emitted output without copying JS strings to V8. |
| `getAllEmittedDtsFiles` | `() => Array<{ path: string, dts: string }>` | Returns emitted `.d.ts` files (used by APF library builds). |
| `startDeferredTypecheck` | `() => void` | Spawns background full TS + Angular TCB checking on a parallel OS thread. |
| `finishDeferredTypecheckAsync` | `() => Promise<NgrsDiagnostic[]>` | Awaits the background type-checker thread and returns all semantic & template diagnostics. |
| `getDiagnostics` | `() => NgrsDiagnostic[]` | Returns diagnostics from the latest synchronous `open` or `rebuild`. |
| `rebuild` | `(changedFiles: string[]) => RebuildResult` | Incrementally recompiles after `.ts`, `.html`, `.scss`, or `tsconfig.json` changes. |
| `getHmrIdsForFile` / `getHmrUpdateModule` | `(pathOrId: string) => string[] \| string \| null` | Retrieves encoded `file%40ClassName` IDs and `ɵɵreplaceMetadata` ESM update modules. |
| `getResourceDependencies` / `getOwnersForResource` | `(path: string) => string[]` | Queries bidirectional `.ts` <-> `.html`/`.scss` component dependency edges. |
| `getCompiledStyleCss` / `getSassPartialsForStyle` | `(stylePath: string) => string \| string[]` | Reads compiled CSS and `@use` partial dependencies tracked by `grass_compiler`. |
| `isRestoredFromDiskCache` | `() => boolean` | Returns `true` when `open` hydrated directly from `ngrs-cache.bin`. |
| `releaseEmittedJsCache` | `() => void` | Frees Rust's in-memory JS/sourcemap buffers in one-shot builds after bundler ingestion. |

### `NgrsProgramOptions` Fields

| Field | Type | Default | Purpose |
| :--- | :--- | :--- | :--- |
| `workspaceRoot` | `string` | `tsconfig` dir | Root directory for `.angular/cache/ngrs-cache.bin` and relative paths. |
| `hmr` | `boolean` | `false` | Emits Angular Component HMR update hooks and `getHmrUpdateModule` payloads. |
| `sourceMap` | `boolean` | `false` | Generates V3 source maps for emitted JavaScript. |
| `compilationMode` | `"full" \| "partial" \| "experimental-local"` | `"full"` | Ivy full AOT, APF library partial `ɵɵngDeclare*`, or fast local compilation. |
| `emitDts` | `boolean` | `false` | Emits `.d.ts` declaration artifacts alongside JavaScript. |
| `deferTypecheck` | `boolean` | `false` | Separates immediate Ivy JS emission from concurrent background TCB checking. |
| `skipTypecheck` | `boolean` | `false` | Disables TypeScript semantic and template type-checking completely. |
| `oneShot` | `boolean` | `false` | Optimizes memory lifecycle for non-watch production builds. |
| `fileReplacements` | `Array<{ replace: string, with: string }>` | `[]` | Overlays replacement files transparently on `OsFileSystem`. |
| `inlineStyleLanguage` | `"css" \| "scss" \| "sass"` | `"css"` | Preprocessor applied to inline component styles. |
| `styleIncludePaths` | `string[]` | `[]` | Additional lookup directories for `@use` / `@import` Sass partials. |
| `supportTestBed` | `boolean` | `true` *(dev/test)* | Controls `ɵsetClassMetadata` emission for Angular `TestBed`. |
| `stripStyles` | `boolean` | `false` | Elides component CSS loading & compilation for ultra-fast unit test runs. |
| `fast` | `boolean` | `false` | Activates `tsrs` lazy `.d.ts` binding optimizations (`NGRS_FAST=1`). |
| `maxMemory` | `string` | `undefined` | RSS ceiling (e.g. `"2GB"`) triggering checker recycling and OS page purging. |

---

## 2. In-Memory & Single-Template Compilation

- **`transformAngularFiles(files: VirtualFile[], options?: TransformOptions): CompileResult`**
  Compiles virtual `{ path, content }` files 100% in memory via `MockFileSystemPosix` (zero disk I/O). Options: `{ compilationMode?, sourceMap?, strictTemplates?, additionalFiles?, stripStyles? }`.
- **`compileProjectOnDisk(tsconfigPath: string): CompileResult`**
  One-call `ngc`-style disk compilation returning `{ files: EmittedFile[], diagnostics: NgrsDiagnostic[], exitCode: number }`.
- **`compileTemplate(template: string, componentName: string, selector: string, options?: TemplateOptions): TemplateCompileResult`**
  Compiles a raw Angular HTML template string directly into Ivy instructions (`{ jsCode, styles, diagnostics }`).

---

## 3. Native Partial-Ivy Linker Functions (Zero Babel)

```ts
import { needsLinking, linkFileAsync, linkFilesAsync } from '@ngrs/compiler';

if (needsLinking(filePath, mjsSource)) {
  const res = await linkFileAsync(filePath, mjsSource, {
    sourceMapping: false,
    linkerJitMode: false,
    optimizeForBundling: true,
    unknownDeclarationVersionHandling: 'ignore',
  });
  // res.code -> Full-AOT ɵɵdefine* ESM
}
```

| Function | Signature | Description |
| :--- | :--- | :--- |
| `needsLinking` | `(path: string, source: string) => boolean` | Fast SIMD/byte scan returning `true` only if `ɵɵngDeclare*` calls exist. |
| `linkFile` / `linkFileAsync` | `(path: string, source: string, options?: LinkerOptions) => LinkResult \| Promise<LinkResult>` | Links a single Partial-Ivy `.mjs`/`.js` module synchronously or on the async worker pool. |
| `linkFileCached` / `linkFileCachedAsync` | `(cacheDir: string, path: string, source?: string, options?: LinkerOptions) => LinkResult \| Promise<LinkResult>` | Checks `(size, mtime_ns)` in Rust memory + `ngrs-cache.bin` before linking, avoiding multi-MB JS string copies on cache hits. |
| `linkFiles` / `linkFilesAsync` | `(files: VirtualFile[], options?: LinkerOptions) => LinkResult[] \| Promise<LinkResult[]>` | Links batches in parallel across all CPU cores via Rayon LPT work-stealing. |

---

## 4. Styling, Sass (`grass_compiler`) & Critical CSS Functions

| Function | Signature | Description |
| :--- | :--- | :--- |
| `compileSass` / `compileSassString` | `(pathOrSrc: string, loadPaths?: string[], minify?: boolean) => string` | Compiles `.scss` / `.sass` file or inline string to CSS in pure Rust. |
| `compileSassWithDeps` / `compileSassSourceWithDeps` | `(...) => { css: string, loadedFiles: string[], warnings: NgrsDiagnostic[] }` | Compiles Sass and returns every resolved `@use` / `@forward` partial path for HMR graph invalidation. |
| `bundleGlobalStyle` | `(files: string[], options: GlobalStyleBundleOptions) => SassResult` | Bundles global `.scss`/`.css` arrays, rebases relative `url(...)` assets, and minifies. |
| `shimStyles` | `(css: string, contentAttr: string, hostAttr: string) => string` | Applies Angular `ViewEncapsulation.Emulated` attribute scoping (`ShadowCss`). |
| `inlineCriticalCss` | `(html: string, options: InlineCriticalCssOptions) => string` | Extracts above-the-fold CSS rules into `<style>` and rewrites `<link>` tags to non-blocking `media="print"` with `<noscript>` fallbacks and CSP nonce support. |

---

## 5. Linter, Formatter, Codemod, i18n & Cache Functions

- **Linter**: `lintProject(options?: { workspaceRoot?, project?, fix?, cache?, maxWarnings?, rules? }): NapiLintReport`
- **Formatter**: `formatAngularTemplate(source, options?)`, `formatAngularFile(filePath, source, options?)`, `formatWorkspace(options?)` (`{ printWidth?: 100, tabWidth?: 2, useTabs?: false, singleAttributePerLine?: false }`)
- **Codemod Migrator**: `migrateProject({ schematic: 'control-flow' | 'signal-inputs' | 'signal-queries' | 'inject' | 'self-closing-tags' | 'all', workspaceRoot?, project?, dryRun? }): NapiMigrateReport`
- **i18n & Localize**: `extractI18nFromTemplate(html, format?, locale?)`, `extractI18nForProject(tsconfigPath, options?)`, `translateLocalizeCode(code, translations)`, `translateLocalizeBundles(files, locales)`
- **Language Server**: `runLspStdio(): number` — runs the full LSP 3.17 Angular Language Server over `stdio`.
- **Disk & Memory Cache**: `diskCacheStats(root)`, `diskCacheCompact(root)`, `diskCacheClear(root, namespace?)`, `dtsSkeletonCacheStats()`, `purgeMemory()`.

---

## 6. `@ngrs/build` Programmatic Node API

```ts
import { buildApplication, serveApplication, initWorkspaceWithNgrsBuild } from '@ngrs/build';

// 1. Migrate an Angular workspace programmatically
await initWorkspaceWithNgrsBuild({ workspaceRoot: '/path/to/app', dryRun: false });

// 2. Run a production build (AsyncGenerator<ApplicationBuildOutput>)
for await (const output of buildApplication({ workspaceRoot: '/path/to/app', project: 'app', optimization: true })) {
  console.log('Success:', output.success, 'Browser dir:', output.browserOutputPath);
}

// 3. Launch live Vite 8 dev-server with HMR
for await (const srv of serveApplication({ workspaceRoot: '/path/to/app', project: 'app', port: 4200, hmr: true })) {
  console.log('Listening on:', srv.baseUrl);
}
```
