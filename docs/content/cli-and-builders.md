---
title: CLI & Builder Options
section: Reference
order: 5
description: Complete flag, schema, and environment variable reference for the 15-command ngrs CLI and all 7 @ngrs/build & @ngrs/lint Architect builders.
---

# CLI & Builder Options Reference

`@ngrs/build` provides both the unified **`ngrs` CLI** (`npx ngrs <command>`) and **1:1 Angular Architect builders** (`npx ng <command>` or `npx nx <target>`) configured in `angular.json` / `project.json`.

## Unified `ngrs` CLI Commands

| Command | Alias | Purpose |
| :--- | :--- | :--- |
| `ngrs init [project]` | — | Migrate `angular.json` / `workspace.json` & `package.json` to `@ngrs/build` |
| `ngrs new <name>` | `n` | Scaffold a standalone Angular 21+ workspace (`npm create ngrs@latest <name>`) |
| `ngrs generate <type> <name>` | `g` | Generate `component`, `service`, `pipe`, `directive`, `guard`, `interceptor`, `interface`, `environments` |
| `ngrs build [project]` | `b` | Run production browser, SSR, SSG prerender, or `ng-packagr` library build |
| `ngrs serve [project]` | `s`, `dev` | Start Vite 8 (Rolldown) or pure-Bun dev-server with Component HMR |
| `ngrs test [project]` | `t` | Execute unit tests via Vitest 4 (`happy-dom` / `jsdom`) or `bun test` |
| `ngrs compile` | *(default)* | Direct `ngc`-compatible TypeScript + Angular Ivy AOT compilation |
| `ngrs watch` | — | Incremental Rust AOT file-watching compiler |
| `ngrs link <file-or-dir>` | — | Link Partial-Ivy FESM2022 `.mjs`/`.js` files in-place or to an output directory |
| `ngrs xi18n [project]` | `extract-i18n` | Extract `$localize` & template `i18n` messages (`xlf`, `xlf2`, `xmb`, `json`, `arb`) |
| `ngrs lint [project]` | — | Multi-core Rust Angular template & TypeScript linter (`--fix`, `--format sarif`) |
| `ngrs fmt [paths...]` | `format` | Format Angular `.html` templates and inline `@Component` templates (`--check`) |
| `ngrs migrate <schematic>` | — | Run bulk Rust AST codemods (`control-flow`, `signal-inputs`, `signal-queries`, `inject`, `self-closing-tags`, `all`) |
| `ngrs lsp` | — | Launch the JSON-RPC `stdio` Angular Language Server (LSP 3.17) |
| `ngrs cache <action>` | — | Inspect (`info`), compact (`compact`), or clear (`clean`) `.angular/cache/ngrs-cache.bin` |

---

## `@ngrs/build:application` Schema Options

Configured under `projects.<name>.architect.build.options` in `angular.json` (also compatible with `browser-esbuild` and `browser` facades):

| Option | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `browser` *(or `main`)* | `string` | *(required)* | Entry TypeScript file for the browser bundle (e.g. `"src/main.ts"`). |
| `index` | `string \| { input: string, output?: string } \| false` | `"src/index.html"` | HTML entry template, custom input/output mapping, or `false` to skip HTML generation. |
| `tsConfig` | `string` | `"tsconfig.app.json"` | Path to the project's TypeScript configuration file. |
| `outputPath` | `string \| { base: string, browser?: string, server?: string, media?: string }` | `"dist/<project>"` | Output directory (emits `browser/` and optional `server/` subdirectories). |
| `polyfills` | `string[] \| string` | `[]` | Polyfill modules or scripts (e.g. `["zone.js", "@angular/localize/init"]`). Omit for zoneless apps. |
| `bundler` | `"vite" \| "bun"` | `"vite"` | Bundler backend: Vite 8 Rolldown (`"vite"`) or native `Bun.build` (`"bun"`, or CLI `--bun`). |
| `assets` | `Array<string \| { glob: string, input: string, output?: string, ignore?: string[] }>` | `[]` | Static files copied to output during `build` and served on-the-fly during `serve`. |
| `styles` | `Array<string \| { input: string, bundleName?: string, inject?: boolean }>` | `[]` | Global `.css` / `.scss` / `.sass` stylesheets compiled by Rust `grass_compiler` + PostCSS. |
| `scripts` | `Array<string \| { input: string, bundleName?: string, inject?: boolean }>` | `[]` | Global classic JavaScript files bundled or emitted as standalone named scripts. |
| `inlineStyleLanguage` | `"css" \| "scss" \| "sass"` | `"css"` | Preprocessor language for `@Component({ styles: [...] })` inline styles. |
| `stylePreprocessorOptions` | `{ includePaths?: string[], sass?: object }` | `{}` | Additional lookup directories for `@use` / `@import` Sass partials. |
| `fileReplacements` | `Array<{ replace: string, with: string }>` | `[]` | Virtual source file substitutions (e.g. `environment.ts` -> `environment.prod.ts`). |
| `optimization` | `boolean \| { scripts?: boolean, styles?: boolean \| { minify?: boolean, inlineCritical?: boolean }, fonts?: boolean \| { inline?: boolean } }` | `true` (prod) | Controls Oxc JS minification, LightningCSS minification, Rust critical CSS inlining, and Google/Adobe Fonts CSS inlining. |
| `outputHashing` | `"none" \| "all" \| "media" \| "bundles"` | `"none"` (`"all"` in prod) | Content-hash mode for cache-busting emitted filenames. |
| `sourceMap` | `boolean \| { scripts?: boolean, styles?: boolean, hidden?: boolean, vendor?: boolean }` | `false` (`true` in dev) | Emit V3 source maps for application scripts, styles, and linked vendor libraries. |
| `budgets` | `Array<{ type: string, name?: string, baseline?: string, maximumWarning?: string, maximumError?: string }>` | `[]` | Size budgets (`initial`, `anyComponentStyle`, `any`, `anyScript`, `all`, `allScript`, `bundle`). |
| `server` | `string` | `undefined` | Server entry point (e.g. `"src/main.server.ts"`) enabling SSR bundle compilation. |
| `ssr` | `boolean \| { entry?: string }` | `false` | Enables Express / Node / Edge SSR entry bundling (e.g. `{ "entry": "src/server.ts" }`). |
| `prerender` | `boolean \| { discoverRoutes?: boolean, routesFile?: string, routes?: string[] }` | `false` | Static Site Generation (SSG): renders routes at build time into `browser/<route>/index.html`. |
| `outputMode` | `"static" \| "server"` | `undefined` | Angular 19–21 unified output mode (`"static"` for pure SSG, `"server"` for hybrid SSR + SSG). |
| `appShell` | `boolean` | `false` | Renders the Angular App Shell route into the fallback `index.html`. |
| `localize` | `boolean \| string[]` | `false` | Multi-locale build (`true` for all configured `i18n.locales`, or `["en", "vi"]`). |
| `serviceWorker` | `boolean \| string` | `false` | Generates Angular PWA `ngsw.json` + copies `ngsw-worker.js` (default config `"ngsw-config.json"`). |
| `webWorkerTsConfig` | `string` | `undefined` | Bundles `new Worker(new URL('./app.worker', import.meta.url))` workers with Rolldown. |
| `define` | `Record<string, string>` | `{}` | Compile-time global constant replacements (must be valid JSON/JS expressions). |
| `externalDependencies` | `string[]` | `[]` | Module specifiers left external (unbundled) in browser and server outputs. |
| `baseHref` / `deployUrl` | `string` | `undefined` | Rewrites `<base href="...">` and asset/chunk URL prefixes in `index.html`. |
| `subresourceIntegrity` | `boolean` | `false` | Computes and injects SHA-384 `integrity="sha384-..."` hashes onto `<script>` and `<link>` tags. |
| `crossOrigin` | `"none" \| "anonymous" \| "use-credentials"` | `"none"` | Adds `crossorigin` attributes to generated `<script>` and `<link>` tags. |
| `namedChunks` | `boolean` | `false` | Uses human-readable source names for lazy-loaded chunks. |
| `statsJson` | `boolean` | `false` | Writes Rollup/Vite-compatible `stats.json` bundle metadata to `outputPath`. |
| `analyze` | `boolean \| string` | `false` | Generates an interactive zero-dependency HTML treemap (`stats.html` with Raw / Gzip / Brotli toggle). |
| `deleteOutputPath` | `boolean` | `true` | Cleans `outputPath` prior to writing new build artifacts. |

---

## `@ngrs/build:dev-server` Options

Configured under `projects.<name>.architect.serve.options` or via `ngrs serve` CLI flags:

| Option / CLI Flag | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `buildTarget` (`--build-target`) | `string` | `"<project>:build:development"` | Target specification `"project:target[:configuration]"` (legacy `browserTarget` also accepted). |
| `port` (`-p, --port`) | `number` | `4200` *(or `$PORT`)* | TCP port to listen on (`0` selects an ephemeral free port). |
| `host` (`--host`) | `string` | `"localhost"` | Network interface to bind (`"0.0.0.0"` to expose on LAN/Docker). |
| `hmr` (`--hmr` / `--no-hmr`) | `boolean` | `true` | Enables live Angular Component HMR (`ɵɵreplaceMetadata`) and instant CSS hot-swapping. |
| `liveReload` (`--no-live-reload`) | `boolean` | `true` | Reloads page automatically when non-HMR files (`main.ts`, `index.html`) change. |
| `proxyConfig` (`--proxy-config`) | `string` | `undefined` | Path to `proxy.conf.json`, `.js`, `.mjs`, or `.cjs` (supports array/glob contexts & `pathRewrite`). |
| `ssl` / `sslKey` / `sslCert` | `boolean / string` | `false` | Serves over HTTPS using auto-generated or custom PEM key/certificate files. |
| `open` (`-o, --open`) | `boolean` | `false` | Opens the served URL in the system default browser on startup. |
| `servePath` (`--serve-path`) | `string` | `undefined` | URL pathname prefix under which the app is served. |
| `allowedHosts` (`--allowed-hosts`) | `string[] \| true` | `[]` | Permitted `Host` headers (or `true` to allow all tunnel/reverse-proxy hosts). |
| `headers` | `Record<string, string>` | `{}` | Custom HTTP response headers attached to dev-server responses (e.g. COOP/COEP). |
| `poll` (`--poll <ms>`) | `number` | `undefined` | Enables filesystem polling interval in ms (useful inside WSL2 / Docker bind mounts). |
| `bundler` (`--bun`) | `"vite" \| "bun"` | `"vite"` | Set `"bun"` (or pass `--bun`) to launch the pure-Bun zero-disk dev-server (`@ngrs/bun/dev-server`). |

---

## `@ngrs/build:unit-test` Options

Configured under `projects.<name>.architect.test.options` or via `ngrs test`:

| Option / CLI Flag | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `runner` (`--runner`) | `"vitest" \| "bun"` | `"vitest"` | Test execution engine: Vitest 4 (`"vitest"`) or native parallel `bun test` (`"bun"`). |
| `tsConfig` | `string` | `"tsconfig.spec.json"` | TypeScript config used to compile `.ts` and `.spec.ts` files. |
| `setupFiles` | `string[]` | `[]` | Custom test setup scripts executed after `TestBed` initialization. |
| `providersFile` | `string` | `undefined` | Module default-exporting global `Provider[]` injected into every `TestBed` test. |
| `environment` (`--environment`) | `"happy-dom" \| "jsdom"` | `"happy-dom"` | DOM implementation (`jsdom` is auto-respected if installed in `package.json`). |
| `include` / `exclude` | `string[]` | `["**/*.spec.ts"]` | Glob patterns selecting or excluding spec files. |
| `filter` (`--filter`) | `string` | `undefined` | Substring/regex test-name filter (`-t`). |
| `coverage` (`--coverage`) | `boolean` | `false` | Collects V8 code coverage mapped accurately back to original `.ts` & `.html` files. |
| `reporters` (`--reporters`) | `string[]` | `["default"]` | Test reporters (e.g. `["default", "junit", "json"]`). |
| `watch` (`-w` / `--no-watch`) | `boolean` | `false` | Re-runs affected specs interactively on file save. |
| `browsers` / `headless` | `string[] / boolean` | `undefined / true` | Runs specs in real Playwright browsers via Vitest Browser Mode when `browsers` is set. |

---

## `@ngrs/build:ng-packagr`, `extract-i18n` & `@ngrs/lint:lint`

- **`@ngrs/build:ng-packagr`**: Accepts `{ project: "projects/my-lib/ng-package.json", tsConfig: "projects/my-lib/tsconfig.lib.prod.json", watch?: boolean }`. Compiles primary & secondary entry points (`my-lib/button`, `my-lib/table`) in topological DAG order into Angular Package Format (`fesm2022/*.mjs` + `.d.ts` + copied `assets`).
- **`@ngrs/build:extract-i18n`**: Accepts `{ buildTarget?: string, format?: "xlf" | "xlf2" | "xmb" | "json" | "arb", outputPath?: string, outFile?: string }`.
- **`@ngrs/lint:lint`**: Accepts `{ tsConfig?: string, lintFilePatterns?: string[], fix?: boolean, cache?: boolean, maxWarnings?: number, format?: "stylish" | "json" | "sarif" }`. Automatically reads rule severities from `eslint.config.*` / `.eslintrc*` and honors `<!-- eslint-disable -->` / `// eslint-disable-next-line`.

---

## Environment Variables (Compiler & Memory Tuning)

| Variable | Values | Effect |
| :--- | :--- | :--- |
| `NGRS_FAST` | `1` / `true` | Enables `tsrs` lazy `.d.ts` binding + locality optimizations for maximum cold-build throughput. |
| `NGRS_TYPECHECK` *(or `NG_BUILD_TYPE_CHECK`)* | `0` / `false` | Skips `.ngtypecheck.ts` synthesis and full semantic checking during dev-server iteration for minimal RAM. |
| `NGRS_MAX_MEMORY` | e.g. `"2048MB"` or `"2GB"` | Automatically recycles internal `tsrs` checker arenas and calls OS page purging (`purgeMemory()`) when RSS crosses the threshold. |
| `NGRS_TIMING` | `1` | Prints per-phase Rust profiler timings (parse, scope, TCB, Ivy emit, Sass, linker, disk cache). |
| `BUN_BIN` | `/path/to/bun` | Overrides the `bun` executable path when `--bun` delegates from Node.js to Bun. |
