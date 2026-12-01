# Changelog

All notable changes across the `ngrs` Rust crates (`ngrs_compiler`, `ngrs_ngtsc`, `ngrs`), N-API addon (`@ngrs/compiler`), Vite plugin (`@ngrs/vite`), Angular CLI builders (`@ngrs/build`), and Nx plugin (`@ngrs/nx`) are documented in this file.

## [Unreleased]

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
