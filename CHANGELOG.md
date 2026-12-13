# Changelog

All notable changes across the `ngrs` Rust crates (`ngrs_compiler`, `ngrs_ngtsc`, `ngrs_wasm`, `ngrs`), N-API addon (`@ngrs/compiler`), Vite plugin (`@ngrs/vite`), Bun integration (`@ngrs/bun`), Angular CLI builders (`@ngrs/build`, `create-ngrs`), Language Server (`@ngrs/language-server`), Linter (`@ngrs/lint`), Nx plugin (`@ngrs/nx`), Native Federation (`@ngrs/module-federation`), and `https://ngrs.dev` are documented in this file.

## [Unreleased]

### Added & Fixed
- **100% Upstream Submodule E2E, Builder Conformance & WASM Test Parity (`tests/integration/*`, `tests/conformance/*`, `tests/UPSTREAM_PARITY_MATRIX.md`)**:
  - Ported all applicable End-to-End (`integration` & `e2e`) and 151 non-Karma `@angular/build` option/behavior conformance suites from `_submodules/angular` and `_submodules/angular-cli`, plus automated Node-side regression tests for all 10 `ngrs_wasm` browser exports and CI `wasm-pack` gating.
- **Angular 21 `@ngrs/build:library` Builder & Migration Alias**:
  - Added `@ngrs/build:library` (`./builders/library`), `ng add` / `ngrs init` / `@ngrs/nx` migration from `@angular/build:library`, `keepLifecycleScripts`, `allowedNonPeerDependencies`, and full `--no-*` negated CLI flags.
- **Builder & Vite 8 Parity Fixes**:
  - Added `security.autoCsp` hash-based strict-dynamic CSP generation, custom asset `options.loader` (`text`, `binary`, `file`, `dataurl`, `base64`, `empty`), Dart Sass `pkg:` `NodePackageImporter` + `package.json` `"style"`/`"sass"` export resolution (e.g. `@angular/material/prebuilt-themes/azure-blue.css`), `/*#__PURE__*/` TS-decorator tree-shaking for `sideEffects: false` APF libraries, local APF `tsconfig.json` `paths` resolution, zero-dependency self-signed X.509v3 TLS for `ngrs serve --ssl`, `extract-i18n` `json`/`arb` + `.ts` `$localize` scanning, `i18n` `subPath` vs absolute `baseHref`, and Vite 8 dev-server Oxc type-stripping + `define` injection.

## [0.3.31] - 2026-12-13

### Added
- **Official Documentation Site (`https://ngrs.dev`), Lazy SSG Routing & AI-Ready `/llms.txt`**:
  - Built and prerendered 10 comprehensive documentation guides with `@ngrs/build:application` SSG (`Getting Started`, `Migration Guide`, `Architecture`, `CLI & Builders`, `Vite 8 & Bun`, `Nx & Native Federation`, `Editor Extensions (LSP)`, `Browser Sandbox & WASM`, `Benchmarks`, `Deploy to Cloudflare`), lazy-loaded routes, dynamic SEO/OpenGraph tags, `sitemap.xml`, `robots.txt`, `Copy Markdown for AI`, `Edit on GitHub`, full-text `⌘K` search with excerpts, and auto-generated `/llms.txt` + `/llms-full.txt`.
- **Browser-Native Angular 21 + Rust/WASM Container IDE (`https://ngrs.dev/sandbox` & `crates/ngrs_wasm`)**:
  - Compiled `ngrs_ngtsc`, `ngrs_compiler`, `grass_compiler` (SCSS), and `flate2 + tar` npm tarball unpacker to `wasm32-unknown-unknown` (`ngrs_wasm`), paired with the Dockrs Rust/WASM Micro-Kernel and Service Worker virtual localhost (`/__dockrs_preview__/3000/`).
  - Full real npm tarball hydration (`npm install`, `npm uninstall`, `ng add @angular/material`) with recursive multi-level dependencies, IndexedDB package caching, and in-browser Partial-Ivy linking (`link_angular_js` with `linker_jit_mode` & Angular 22 `ɵɵdefineService` support for `@angular/material` & `@angular/cdk`).
  - Save-driven Component HMR (`Cmd/Ctrl + S` via `ɵɵreplaceMetadata`), `.html` -> `.ts` Go-to-Definition & completions, live Monaco diagnostics markers + `PROBLEMS` & Runtime `CONSOLE` panels, `Shift + Alt + F` Rust HTML template formatting (`format_angular_html`), `Cmd/Ctrl + P` Quick Open, `ng generate` (`c/s/p/d/guard/interceptor`), Pure-AOT in-browser `ngrs test` (`*.spec.ts`) runner, starter presets, `.zip` Import/Export, `?embed=1` iframe mode, Cloudflare R2 workspace persistence, and zero-JIT subdomain publishing (`https://p-<id>.ngrs.dev`).
- **`create-ngrs` Scaffolder (`npm create ngrs@latest` / `bun create ngrs`)**:
  - Added zero-dependency `packages/create-ngrs` initializer for scaffolding standalone, zoneless, SSR- and Bun-ready Angular 21+ workspaces in sub-second time.
- **Expanded `ngrs init` / `ng add @ngrs/build` Migrations & Repository Governance**:
  - Added automatic migration of legacy `@angular-devkit/build-angular:karma`, `jest`, `web-test-runner`, and `@angular/build:karma` targets to `@ngrs/build:unit-test`, plus root `LICENSE` (MIT), `CONTRIBUTING.md`, `SECURITY.md`, and GitHub Issue Templates with `/sandbox` reproduction links.

## [0.3.21] - [0.3.30] - 2026-12-06 to 2026-12-11

### Added & Fixed
- **Unified Binary `.d.ts` Skeleton & Incremental Workspace Cache (`NGRSNAP2`)**:
  - Added `.angular/cache/ngrs-cache.bin` persistent binary snapshot compaction (`ngrs cache info|clean|compact`) across monorepo projects.
- **All-in-One Rust Angular Language Server (`@ngrs/language-server`), Formatter (`ngrs fmt`), Linter (`@ngrs/lint`) & Codemods (`ngrs migrate`)**:
  - Achieved 1:1 LSP parity (CodeFixes `NG8001`–`NG8113`, 8 Signal refactorings, symbol-exact cross-file rename, inlay hints, and zero-install VS Code `.vsix` packaging + Zed/Neovim configs).
- **Native Bun Bundler, Dev-Server & Isolated Test Runner (`@ngrs/bun`)**:
  - Added `ngrs init --bun --lint`, non-destructive `bunfig.toml` preload merging, and Vite 8 SCSS `@use` graph invalidation fixes during live `serveApplication` HMR.

## [0.3.20] - 2026-12-05

### Added
- **Multi-Locale i18n Support in `@ngrs/module-federation:build`**:
  - When `localize` + `i18n` are configured, `buildFederation` pre-bundles shared ESM once, translates `$localize` in all `exposed-*.js` chunks per locale, and emits per-locale `browser/<locale>/remoteEntry.json` alongside localized app bundles.
- **Angular CLI Library Builder (`@ngrs/build:ng-packagr`)**:
  - Added `@ngrs/build:ng-packagr` builder (`packages/build/src/builders/ng-packagr/`) to build Angular libraries (`ng-package.json` + secondary entry points) into APF FESM2022 + `.d.ts` + copied `assets` using Rust `NgrsProgram`, and mapped `@angular/build:ng-packagr` / `@angular-devkit/build-angular:ng-packagr` in `ng add @ngrs/build`.
- **PWA Service Worker (`serviceWorker: true | "ngsw-config.json"`) (`@ngrs/build`)**:
  - Added `packages/build/src/service-worker.mjs` to generate `ngsw.json` (SHA-1 `hashTable`, `assetGroups`, `dataGroups`, `navigationUrls`) and copy `ngsw-worker.js` / `safety-worker.js` from `@angular/service-worker`.
- **Angular i18n Multi-Locale Build (`localize: true | ["vi", "en"]`) (`@ngrs/build`)**:
  - Added `packages/build/src/i18n-localize.mjs` supporting JSON, XLIFF 1.2, XLIFF 2.0, and XTB translation files to translate `$localize` tagged templates and emit per-locale `browser/<locale>/` builds with updated `<html lang="...">` and `<base href="/<locale>/">`.
- **SSR & SSG Static Route Prerendering (`prerender`, `ssr.entry`, `outputMode`) (`@ngrs/build`)**:
  - Added `packages/build/src/prerender.mjs` supporting `prerender: true | { routes, routesFile }` and `outputMode: "static" | "server"` to prerender routes into `browser/<route>/index.html`.
- **Angular Web Workers (`webWorkerTsConfig`) (`@ngrs/build`)**:
  - Added `packages/build/src/web-worker.mjs` to detect `new Worker(new URL('./app.worker', import.meta.url))` expressions, compile & bundle TypeScript/JS workers with Rolldown, and emit worker bundles alongside browser chunks.
- **True Cross-Origin Component HMR (`ɵɵreplaceMetadata`) for Micro Frontends (`@ngrs/module-federation`)**:
  - Enabled `hmr: true` + `trackResources: true` on exposed MFE modules in dev mode, added CORS-enabled `/@ng/component?c=<id>&t=<ts>` metadata endpoint, and broadcast `event: mfe-hmr` over `/@ngrs/mf-hmr` SSE so editing `.html`/`.scss` inside a Remote MFE hot-swaps templates/styles directly inside the Shell with zero page reload and zero component state loss.
- **Storybook Vite Adapter (`@ngrs/vite/storybook`)**:
  - Added `withNgrsStorybook(config, options)` and `storybookAngular(options)` in `@ngrs/vite/storybook` to wire `@ngrs/vite` into Storybook's `viteFinal` configuration.
- **Cross-Origin Live Reload & `onRemoteUpdate` for Micro Frontends (`@ngrs/module-federation`)**:
  - Added automatic `exposes` live rebuild and a CORS-enabled SSE endpoint (`/@ngrs/mf-hmr`, advertised via `devHmr` in dev `remoteEntry.json`) in `@ngrs/module-federation:dev-server`.
  - Updated `@ngrs/module-federation/runtime` (`initFederation`) to subscribe to remote `/@ngrs/mf-hmr` SSE streams in dev mode, automatically cache-bust `loadRemoteModule` URLs (`?t=<timestamp>`), dispatch `ngrs:remote-update` on `window`, and either auto-reload the Shell or invoke `options.onRemoteUpdate(event)` for zero-F5 soft re-mounting.
- **Unified Ecosystem Cross-Links**:
  - Added consistent `## Ecosystem` sections linking all 5 npm packages (`@ngrs/build`, `@ngrs/module-federation`, `@ngrs/nx`, `@ngrs/vite`, `@ngrs/compiler`) across every package `README.md`.

## [0.3.19] - 2026-12-05

### Added
- **New Package: `@ngrs/module-federation` — Zero-Webpack Native Federation (ESM + Import Maps) for Angular CLI & Nx**:
  - Implemented 1:1 `remoteEntry.json`-compatible Native Federation (`withNativeFederation`, `shareAll`, `share`, `discoverSecondaryEntryPoints`, `discoverTsconfigSharedMappings`) powered by `@ngrs/compiler` (Rust AOT & async Ivy Linker `linkFileAsync`) and Vite 8 (Rolldown).
  - Added zero-dependency browser runtime (`@ngrs/module-federation/runtime`, ~2.5 KB) with `initFederation`, `loadRemoteModule`, semver singleton negotiation, and `importmap.scopes` isolation for non-singleton packages.
  - Added `@ngrs/module-federation:build` and `@ngrs/module-federation:dev-server` Angular CLI builders (`builders.json`) and Nx executors (`executors.json`), with bounded parallel shared bundling, workspace-wide disk cache (`.angular/cache/ngrs-federation/`), lazy on-demand dev-server shared bundling, and `features: { ignoreUnusedDeps: true }`.
  - Added opt-in Nx workspace TS library sharing directly inside `shared` (supporting exact and wildcard `tsconfig.base.json#paths` like `"@myorg/*": ["libs/*/src/index.ts"]`) with automatic cross-lib externalization and live fingerprint-based dev rebuilds.
  - Added `ngrs-mf init` CLI (`--type host|shell|dynamic-host|remote|mfe`, `--port`, `--project`, `--remotes`), Angular `ng add @ngrs/module-federation` schematic, Nx `nx g @ngrs/module-federation:init` generator, and `@ngrs/nx` `createNodesV2` computation cache inference for `@ngrs/module-federation:build`.

### Fixed
- **Dev-Server Global SCSS Relative Font / Media `url('../assets/font/...')` 404 (`@ngrs/build`)**:
  - Rewrote relative `url(...)` assets inside global `.scss`/`.css` bundles (including files outside `angular.json` `assets`) to `/@ngrs/media/<hash>-<filename>` with dedicated dev-server middleware serving exact bytes and MIME types.
- **Linked Workspace `@ngrs/*` Exclusion in `discoverLocalLinkedPackages` (`@ngrs/vite`)**:
  - Skipped Node-side `@ngrs/*` packages during Vite `optimizeDeps.include` discovery to prevent pre-bundler warnings and `.node` binary load errors in monorepos.

## [0.3.17] - [0.3.18] - 2026-12-04

### Performance
- **63–100× Faster Partial-Ivy Linking on Monolithic FESM Bundles (`ngrs_compiler`, `ngrs_ngtsc`)**:
  - Replaced full-file `String` cloning in `SourceMapRange::from_parse_source_span` and `PartialComponentLinkerVersion1` with shared `Arc<ParseSourceFile>`, cutting 112-component FESM linking from ~12–20s / 8–10 GiB RAM down to ~190ms / 215 MiB.
  - Changed `ConstantPool::get_shared_function_reference` from O(K²) linear scan to O(1) `FxHashMap` bucketing, and diagnostic dedup to O(1) `FxHashSet`.
  - Skipped redundant global CSS re-minification when Sass inputs are already compressed.
- **Enterprise Benchmarks & SEO Package READMEs**:
  - Added SEO-optimized `README.md` guides and keywords across `@ngrs/build`, `@ngrs/vite`, `@ngrs/nx`, and `@ngrs/compiler`.

## [0.3.14] - [0.3.16] - 2026-12-03

### Added & Performance
- Upgraded `tsrs` to `7.1.0-beta.tsrs9`, added `fast` mode (`NGRS_FAST=1`), `typeCheck: true | "async" | false`, opt-in `maxMemory` / `NGRS_MAX_MEMORY` checker recycling, dedicated `linker_worker_pool()`, persistent component/global SCSS & linker `stat-index.json` disk caches, and `NGRS_TIMING=1` phase profiler.
- Added 3 enterprise benchmark suites (`bench-dev-and-build.mjs`, `bench-ngmodule.mjs`, `bench-material-enterprise.mjs`) achieving **13.7×–20.6× faster production builds** and **75×–347× faster Component HMR** vs `@angular/build`.

## [0.3.10] - 2026-12-02

### Fixed
- **CSS Custom Properties (`var(--*)` / `[style.--*]`) Compatibility on Angular `<= 21` (`ngrs_compiler`, `ngrs_ngtsc`, `@ngrs/compiler`, `@ngrs/vite`, `@ngrs/build`)**:
  - Gated Angular 22+ `%NS%` CSS variable namespace placeholder injection (`namespace_css_variables` & `namespace_css_variable`) behind `enable_css_var_namespacing` (default **`false`** on all Angular 17–21 runtimes) across all 4 compiler/linker emission paths:
    1. Component & Partial-Ivy linked library styles (`compile_component_from_metadata` — both `ViewEncapsulation.Emulated` shimmed styles and `None` / `ShadowDom` styles), keyed cleanly in `EMULATED_SHIMMED_CSS_CACHE`.
    2. Template `[style.--*]` custom property bindings (`BindingParser::create_bound_element_property` / `ParseTemplateOptions.enable_css_var_namespacing`).
    3. Directive & component host `[style.--*]` / `@HostBinding('style.--*')` bindings (`parse_host_style_properties`).
    4. Standalone N-API `compileTemplate` style compilation (`napi/src/lib.rs`).
  - Added automatic workspace runtime detection (`detect_css_var_namespacing_support` in `crates/ngrs_ngtsc/src/perform_compile.rs` and `detectWorkspaceCssVarNamespacing` in `@ngrs/vite` & `@ngrs/build`) that enables `%NS%` **only** when the workspace's installed `@angular/platform-browser` is `>= 22` and exports `provideCssVarNamespacing` / `CSS_VAR_NAMESPACE` (or when `enableCssVarNamespacing: true` is explicitly configured in `tsconfig.json` `angularCompilerOptions`, `NgrsProgramOptions`, `LinkerOptions`, or `AngularVitePluginOptions`).
  - Included `COMPILER_CACHE_VERSION` and `enableCssVarNamespacing` in `.angular/cache/ngrs-linker` keys, `@ngrs/vite` Rolldown/esbuild `optimizeDeps` plugin version metadata, and `@ngrs/build:dev-server` Vite `cacheDir` (`.angular/cache/<version>/ngrs-vite/<project>`) so upgrading `@ngrs/*` automatically invalidates any previously cached prebundled or linked `node_modules` libraries.

## [0.3.9] - 2026-12-01

### Added & Improved
- **First-Class `@ngrs/nx` Monorepo Experience (`@ngrs/nx`, `@ngrs/build`)**:
  - Added `ngrs-nx` CLI (`npx ngrs-nx init`, `build`, `serve`, `test`, `package`, `extract-i18n`) for zero-friction Nx setup alongside `npx nx add @ngrs/nx`.
  - Updated `@ngrs/nx` `init` generator to preserve existing `jsdom` / `@types/jsdom`, pin exact `0.x` `@ngrs/nx` versions, add `vite` (`^8.3.8`) to `devDependencies`, invoke `@nx/devkit` `installPackagesTask`, migrate `@analogjs/vitest-angular:test`, and support optional `--migrate-karma` / `--migrate-jest` flags.
  - Added `nx.json` `targetDefaults` merging and recursive `{projectRoot}`, `{projectName}`, `{workspaceRoot}` token interpolation across `resolveTargetOptions`, `normalizeApplicationOptions`, and `toArchitectContext`.
  - Upgraded `@ngrs/nx:package` to discover, topologically sort, and build APF **secondary entry points** (`libs/ui/<subPath>/ng-package.json`), copy `ng-package.json` `assets`, and pass `lib.styleIncludePaths`.
  - Aligned `@ngrs/nx` `package.json` (`vite: "^8.0.0"` peerDependency, optional `happy-dom` & `jsdom` peers) and `unit-test` executor/schema (`jsdom` support, `passWithNoTests`, `configFile`, `testFile`, `reportsDirectory`, `codeCoverage`).

### Fixed
- **Dev-Server Global Styles & `angular.json` `assets` Resolution (`@ngrs/build`, `@ngrs/compiler`, `@ngrs/vite`)**:
  - Served injected global `styles` at `/<bundleName>.css` (`styles.css` by default) in `@ngrs/build:dev-server` instead of Vite `/@fs/<disk-root>/.../src/styles.scss`, matching `@angular/build` 1:1 so relative `@import` and `url(...)` paths resolve against web root (`/assets/...`) rather than bypassing `angular.json` `assets` middleware via `/@fs/`.
  - Wired `assetMap` (`angular.json` `assets` web destination -> source path) and root-mapped asset directories (`public/`) into Rust `bundleGlobalStyle` (`napi/src/styles_pipeline.rs`) with virtual web-directory `url(...)` rebasing so `src/styles.scss` -> `@use 'global.scss'` (`_global.scss`) -> `@import 'assets/style.css'` resolves seamlessly in both `ng serve` and `ng build`.
  - Added live CSS HMR (`css-update` on `/<bundleName>.css`) and `mtimeMs`-validated in-memory caching for global style bundles and all watched Sass/CSS partials in `@ngrs/build:dev-server`.

## [0.3.8] - 2026-12-01

### Fixed
- **Compiler & V8 Test Coverage Parity (`ngrs_ngtsc`, `@ngrs/vite`)**:
  - Wired external template (`templateUrl: './...html'`) `ExternalSourceMapSource` entries into `print_lowered_js_with_comments` (`crates/ngrs_ngtsc/src/core/compiler.rs`) so external template instructions and `*_Template_*_listener` functions map to their `.html` source entry instead of landing on `.ts` `import`, `@Component`, comment, or post-EOF lines.
  - Suppressed `.ts` source-map segments on compiler-generated Angular Ivy definitions (`static ɵfac`, `static ɵcmp`, `static ɵdir`, `static ɵpipe`, `static ɵprov`, `static ɵmod`, `static ɵinj`, `ɵsetClassMetadata`, `ɵsetClassMetadataAsync`, `ɵsetClassDebugInfo`), comment/blank lines, and class closing braces, and shifted stripped-decorator `ClassDeclaration` start ranges past removed Angular decorators so synthesized constructors never map to `@Component({`.
- **100% Native Rust Global Styles Bundler & Critical CSS Inliner (`@ngrs/compiler`, `@ngrs/build`)**:
  - Added `bundleGlobalStyle` (`napi/src/styles_pipeline.rs`) to compile `.scss`/`.sass`/`.css` global style bundles natively in Rust (`grass_compiler`), recursively inline nested plain-CSS `@import` rules across loaded Sass `@use`/`@forward` partial directories (e.g. `style.scss` -> `@use 'global'` -> `_global.scss` -> `@import './tokens.css'`), rebase relative `url(...)` asset paths, wrap `@media` queries, and minify CSS without JS dependencies.
  - Added `inlineCriticalCss` (`napi/src/styles_pipeline.rs`) powered by `ngrs_compiler::ml_parser::HtmlParser` to extract and inline critical CSS (`:root`, matching selectors, `@font-face`, referenced `@keyframes`, `@media` blocks) into production `index.html` with async `media="print" onload="this.media='all'"` + `<noscript>` stylesheet loading and `ngCspNonce` / `ngCspMedia` CSP support — zero `beasties` / `postcss` / `htmlparser2` JS dependencies.
  - Copied static `assets` before emitting compiled `styles` / `scripts` in `@ngrs/build:application` so raw asset files never overwrite compiled `inject: false` style bundles and `@font-face` assets exist in `browserOutDir` prior to critical-CSS inlining.
- **Vite Packaging & Runtime Filter (`@ngrs/build`, `@ngrs/vite`)**:
  - Moved `vite` (`^8.0.0`) from `dependencies` to `peerDependencies` in `@ngrs/build` so Angular workspaces share a single top-level Vite 8 copy across `@ngrs/build`, `@ngrs/vite`, and `vitest`.
  - Updated `ngrs:ivy-linker` `transform.filter` in `@ngrs/vite` to respect `(options.useRolldown ?? isRolldownVite)`.
- **`ng add @ngrs/build` Schematic (`@ngrs/build`)**:
  - Rewrites pre-existing `^0.x.y` / `~0.x.y` `@ngrs/build` ranges (written by Angular CLI's pre-schematic `packageManager.add`) to exact `0.x.y` versions, and ensures `vite` (`^8.3.8`) is declared in `devDependencies`.
- **DOM Test Environment Selection (`@ngrs/build`, `@ngrs/vite`)**:
  - When `environment` is omitted in `unit-test`, prefers the DOM package (`jsdom` vs `happy-dom`) explicitly declared in the project/workspace `package.json` over leftover transitive packages in `node_modules`, and logs `[ngrs] test environment: <env> (<source>)` once at startup.

## [0.3.7] - 2026-11-30

### Fixed
- **Native Rust Compiler (`ngrs_ngtsc`, `@ngrs/compiler`)**:
  - **Fixed random false `NG8002` (`Can't bind to 'maxlength'`, etc.) on cold multi-threaded builds**: Replaced the shared cross-thread `RwLock<FxHashSet<ClassDeclaration>>` cycle set in `ParallelMetadataDtsModuleScopeResolver` (`crates/ngrs_ngtsc/src/scope/dependency.rs`) with per-thread call-stack tracking so concurrent Rayon threads resolving shared transitive `.d.ts` NgModules (such as `ReactiveFormsModule` -> `InternalFormsSharedModule`) never trigger false cycle truncation or cache incomplete export scopes.
  - **Fixed Ivy Linker emitting TypeScript syntax into `.mjs` bundles**: Added `new_type_eraser_transformer` pass in `crates/ngrs_ngtsc/src/linker/es2015_linker.rs` (`erase_types_for_linker_emit`) to erase JSDoc-rehydrated TypeScript annotations (`@return`, `@template`, `@param`, `@typedef`, `@satisfies`, `@implements`) synthesized by `tsrs_parser` on JavaScript files before optimization and printing.
  - **AST-accurate VLQ Source Map v3 emission**: Wired `tsrs_sourcemap::new_generator` into `crates/ngrs_ngtsc/src/core/compiler.rs` and `NgrsProgram` (`napi/src/lib.rs`) so test failure stack traces report exact TypeScript line and column positions after interface/type/decorator erasure.
- **Vite Plugin & Angular CLI Builders (`@ngrs/vite`, `@ngrs/build`)**:
  - Fixed `tsconfig.json` JSONC stripping (`stripJsoncForTsconfig`) so `/*` inside string literals (e.g. `"@assets/*"`, `"**/*"`) is never treated as a block comment.
  - Bundled `@import` rules in plain `.css` global stylesheets via `lightningcss.bundleAsync` and kept `inject: false` style/script bundle filenames unhashed in production builds.
  - Fixed Vitest `TestBed` state across multiple spec files when `isolate: false` (default) by using non-`\0` project-anchored setup module IDs and resetting `TestBed` before each spec file.
  - Added `vitest-base.config.*` discovery when `runnerConfig: true`, `jsdom` environment support, on-demand TypeScript compilation for unimported coverage files, `3rdpartylicenses.txt` extraction, `<link rel="modulepreload">` hints, CSS `url()` media asset copying, and runtime Vite 7 / Vite 8 Rolldown detection.
