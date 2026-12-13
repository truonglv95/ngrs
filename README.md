# `ngrs` — 100% Rust Angular Compiler, Linker, LSP, Linter, Vite 8 / Bun Tooling, Nx Plugin & Browser WASM IDE

[![CI](https://github.com/truonglv95/ngrs/actions/workflows/ci.yml/badge.svg)](https://github.com/truonglv95/ngrs/actions/workflows/ci.yml)
[![npm version](https://img.shields.io/npm/v/@ngrs/build.svg?label=%40ngrs%2Fbuild)](https://www.npmjs.com/package/@ngrs/build)
[![License: MIT](https://img.shields.io/badge/License-MIT-orange.svg)](./LICENSE)
[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

> **Official Website & Docs:** [https://ngrs.dev](https://ngrs.dev) · **Browser WASM IDE:** [https://ngrs.dev/sandbox](https://ngrs.dev/sandbox) · **Benchmarks:** [https://ngrs.dev/benchmarks](https://ngrs.dev/benchmarks) · **LLM Reference:** [https://ngrs.dev/llms.txt](https://ngrs.dev/llms.txt)

`ngrs` is an end-to-end **100% Rust** Angular Ivy compiler (`@angular/compiler` + `@angular/compiler-cli`), native Ivy Linker (zero `@babel/core`), 1:1 Rust **Angular Language Server** (`@ngrs/language-server` + VS Code / Zed / Neovim extensions), native **Angular Linter & Codemod Migrator** (`@ngrs/lint`), CLI (`ngrs` / `create-ngrs`), Node.js & Bun N-API toolchain (`@ngrs/compiler`), **Vite 8 + Rolldown** plugin (`@ngrs/vite`), native **Bun** bundler/test/SSR plugin (`@ngrs/bun`), 1:1 Angular CLI compatible build system (`@ngrs/build`), first-class **Nx Monorepo** plugin (`@ngrs/nx`), zero-Webpack **Native Federation** Micro Frontends (`@ngrs/module-federation`), and a **100% Browser-Native WebAssembly Angular IDE** ([`ngrs.dev/sandbox`](https://ngrs.dev/sandbox)), powered in-process by **`tsrs`** (TypeScript 7 in Rust), **`grass_compiler`** (pure-Rust Sass), and **Vite 8 Rolldown** / **Bun**.

---

## End-to-End 100% Rust Pipeline

| Stage | Engine | Language |
| :--- | :--- | :--- |
| **TypeScript Analysis, Scope, Shared `.d.ts` Skeleton Cache & Parallel TCB Type-Checking** | `ngrs_ngtsc` + `tsrs` + `dts_skeleton` | **Rust** |
| **Angular Ivy Template, Defer, i18n & ShadowCss Codegen** | `ngrs_compiler` | **Rust** |
| **Single-Pass Inline & External SCSS / Sass, Global CSS & PostCSS / Tailwind CSS v4** | `grass_compiler` + `styles_pipeline` (`@ngrs/compiler`) | **Rust** (+ workspace PostCSS) |
| **Critical CSS HTML Inlining (`optimization.styles.inlineCritical`)** | `ngrs_compiler::ml_parser` + `styles_pipeline` | **Rust** (zero `beasties`) |
| **Partial-Ivy Library Linking & Production Tree-Shaking (`node_modules`)** | `ngrs_ngtsc::linker` (`@ngrs/compiler`) | **Rust** (zero Babel) |
| **Dependency Pre-Bundling, Production Bundling & Interactive Bundle Treemap (`--analyze`)** | **Vite 8 + Rolldown** (`rolldownOptions`) / **Bun** (`Bun.build`) | **Rust** / **Bun (Native)** |
| **JS & CSS Production Minification** | **Oxc** + **LightningCSS** / **Bun** | **Rust** / **Bun (Native)** |
| **All-in-One IDE Language Server (`ngrs lsp`), Formatter (`ngrs fmt`), Linter & Codemods** | `ngrs_ngtsc::lsp` + `ngrs_ngtsc::fmt` + `ngrs_ngtsc::lint` + `ngrs_ngtsc::migrate` | **Rust** |

---

## Performance Benchmarks (Apple M2, 16 GiB RAM — Angular `21.2.26`)

Real-world head-to-head benchmarks ([`benchmarks/run-benchmarks.mjs`](./benchmarks/run-benchmarks.mjs), [`benchmarks/bench-dev-and-build.mjs`](./benchmarks/bench-dev-and-build.mjs), [`benchmarks/bench-ngmodule.mjs`](./benchmarks/bench-ngmodule.mjs), [`benchmarks/bench-material-enterprise.mjs`](./benchmarks/bench-material-enterprise.mjs)) comparing **`ngrs`** (`rustc 1.100.0`, `lto = "fat"`, `mimalloc-safe` v3, `tsrs 7.1.0-beta.tsrs9`, `grass_compiler`, Vite `8.3.8`, Rolldown `1.2.19`) against the official TypeScript Angular toolchain (`@angular/compiler-cli@21.2.26`, `typescript@5.9.3`, `@babel/core@7.29.13`, `@angular/build@21.2.31`) on identical `strict: true` + `strictTemplates: true` projects:

### Enterprise CLI Production Build, Dev-Server & Component HMR (`@ngrs/build` vs `@angular/build`)

| Enterprise Benchmark Workload | `@ngrs/build` (Rust + Vite 8) | `@angular/build` (Official) | Speedup | Peak RSS (`ngrs` vs Official) |
| :--- | ---: | ---: | ---: | ---: |
| **NgModule Prod Build** — 620 comps (`SharedModule`, `ReactiveForms`, `RxJS`, SCSS) | **0.46s** (`0.56s` cold) | 9.42s (`9.01s` cold) | **`20.63x`** (`16.10x` cold) | **563 MiB** vs 2,023 MiB (**`3.59x` lower**) |
| **Standalone Prod Build** — 2,000 comps (200 lazy routes, ~260k LOC, SCSS) | **0.86s** (`1.21s` cold) | 16.97s (`18.16s` cold) | **`19.78x`** (`15.00x` cold) | **1,046 MiB** vs 1,736 MiB (**`1.66x` lower**) |
| **Angular Material Prod Build** — 600 comps (19 `@angular/material` modules, M3 SCSS, `moment`, `lodash`) | **1.13s** (`1.41s` cold) | 15.46s (`15.31s` cold) | **`13.72x`** (`10.88x` cold) | **915 MiB** vs 2,690 MiB (**`2.94x` lower**) |
| **NgModule Dev-Server Ready** — 620 comps (`ng serve`) | **1.33s–1.81s** | 9.36s | **`5.2x–7.0x`** | **1,109 MiB** vs 1,907 MiB (**`1.72x` lower**) |
| **Standalone Dev-Server Ready** — 2,000 comps (`ng serve`) | **1.63s–1.87s** | 19.89s | **`10.6x–12.2x`** | **1,815 MiB** vs 2,649 MiB (**`1.46x` lower**) |
| **Angular Material Dev-Server Ready** — 600 comps (`ng serve`) | **1.70s–1.98s** | 13.79s | **`7.0x–8.1x`** | **1,605 MiB** vs 2,671 MiB (**`1.66x` lower**) |
| **Dev-Server Component HMR** (`.html` template edit across all 3 enterprise apps) | **31 ms – 180 ms** | 6.65s – 13.55s | **`75x–347x`** | Flat steady RSS (no spikes) |

### Core Compiler, Linker & Incremental Rebuild Microbenchmarks

| Benchmark Workload | `ngrs` (Rust, Multi-Core) | Official Angular (TS) | Speedup | Peak RSS (`ngrs` vs Official) |
| :--- | ---: | ---: | ---: | ---: |
| **AOT + Strict Typecheck — Small App (25 Cmp, 3.3k LOC)** | **43.08 ms** (`min 42.09 ms`) | 1,125.99 ms | **`26.14x`** | **66.6 MiB** vs 427.2 MiB (**`6.42x` lower**) |
| **AOT + Strict Typecheck — Medium App (150 Cmp, 19.5k LOC)** | **89.19 ms** (`min 88.10 ms`) | 2,503.64 ms | **`28.07x`** | **110.9 MiB** vs 590.5 MiB (**`5.32x` lower**) |
| **AOT + Strict Typecheck — Large App (500 Cmp, 64.9k LOC)** | **215.38 ms** (`min 211.18 ms`) | 6,077.68 ms | **`28.22x`** | **208.3 MiB** vs 888.1 MiB (**`4.26x` lower, `-679.8 MiB`**) |
| **AOT + Strict Typecheck — Enterprise App (1,000 Cmp, 129.7k LOC)** | **410.11 ms** (`min 386.23 ms`) | 10,974.52 ms | **`26.76x`** | **332.1 MiB** vs 1,436.3 MiB (**`4.32x` lower, `-1.08 GiB`**) |
| **Partial Ivy Linker — 40 `@angular/*` FESM2022 (`sourceMapping: false`)** | **10.19 ms** (`min 9.98 ms`; `18.96 ms` 1-core) | 318.27 ms | **`31.23x`** | **127.3 MiB** vs 399.1 MiB (**`3.13x` lower**) |
| **Partial Ivy Linker — 40 `@angular/*` FESM2022 (`sourceMapping: true`, 2-hop `.ts` flattened)** | **14.27 ms** (`min 13.58 ms`; `33.71 ms` 1-core) | 344.88 ms | **`24.17x`** | **127.3 MiB** vs 399.1 MiB (**`3.13x` lower**) |
| **Dev Cold Open — 150-Component App (`NgrsProgram`)** | **91.29 ms** | 2,382.05 ms | **`26.09x`** | **193.4 MiB** vs 650.3 MiB (**`3.36x` lower**) |
| **Incremental `.html` Template Rebuild (150-Component App)** | **2.04 ms** (`min 1.92 ms`) | 442.64 ms | **`216.98x`** | **193.4 MiB** vs 650.3 MiB (**`3.36x` lower**) |
| **Incremental `.ts` Class Rebuild (150-Component App)** | **8.29 ms** (`min 8.05 ms`) | 420.25 ms | **`50.69x`** | **193.4 MiB** vs 650.3 MiB (**`3.36x` lower**) |
| **Production CLI Build — 100-Cmp App (`@ngrs/build` vs `@angular/build`)** | **288.69 ms** (`min 275.64 ms`; `313.07 ms` cold) | 3,373.28 ms | **`11.68x`** (`10.77x` cold) | **339.1 MiB** vs 1,518.9 MiB (**`4.48x` warm; `4.11x` cold**) |
| **Production CLI Build — 250 `.scss` Cmp App (`@use` + 25 lazy routes)** | **349.84 ms** (`min 344.95 ms`; `388.72 ms` cold) | 5,215.84 ms | **`14.91x`** (`13.42x` cold) | **433.0 MiB** vs 1,904.8 MiB (**`4.40x` warm; `4.07x` cold, `-1.44 GiB`**) |

See [`benchmarks/README.md`](./benchmarks/README.md) for instructions to reproduce all suites locally.

---

## Workspace Architecture

```text
ngrs/
├── crates/
│   ├── ngrs_compiler/     # Core Angular template, expression, CSS, i18n, Defer & Ivy R3 codegen
│   ├── ngrs_ngtsc/        # Static TypeScript analysis, scope resolution, parallel TCB type-checking,
│   │                      # extended diagnostics, LSP, formatter, linter, codemod migrator, incremental graph, xi18n & linker
│   └── ngrs_wasm/         # wasm32-unknown-unknown compiler, Partial-Ivy linker, npm .tgz unpacker & HTML template LSP
├── bins/
│   └── ngrs/              # Unified 15-command `ngrs` CLI (`init`, `build`, `serve`, `test`, `compile`, `watch`, `xi18n`, `link`, `lsp`, `lint`, `fmt`, `migrate`, `cache`, `new`, `generate`)
├── napi/                  # `@ngrs/compiler` Node.js & Bun N-API native bindings + cross-project `.d.ts` skeleton & unified disk cache
├── npm/                   # Prebuilt `@ngrs/<os>-<cpu>` platform binary packages (darwin/linux/win32)
├── editors/
│   └── vscode/            # Zero-install platform-specific VS Code extension (`ngrs.ngrs-vscode`) + Zed & Neovim configs
├── packages/
│   ├── create-ngrs/       # `npm create ngrs@latest` / `bun create ngrs` zero-dependency project initializer
│   ├── vite/              # `@ngrs/vite` Vite 8 (Rolldown) compiler, Ivy linker & `@ngrs/vite/testing`
│   ├── bun/               # `@ngrs/bun` Native `Bun.build`, isolated `bun test --parallel` & `Bun.serve` SSR
│   ├── build/             # `@ngrs/build` 1:1 `angular.json` builders, `ngrs new`/`generate`/`init`, SSR/Prerender & CLI
│   ├── nx/                # `@ngrs/nx` Nx Monorepo plugin (`createNodesV2`), executors & `application`/`library`/`host`/`remote` generators
│   ├── module-federation/ # `@ngrs/module-federation` Fault-tolerant Native Federation (ESM + Import Maps + Node SSR)
│   ├── language-server/   # `@ngrs/language-server` 1:1 Rust Angular Language Server (`ngrs-lsp`)
│   └── lint/              # `@ngrs/lint` Zero-ESLint native Rust Angular template/TS linter & `@ngrs/lint:lint` builder
├── docs/                  # `https://ngrs.dev` Angular 21 SSG documentation site, `/llms.txt` & Browser WASM `/sandbox`
├── scripts/
│   └── upstream-sync.sh   # Upstream `angular/angular` & `angular/angular-cli` sync & diff tool
└── UPSTREAM.json          # Pinned upstream Angular & Angular CLI commit manifest
```

### Package & Crate Overview

| Target | Responsibility |
| :--- | :--- |
| **`ngrs_compiler`** | HTML/XML/ICU lexer & AST (`ml_parser`), Angular expression parser & validator (`expression_parser`), `ShadowCss` & CSS keyframes/variable scoping, `ConstantPool`, `SelectorMatcher`, XLIFF 1.2 / XLIFF 2.0 / XMB / ARB `i18n` pipeline, `@if`/`@for`/`@switch`/`@let`/`@defer` R3 AST, `TemplatePipeline` (70+ compilation phases with boxed 32-byte `OpNode` & zero-alloc IR visitors), partial linker declarations (`ɵɵngDeclare*`), and JS emitter with source maps. |
| **`ngrs_ngtsc`** | Virtual & OS file systems (`tsrs_vfs`), TypeScript reflection (`TypeScriptReflectionHost`), static `PartialEvaluator`, cached `.d.ts` + local metadata & standalone/`NgModule` scope registries, all 6 Angular decorator handlers (`@Component`, `@Directive`, `@Pipe`, `@Injectable`, `@NgModule`, service DI), parallel Type Check Block (`TCB`) synthesis & `TemplateTypeChecker`, 19 extended template diagnostics (`NG8101`–`NG8119`), All-in-One Angular LSP (`lsp` with coalesced `didChange`, `$/cancelRequest`, inline lint Quick Fixes, formatting & document highlights), Angular HTML & `@if`/`@for`/`@switch`/`@defer` Formatter (`fmt`), native linter (`lint`), bulk codemods including Karma/Jasmine -> Vitest/Bun (`migrate`), HMR codegen, incremental dependency graph, Angular Ivy Linker (`linker`), `perform_compile`, `perform_watch`, `extract_i18n`, and `cli`. |
| **`ngrs` (`bins/ngrs`)** | Unified 14-subcommand native CLI executable supporting `ngrs build`, `ngrs serve`, `ngrs test`, `ngrs compile`, `ngrs watch`, `ngrs xi18n`, `ngrs link`, `ngrs lsp`, `ngrs lint`, `ngrs fmt`, `ngrs migrate`, `ngrs cache`, `ngrs new`, `ngrs generate` (`g`), `ngrs init`, and drop-in `ngc` flags. |
| **`@ngrs/compiler` (`napi/`)** | Zero-IPC Node.js & Bun N-API bindings exposing stateful incremental `NgrsProgram` (with cross-project & `.angular/cache/ngrs-cache.bin` persisted `node_modules/**/*.d.ts` skeleton compaction), single-pass `grass_compiler` Sass + zero-config PostCSS / Tailwind CSS v4 pipeline, `i18n` extraction, `runLspStdio`, `lintProject`, `formatAngularTemplate` / `formatAngularFile` / `formatWorkspace`, `migrateProject`, and multi-core native Angular Ivy linking (`needsLinking` / `linkFile` / `linkFileAsync` / `linkFiles` / `linkFilesAsync`). Prebuilt binaries install automatically via `optionalDependencies` (`@ngrs/darwin-arm64`, `@ngrs/darwin-x64`, `@ngrs/linux-x64-gnu`, `@ngrs/linux-x64-musl`, `@ngrs/linux-arm64-gnu`, `@ngrs/linux-arm64-musl`, `@ngrs/win32-x64`, `@ngrs/win32-arm64`). |
| **`@ngrs/vite` (`packages/vite/`)** | Vite 8 (Rolldown) plugin suite (`ngrs:angular-compiler` + `ngrs:ivy-linker` with `.angular/cache/ngrs-linker` caching) plus `@ngrs/vite/testing` (`happy-dom` Vitest integration + **Turbo `TestBed`** & zero-JIT `shallowComponent()`). |
| **`@ngrs/bun` (`packages/bun/`)** | Native Bun integration: `Bun.build` bundler plugin (`buildAngularWithBun` with `tsconfig.paths` resolution & `vendorBundle` zero-bundle browser ESM Importmap generator), isolated parallel `bun test` preload (`@ngrs/bun/preload` + `@ngrs/bun/testing` with **Turbo `TestBed`**, `shallowComponent()`, zero-import Jasmine/Karma/Vitest globals & per-test DOM sanitizer — **3.1x–11.5x faster** than Node + Vitest), and `Bun.serve` SSR handler (`@ngrs/bun/ssr`). |
| **`@ngrs/build` (`packages/build/`)** | 1:1 `angular.json` Application & Parallel DAG Library (`ng-packagr`) Builders (Vite 8 Rolldown or `"bundler": "bun"`), interactive zero-dep Bundle Treemap Analyzer (`ngrs build --analyze` -> `dist/<project>/stats.html` with Raw / Gzip / Brotli toggle), SSR/SSG (`@angular/ssr` manifests, `getPrerenderParams`, `appShell`, Live Dev-Server SSR), Google/Adobe Fonts CSS inlining, `.xlf`/`.xlf2`/`.xmb`/`.json`/`.arb` i18n localization, Vitest & Bun unit-test runner, `ngrs cache info|clean`, `ng add @ngrs/build`, `ngrs new`, and all 8 `ngrs generate` schematics (`component`, `service`, `directive`, `pipe`, `guard`, `interceptor`, `interface`, `environments`). |
| **`@ngrs/nx` (`packages/nx/`)** | First-class Nx Monorepo plugin (`createNodesV2` computation caching), executors (`application`, `browser-esbuild`, `browser`, `dev-server`, `unit-test`, `extract-i18n`, `package`), and generators (`init`, `application`, `library`, `host`, `remote`). |
| **`@ngrs/module-federation` (`packages/module-federation/`)** | Zero-Webpack Native Federation (ESM + Browser Import Maps + Node HTTP SSR staging + fault-tolerant `initFederation` / `getFederationHealth`) for Angular Micro Frontends with `ngrs-mf init` scaffolding. |
| **`@ngrs/language-server` (`packages/language-server/`)** | All-in-One 1:1 Rust replacement for `@angular/language-service` (`ngrs-lsp --stdio`), supporting coalesced low-latency typing, `$/cancelRequest`, hover, go-to-definition/type-definition, find references, document highlights, completions + auto-import, rename, inline `@ngrs/lint` diagnostics + Quick Fixes & `source.fixAll`, document/range template formatting, folding, semantic tokens, signature help, inlay hints, and zero-install platform-specific VS Code `.vsix` packages (`editors/vscode/`). |
| **`@ngrs/lint` (`packages/lint/`)** | Zero-ESLint multi-core Rust Angular template & TypeScript linter (`@angular-eslint` rule parity, automatic `eslint.config.*` / `.eslintrc*` rule severity discovery, and inline `<!-- eslint-disable -->` / `// eslint-disable-next-line` comment support) with `stylistic`/`json`/`sarif` output and `@ngrs/lint:lint` Architect/Nx builder. |

---

## Quick Start: Existing Angular (`angular.json`) & Nx Workspaces

### 1. One-Command Migration (`ng add` / `nx add`)

Migrate any existing Angular CLI (`angular.json`) or Nx Monorepo workspace in one command (preserving JSONC comments and installing prebuilt native binaries automatically):

```bash
# Angular CLI workspaces (`angular.json`) — optional `--bun` and `--lint` flags
ng add @ngrs/build
npx ngrs init --bun --lint

# Create a brand-new Angular 21+ workspace (`npm create ngrs@latest` or `bun create ngrs`)
npm create ngrs@latest my-app
bun create ngrs my-app --ssr
npx ngrs g component features/orders --on-push

# Nx Monorepos (`nx.json` + `apps/*` + `libs/*`) + Nx generators
npx nx add @ngrs/nx
npx nx g @ngrs/nx:application shop --ssr
npx nx g @ngrs/nx:library shared-ui

# Native Federation Micro Frontends (Angular CLI & Nx — zero Webpack!)
npx ngrs-mf init --type remote --port 4201
npx ngrs-mf init --type shell --port 4200 --remotes mfe-orders=http://localhost:4201/remoteEntry.json
```

See [`packages/module-federation/README.md`](./packages/module-federation/README.md) for full Host/Remote setup, opt-in Nx workspace singleton sharing, lazy on-demand dev-server bundling, and cross-origin live reload (`/@ngrs/mf-hmr`).

Then run standard Angular CLI, Nx, or `ngrs` commands as usual:

```bash
ng serve          # or: npx ngrs serve
ng build          # or: npx ngrs build --configuration production
ng test           # or: npx ngrs test --no-watch   (Vitest + happy-dom, Browser Mode, or Bun `--parallel --isolate`)
ng lint           # or: npx ngrs-lint -p tsconfig.app.json
```

Supported `angular.json` options out of the box:
- Entry points & polyfills: `browser` / legacy `main`, `server`, `ssr`, and `polyfills` (`["zone.js"]` array or legacy string path)
- HTML & global bundles: `index` (`"src/index.html"` or `{ input, output }`), `baseHref`, `deployUrl`, `styles` & `scripts` (strings and `{ input, bundleName, inject }` objects, CSS & SCSS), `inlineStyleLanguage`, `stylePreprocessorOptions.includePaths`, `crossOrigin`, and `subresourceIntegrity`
- Static assets: `assets` (`"public"`, `"src/assets"`, and `{ glob, input, output, ignore }` objects — served via middleware in `serve` and copied in `build`)
- Build & optimization: `fileReplacements` (`replace` / `with`), `define`, `externalDependencies`, `sourceMap`, `optimization`, `outputHashing` (`"none" | "all" | "media" | "bundles"`), and `budgets` (`initial`, `anyComponentStyle`, `any`, `anyScript`, `all`, `allScript`, `bundle`)
- Dev server & unit testing: `buildTarget` / `browserTarget`, `host`, `open`, `ssl` (`sslKey`, `sslCert`), `proxyConfig` (`.json`, `.js`, `.mjs`, `.cjs` with glob contexts & `pathRewrite`), `hmr`, `liveReload`, `headers`, `allowedHosts`, and zero-browser `happy-dom` Vitest unit tests (`@ngrs/build:unit-test`)

---

### 2. Using `@ngrs/build` Builders in `angular.json`

`@ngrs/build` ships `@angular-devkit/architect`-compatible builders in [`packages/build/builders.json`](./packages/build/builders.json) (`application`, `browser-esbuild`, `browser`, `dev-server`, `unit-test`, and `extract-i18n`), so standard `ng build`, `ng serve`, `ng test`, and `ng extract-i18n` delegate directly to `ngrs` + Vite 8 Rolldown:

```jsonc
{
  "projects": {
    "my-app": {
      "projectType": "application",
      "root": "",
      "sourceRoot": "src",
      "architect": {
        "build": {
          "builder": "@ngrs/build:application",
          "options": {
            "browser": "src/main.ts",
            "polyfills": ["zone.js"],
            "tsConfig": "tsconfig.app.json",
            "inlineStyleLanguage": "scss",
            "assets": [{ "glob": "**/*", "input": "public" }],
            "styles": ["src/styles.scss"]
          },
          "configurations": {
            "production": {
              "outputHashing": "all",
              "budgets": [
                { "type": "initial", "maximumWarning": "500kB", "maximumError": "1MB" },
                { "type": "anyComponentStyle", "maximumWarning": "4kB", "maximumError": "8kB" }
              ]
            },
            "development": {
              "optimization": false,
              "sourceMap": true
            }
          },
          "defaultConfiguration": "production"
        },
        "serve": {
          "builder": "@ngrs/build:dev-server",
          "configurations": {
            "production": { "buildTarget": "my-app:build:production" },
            "development": { "buildTarget": "my-app:build:development" }
          },
          "defaultConfiguration": "development"
        },
        "test": {
          "builder": "@ngrs/build:unit-test"
        },
        "extract-i18n": {
          "builder": "@ngrs/build:extract-i18n"
        }
      }
    }
  }
}
```

---

### 3. Standalone `@ngrs/vite` Usage (`vite.config.ts`)

Use `@ngrs/vite` directly in any **Vite 8 (Rolldown)** setup (also backwards-compatible with Vite 6/7) without `angular.json`:

```ts
import { defineConfig } from 'vite';
import angular from '@ngrs/vite';

export default defineConfig({
  plugins: [
    angular({
      tsconfig: './tsconfig.app.json',
      hmr: true,
      inlineStyleLanguage: 'scss',
      stylePreprocessorOptions: {
        includePaths: ['src/styles'],
      },
      fileReplacements: [
        // Optional environment swaps
      ],
    }),
  ],
});
```

`angular()` registers two coordinated Vite plugins:
1. **`ngrs:angular-compiler`** — Opens an incremental multi-core `NgrsProgram` on `tsconfig`, compiles inline and external `.scss`/`.sass` component styles in a single parallel Rust pass (`grass_compiler`), emits Ivy JavaScript + source maps, surfaces Angular (`NGxxxx`) and TypeScript (`TSxxxx`) diagnostics, and performs live component template/style HMR (`/@ng/component`).
2. **`ngrs:ivy-linker`** — Links partially compiled Angular `node_modules` libraries (`ɵɵngDeclare*` -> `ɵɵdefine*`) both during Vite 8 Rolldown dependency pre-bundling (`optimizeDeps.rolldownOptions.plugins` via `ngrs:rolldown-ivy-linker`, with fallback to `optimizeDeps.esbuildOptions.plugins` on Vite 6/7) and during `vite serve` / `vite build` using the native Rust Ivy Linker with persistent `.angular/cache/ngrs-linker` caching (zero `@babel/core`).

---

## Compiler & Linker CLI Usage (`ngrs`)

Alongside `ngrs build`, `ngrs serve`, and `ngrs test`, `ngrs` is 100% drop-in compatible with `ngc` and `ng-xi18n`:

```bash
# Compile an Angular TypeScript project (`full`, `partial`, or `experimental-local` mode)
ngrs -p tsconfig.json
ngrs compile ./tsconfig.app.json --outDir ./dist --declaration --sourceMap

# Type-check templates and extended diagnostics (`NG8xxx`) without emitting files
ngrs -p tsconfig.json --noEmit

# Incremental OS-watched compilation
ngrs watch ./tsconfig.app.json

# Extract i18n messages into XLIFF 1.2 (xlf), XLIFF 2.0 (xlf2), or XMB (xmb)
ngrs xi18n -p tsconfig.json --i18nFormat xlf2 --outFile messages.xlf --locale en-US

# Link partially compiled Angular Ivy JS/MJS packages without Babel
ngrs link ./dist-lib -o ./dist-linked --source-map

# Run the native Rust Angular Language Server (stdio)
ngrs lsp --stdio

# Lint Angular templates & TypeScript in parallel (stylistic, json, or sarif)
ngrs lint -p tsconfig.app.json --format stylistic

# Format Angular `.html` & inline `@Component({ template })` control-flow (`@if`/`@for`/`@switch`/`@defer`)
ngrs fmt
ngrs fmt --check src/

# Generate an interactive zero-dep Bundle Treemap (`dist/<project>/stats.html` with Raw / Gzip / Brotli)
ngrs build --configuration production --analyze

# Inspect or clean `.angular/cache/ngrs-cache.bin` & linker caches
ngrs cache info
ngrs cache clean

# Run bulk Angular AST codemod migrations (`control-flow`, `signals`, `inject`, `standalone`, `unit-test`, `all`)
ngrs migrate all -p tsconfig.app.json --dry-run
ngrs migrate unit-test --runner vitest
ngrs migrate unit-test --runner bun
```

---

## Upstream Angular Synchronization (`upstream-sync.sh` & `UPSTREAM.json`)

[`UPSTREAM.json`](./UPSTREAM.json) records the exact upstream commits of `angular/angular` (`packages/compiler`, `packages/compiler-cli`) and `angular/angular-cli` (`packages/angular/build`, `packages/angular/cli`) mirrored 1:1 by `ngrs`.

Use [`./scripts/upstream-sync.sh`](./scripts/upstream-sync.sh) to inspect new upstream commits, view diffs on tracked paths, pull updates into `_submodules/`, and record newly synced SHAs:

```bash
# 1. Clone `_submodules/angular` and `_submodules/angular-cli` at pinned SHAs if not present
./scripts/upstream-sync.sh ensure

# 2. Fetch upstream and list new commits touching tracked compiler/CLI paths since UPSTREAM.json
./scripts/upstream-sync.sh status

# 3. Inspect exact upstream git diffs since the pinned SHA (all or a specific repo)
./scripts/upstream-sync.sh diff angular
./scripts/upstream-sync.sh diff angular-cli

# 4. Fast-forward `_submodules/*` to latest `origin/main` to mirror changes into Rust / packages/*
./scripts/upstream-sync.sh pull

# 5. After verifying all tests, update `UPSTREAM.json` with the new HEAD SHAs
./scripts/upstream-sync.sh record
```

---

## Node.js N-API Reference (`@ngrs/compiler`)

```js
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);

const {
  NgrsProgram,
  compileTemplate,
  shimStyles,
  compileSass,
  compileSassWithDeps,
  compileSassString,
  transformAngularFiles,
  compileProjectOnDisk,
  extractI18nFromTemplate,
  extractI18nForProject,
  needsLinking,
  linkFile,
  linkFileAsync,
  linkFiles,
  linkFilesAsync,
  runLspStdio,
  lintProject,
  formatAngularTemplate,
  formatAngularFile,
  formatWorkspace,
  migrateProject,
  dtsSkeletonCacheStats,
  dtsSkeletonCacheClear,
  version,
} = require('@ngrs/compiler');

// Stateful incremental project compiler (used by @ngrs/vite & @ngrs/build)
const compiler = NgrsProgram.open('./tsconfig.app.json', {
  hmr: true,
  sourceMap: true,
  inlineStyleLanguage: 'scss',
  fileReplacements: [{ replace: 'src/env.ts', with: 'src/env.prod.ts' }],
});
const mainMod = compiler.getEmittedModule('src/main.ts'); // { code, map }
const rebuild = compiler.rebuild(['src/app/app.component.html']);
```

---

## Development & Verification

```bash
# Install Node workspace dependencies (Vite 8 + Rolldown + happy-dom)
npm install

# Type-check & lint Rust workspace with zero warnings
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings

# Build release CLI (`bins/ngrs`) and N-API addon (`@ngrs/compiler` -> `npm/<target>/`)
cargo build --release -p ngrs
npm run build:napi

# Run full Rust unit & conformance test suite
cargo test --workspace

# Run @ngrs/vite, @ngrs/build, @ngrs/nx & @ngrs/module-federation E2E test suites + CI performance/RSS smoke gate + cleanroom tarball verification
npm test
npm run bench:smoke
npm run pack:verify
```
