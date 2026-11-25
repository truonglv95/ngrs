# `ngrs` — 100% Rust Angular Compiler, Linker, Vite 8 (Rolldown) Plugin & CLI

`ngrs` is an end-to-end **100% Rust** Angular Ivy compiler (`@angular/compiler` + `@angular/compiler-cli`), native Ivy Linker (zero `@babel/core`), CLI (`ngrs` / `ngc` / `ng-xi18n`), Node.js N-API toolchain (`@ngrs/napi`), **Vite 8 + Rolldown** plugin (`@ngrs/vite`), and 1:1 Angular CLI compatible build system (`@ngrs/build`), powered in-process by **`tsrs`** (TypeScript 7 in Rust) and **Vite 8's native Rust Rolldown bundler** (Rolldown + Oxc + LightningCSS).

---

## End-to-End 100% Rust Pipeline

| Stage | Engine | Language |
| :--- | :--- | :--- |
| **TypeScript Analysis, Scope & TCB Type-Checking** | `ngrs_ngtsc` + `tsrs` | **Rust** |
| **Angular Ivy Template, Defer, i18n & ShadowCss Codegen** | `ngrs_compiler` | **Rust** |
| **Partial-Ivy Library Linking (`node_modules`)** | `ngrs_ngtsc::linker` (`@ngrs/napi`) | **Rust** (zero Babel) |
| **Dependency Pre-Bundling & Production Bundling** | **Vite 8 + Rolldown** (`rolldownOptions`) | **Rust** |
| **JS & CSS Production Minification** | **Oxc** + **LightningCSS** | **Rust** |

---

## Performance Benchmarks (Apple M2, 16 GiB RAM — Angular `21.2.26`)

Real-world head-to-head benchmarks ([`benchmarks/run-benchmarks.mjs`](file:///Users/truong/Documents/product/ngrs/benchmarks/run-benchmarks.mjs), raw data in [`benchmarks/results.json`](file:///Users/truong/Documents/product/ngrs/benchmarks/results.json)) comparing **`ngrs`** (`rustc 1.100.0`, `lto = "fat"`, `tsrs`, Vite `8.3.8`, Rolldown `1.2.19`) against the official TypeScript Angular toolchain (`@angular/compiler-cli@21.2.26`, `typescript@5.9.3`, `@babel/core@7.29.13`, `@angular/build@21.2.31`) on identical `strict: true` + `strictTemplates: true` projects:

| Benchmark Workload | `ngrs` (Rust, Multi-Core) | Official Angular (TS) | Speedup | Peak RSS (`ngrs` vs Official) |
| :--- | ---: | ---: | ---: | ---: |
| **AOT + Strict Typecheck — Small App (25 Cmp, 3.3k LOC)** | **149.75 ms** | 1,117.05 ms | **`7.46x`** | **94.8 MiB** vs 426.1 MiB (**`4.49x` lower**) |
| **AOT + Strict Typecheck — Medium App (150 Cmp, 19.5k LOC)** | **537.48 ms** | 2,622.49 ms | **`4.88x`** | **273.6 MiB** vs 589.6 MiB (**`2.16x` lower**) |
| **AOT + Strict Typecheck — Large App (500 Cmp, 64.9k LOC)** | **1,754.54 ms** | 6,168.37 ms | **`3.52x`** | **783.8 MiB** vs 888.0 MiB (**`1.13x` lower**) |
| **Partial Ivy Linker — 40 `@angular/*` FESM2022 (`sourceMapping: false`)** | **39.12 ms** | 307.98 ms | **`7.87x`** | **124.3 MiB** vs 399.7 MiB (**`3.22x` lower**) |
| **Partial Ivy Linker — 40 `@angular/*` FESM2022 (`sourceMapping: true`)** | **142.52 ms** | 335.01 ms | **`2.35x`** | **124.3 MiB** vs 399.7 MiB (**`3.22x` lower**) |
| **Incremental `.html` Template Rebuild (150-Component App)** | **12.36 ms** | 418.56 ms | **`33.86x`** | **390.1 MiB** vs 652.4 MiB (**`1.67x` lower**) |
| **Incremental `.ts` Class Rebuild (150-Component App)** | **72.25 ms** | 415.05 ms | **`5.74x`** | **390.1 MiB** vs 652.4 MiB (**`1.67x` lower**) |
| **Production CLI Build — 100-Cmp App (`@ngrs/build` vs `@angular/build`)** | **813.13 ms** | 3,390.74 ms | **`4.17x`** | **551.0 MiB** vs 1,535.5 MiB (**`2.79x` lower**) |

See [`benchmarks/README.md`](file:///Users/truong/Documents/product/ngrs/benchmarks/README.md) for instructions to reproduce all suites locally.

---

## Workspace Architecture

```text
ngrs/
├── crates/
│   ├── ngrs_compiler/   # Core Angular template, expression, CSS, i18n, Defer & Ivy R3 codegen
│   └── ngrs_ngtsc/      # Static TypeScript analysis, scope resolution, TCB template type-checking,
│                        # extended diagnostics, incremental graph, watch mode, xi18n, linker & CLI
├── bins/
│   └── ngrs/            # Native `ngrs` CLI binary (`build`, `serve`, `compile`, `watch`, `xi18n`, `link`)
├── napi/                # `@ngrs/napi` Node.js N-API native bindings (`cdylib`)
├── packages/
│   ├── vite/            # `@ngrs/vite` Vite 8 (Rolldown) compiler & native Rust Ivy linker plugins
│   └── build/           # `@ngrs/build` 1:1 `angular.json` Application Builder, Vite 8 Dev-Server & CLI
├── scripts/
│   └── upstream-sync.sh # Upstream `angular/angular` & `angular/angular-cli` sync & diff tool
└── UPSTREAM.json        # Pinned upstream Angular & Angular CLI commit manifest
```

### Package & Crate Overview

| Target | Responsibility |
| :--- | :--- |
| **`ngrs_compiler`** | HTML/XML/ICU lexer & AST (`ml_parser`), Angular expression parser & validator (`expression_parser`), `ShadowCss` & CSS keyframes/variable scoping, `ConstantPool`, `SelectorMatcher`, XLIFF 1.2 / XLIFF 2.0 / XMB `i18n` pipeline, `@if`/`@for`/`@switch`/`@let`/`@defer` R3 AST, `TemplatePipeline` (70+ compilation phases), partial linker declarations (`ɵɵngDeclare*`), and JS emitter with source maps. |
| **`ngrs_ngtsc`** | Virtual & OS file systems (`tsrs_vfs`), TypeScript reflection (`TypeScriptReflectionHost`), static `PartialEvaluator`, `.d.ts` + local metadata & standalone/`NgModule` scope registries, all 6 Angular decorator handlers (`@Component`, `@Directive`, `@Pipe`, `@Injectable`, `@NgModule`, service DI), Type Check Block (`TCB`) synthesis & `TemplateTypeChecker`, 19 extended template diagnostics (`NG8101`–`NG8119`), HMR codegen, incremental dependency graph, Angular Ivy Linker (`linker`), `perform_compile`, `perform_watch`, `extract_i18n`, and `cli`. |
| **`ngrs` (`bins/ngrs`)** | Unified native CLI executable supporting `ngrs build`, `ngrs serve`, `ngrs compile`, `ngrs watch`, `ngrs xi18n`, `ngrs link`, and drop-in `ngc` flags. |
| **`@ngrs/napi` (`napi/`)** | Zero-IPC Node.js N-API bindings exposing stateful incremental `NapiProjectCompiler`, template/style compilation, `i18n` extraction, and native Angular Ivy linking (`needsLinking` / `linkFile`). |
| **`@ngrs/vite` (`packages/vite/`)** | Vite 8 (Rolldown) plugin suite (`ngrs:angular-compiler` + `ngrs:ivy-linker`) compiling Angular TypeScript, templates, and `.scss` stylesheets incrementally with live HMR while linking `node_modules` Angular packages in native Rust via `optimizeDeps.rolldownOptions.plugins` (with Vite 6/7 `esbuildOptions` fallback). |
| **`@ngrs/build` (`packages/build/`)** | 1:1 `angular.json` Application Builder (`build.rolldownOptions` + Oxc + LightningCSS), Vite 8 Dev-Server (`serveApplication`), and `@angular-devkit/architect` builders (`application`, `browser-esbuild`, `browser`, `dev-server`, `extract-i18n`). |

---

## Quick Start: Existing Angular (`angular.json`) Projects

### 1. Zero-Config `ngrs serve` & `ngrs build`

Run `ngrs serve` or `ngrs build` directly inside **any existing Angular 15–21+ workspace** (`@angular/build:application`, `@angular-devkit/build-angular:browser-esbuild`, or `@angular-devkit/build-angular:browser`) **with zero edits to `angular.json`**:

```bash
# Start the Vite 8 (Rolldown) dev server with Angular HMR (defaults to `development` configuration)
ngrs serve
ngrs serve my-app --open --proxy-config proxy.conf.json

# Build optimized Rolldown production bundles into dist/<project>/browser/ (defaults to `production` configuration)
ngrs build
ngrs build my-app -c production --base-href /app/ --source-map
```

Supported `angular.json` options out of the box:
- Entry points & polyfills: `browser` / legacy `main`, `server`, `ssr`, and `polyfills` (`["zone.js"]` array or legacy string path)
- HTML & global bundles: `index` (`"src/index.html"` or `{ input, output }`), `baseHref`, `deployUrl`, `styles` & `scripts` (strings and `{ input, bundleName, inject }` objects, CSS & SCSS), `stylePreprocessorOptions.includePaths`, `crossOrigin`, and `subresourceIntegrity`
- Static assets: `assets` (`"public"`, `"src/assets"`, and `{ glob, input, output, ignore }` objects — served via middleware in `serve` and copied in `build`)
- Build & optimization: `fileReplacements` (`replace` / `with`), `define`, `externalDependencies`, `sourceMap`, `optimization`, `outputHashing` (`"none" | "all" | "media" | "bundles"`), and `budgets` (`initial`, `anyComponentStyle`, `any`, `anyScript`, `all`, `allScript`, `bundle`)
- Dev server: `buildTarget` / `browserTarget`, `host`, `open`, `ssl` (`sslKey`, `sslCert`), `proxyConfig` (`.json`, `.js`, `.mjs`, `.cjs` with glob contexts & `pathRewrite`), `hmr`, `liveReload`, `headers`, and `allowedHosts`

---

### 2. Using `@ngrs/build` Builders in `angular.json` (`ng build` / `ng serve`)

`@ngrs/build` ships `@angular-devkit/architect`-compatible builders in [`builders.json`](file:///Users/truong/Documents/product/ngrs/packages/build/builders.json) (`application`, `browser-esbuild`, `browser`, `dev-server`, and `extract-i18n`), so standard `ng build`, `ng serve`, and `ng extract-i18n` delegate directly to `ngrs` + Vite 8 Rolldown:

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
1. **`ngrs:angular-compiler`** — Opens an incremental multi-core `NapiProjectCompiler` on `tsconfig`, preprocesses external `.scss`/`.sass` component `styleUrls`, emits Ivy JavaScript + source maps, surfaces Angular (`NGxxxx`) and TypeScript (`TSxxxx`) diagnostics, and performs live component template/style HMR (`/@ng/component`).
2. **`ngrs:ivy-linker`** — Links partially compiled Angular `node_modules` libraries (`ɵɵngDeclare*` -> `ɵɵdefine*`) both during Vite 8 Rolldown dependency pre-bundling (`optimizeDeps.rolldownOptions.plugins` via `ngrs:rolldown-ivy-linker`, with fallback to `optimizeDeps.esbuildOptions.plugins` on Vite 6/7) and during `vite serve` / `vite build` using the native Rust Ivy Linker (zero `@babel/core`).

---

## Compiler & Linker CLI Usage (`ngrs`)

Alongside `ngrs build` and `ngrs serve`, `ngrs` is 100% drop-in compatible with `ngc` and `ng-xi18n`:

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
```

---

## Upstream Angular Synchronization (`upstream-sync.sh` & `UPSTREAM.json`)

[`UPSTREAM.json`](file:///Users/truong/Documents/product/ngrs/UPSTREAM.json) records the exact upstream commits of `angular/angular` (`packages/compiler`, `packages/compiler-cli`) and `angular/angular-cli` (`packages/angular/build`, `packages/angular/cli`) mirrored 1:1 by `ngrs`.

Use [`./scripts/upstream-sync.sh`](file:///Users/truong/Documents/product/ngrs/scripts/upstream-sync.sh) to inspect new upstream commits, view diffs on tracked paths, pull updates into `_submodules/`, and record newly synced SHAs:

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

## Node.js N-API Reference (`@ngrs/napi`)

```js
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);

const {
  NapiProjectCompiler,
  compileTemplate,
  shimStyles,
  transformAngularFiles,
  compileProjectOnDisk,
  extractI18nFromTemplate,
  extractI18nForProject,
  needsLinking,
  linkFile,
  linkFileAsync,
  version,
} = require('@ngrs/napi');

// Stateful incremental project compiler (used by @ngrs/vite & @ngrs/build)
const compiler = NapiProjectCompiler.open('./tsconfig.app.json', {
  hmr: true,
  sourceMap: true,
  fileReplacements: [{ replace: 'src/env.ts', with: 'src/env.prod.ts' }],
});
const mainJs = compiler.getEmittedJs('src/main.ts');
const rebuild = compiler.rebuild(['src/app/app.component.html']);
```

---

## Development & Verification

```bash
# Install Node workspace dependencies (Vite 8 + Rolldown)
npm install

# Type-check & lint Rust workspace with zero warnings
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings

# Build native CLI (`bins/ngrs`) and N-API addon (`napi/`)
cargo build -p ngrs_napi -p ngrs

# Run Rust test suite
perl -e 'alarm 180; exec @ARGV' cargo test --workspace

# Run @ngrs/vite and @ngrs/build Vite 8 (Rolldown) E2E test suites
perl -e 'alarm 120; exec @ARGV' npm test
```
