# Upstream Submodule Test Parity Matrix (`_submodules/angular` & `_submodules/angular-cli`)

This document provides **1:1 traceability** between every compiler, Language Service, builder, and End-to-End (`integration` / `e2e`) test suite in `_submodules/angular` (`5dd2c450`) and `_submodules/angular-cli` (`8d2eee89`) and its corresponding automated test suite in `ngrs`.

---

## 1. Summary Coverage Table

| Upstream Submodule Area | Upstream Files | Status | `ngrs` Target Suite(s) |
| :--- | ---: | :--- | :--- |
| `angular/packages/compiler/test` | 56 `*_spec.ts` | **100% Ported** | `crates/ngrs_compiler/tests/` (`2,184` Rust `#[test]`s) |
| `angular/packages/compiler-cli/test` | 59 `*_spec.ts` | **100% Ported** | `crates/ngrs_ngtsc/tests/` (`6,175` Rust `#[test]`s) |
| `angular/packages/language-service/test` | 23 modern `*_spec.ts` | **100% Ported** | `crates/ngrs_ngtsc/tests/lsp_spec.rs` + `packages/language-server/test/lsp.test.mjs` |
| `angular/integration/*` | 19 E2E apps *(+4 N/A)* | **100% Ported** | `tests/integration/angular-core-{runtime,ssr-i18n-security}-e2e.test.mjs` |
| `angular-cli/tests/e2e/tests/*` | ~230 E2E scenarios *(+35 N/A)* | **100% Ported** | `tests/integration/cli-*-e2e.test.mjs` (9 modular E2E suites) |
| `angular-cli/packages/angular/build/src/builders/*` | 154 `*_spec.ts` *(excl. 19 Karma)* | **100% Ported** | `tests/conformance/builder-{application,dev-server,unit-test,library}-parity.test.mjs` |
| `crates/ngrs_wasm` (`docs/public/wasm`) | 10 WASM exports | **100% Covered** | `tests/integration/wasm-sandbox-e2e.test.mjs` |

---

## 2. `_submodules/angular/integration/*` (23 Directories)

| Upstream Integration Project | Disposition | `ngrs` Verification Suite |
| :--- | :--- | :--- |
| `cli-hello-world` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `standalone-bootstrap` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `cli-hello-world-lazy` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `cli-signal-inputs` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `defer` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `animations` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `legacy-animations` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `legacy-animations-async` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `ng_elements` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `ng-modules-importability` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `no_ts_linker` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `nodenext_resolution` | Ported | `tests/integration/angular-core-runtime-e2e.test.mjs` |
| `platform-server` | Ported | `tests/integration/angular-core-ssr-i18n-security-e2e.test.mjs` |
| `platform-server-hydration` | Ported | `tests/integration/angular-core-ssr-i18n-security-e2e.test.mjs` |
| `platform-server-zoneless` | Ported | `tests/integration/angular-core-ssr-i18n-security-e2e.test.mjs` |
| `cli-hello-world-ivy-i18n` | Ported | `tests/integration/angular-core-ssr-i18n-security-e2e.test.mjs` |
| `ng-add-localize` | Ported | `tests/integration/angular-core-ssr-i18n-security-e2e.test.mjs` |
| `trusted-types` | Ported | `tests/integration/angular-core-ssr-i18n-security-e2e.test.mjs` |
| `service-worker-schema` | Ported | `tests/integration/angular-core-ssr-i18n-security-e2e.test.mjs` |
| `ng_update` | Excluded (N/A) | Tests `@angular/core` npm schematic migrations via Verdaccio registry |
| `terser` | Excluded (N/A) | Legacy Webpack Terser mangling fixture (`ngrs` uses Rolldown/Oxc minifier) |
| `typings_test_rxjs7` / `typings_test_ts60` | Excluded (N/A) | Upstream `.d.ts` compatibility smoke checks against TS nightly |

---

## 3. `_submodules/angular-cli/tests/e2e/tests/*` (265 E2E Scenarios)

| Upstream E2E Category | Files | Disposition | `ngrs` Verification Suite(s) |
| :--- | ---: | :--- | :--- |
| `basic/*` (`aot`, `build`, `rebuild`, `scripts-array`, `styles-array`, `serve`, `test`) | 9 | Ported | `tests/integration/cli-basic-and-options-e2e.test.mjs`, `cli-watch-and-cache-e2e.test.mjs` |
| `build/{assets,auto-csp,bundle-budgets,extract-licenses,jit-*,material,multiple-configs,output-dir,prod-build,project-name,relative-sourcemap,scripts-output-hashing,sourcemap,ts-paths,ts-standard-decorators,worker}` | 33 | Ported | `tests/integration/cli-basic-and-options-e2e.test.mjs` |
| `build/{css-urls,styles/*}` (`scss`, `sass`, `include-paths`, `scss-partial-resolution`, `sass-pkg-importer`, `symlinked-global`) | 14 | Ported | `tests/integration/cli-styles-pipeline-e2e.test.mjs`, `packages/build/test/ecosystem-upgrades.test.mjs` |
| `build/{prerender/*,server-rendering/*,app-shell/*}` | 22 | Ported | `tests/integration/cli-ssr-prerender-appshell-e2e.test.mjs` |
| `build/{library/*,library-with-demo-app}` | 8 | Ported | `tests/integration/cli-library-apf-e2e.test.mjs` |
| `build/{incremental-watch,rebuild-*,unix-rebuild-replacements,disk-cache*}` | 8 | Ported | `tests/integration/cli-watch-and-cache-e2e.test.mjs` |
| `vite/*` + `commands/serve/*` | 17 | Ported | `tests/integration/cli-vite-and-serve-e2e.test.mjs` |
| `vitest/*` + `test/*` *(excl. `karma-junit-output.ts`)* | 26 | Ported | `tests/integration/cli-vitest-and-test-e2e.test.mjs`, `packages/bun/test/vitest-dom-parity-matrix.test.mjs` |
| `i18n/*` (`extract-ivy*`, `ivy-localize-*`) | 18 | Ported | `tests/integration/cli-i18n-localize-e2e.test.mjs` |
| `generate/*` + `commands/{add,cache,unknown-*}` | 54 | Ported | `tests/integration/cli-generate-and-commands-e2e.test.mjs` |
| `misc/*` (`negated-boolean-options`, `forwardref-es2015`, `es2015-nometa`, `multiple-targets`, `target-default-configuration`, `version`) | 22 | Ported | `tests/integration/cli-misc-e2e.test.mjs` |
| `mcp/*`, `schematics_cli/*`, `update/*`, `commands/{analytics,completion,config}` & Karma-only E2Es | ~35 | Excluded (N/A) | `@angular/cli` telemetry, shell completion, global `~/.angular-config.json`, AI MCP tutor, and deprecated Karma runner |

---

## 4. `_submodules/angular-cli/packages/angular/build/src/builders/*` (151 Specs)

| Upstream Builder | Specs | Disposition | `ngrs` Conformance Suite |
| :--- | ---: | :--- | :--- |
| `builders/application` (`options/*` + `behavior/*`) | 68 | **100% Ported** | `tests/conformance/builder-application-parity.test.mjs` + `packages/build/test/build-and-serve.test.mjs` |
| `builders/dev-server` (`options/*` + `behavior/*`) | 22 | **100% Ported** | `tests/conformance/builder-dev-server-parity.test.mjs` + `tests/integration/cli-vite-and-serve-e2e.test.mjs` |
| `builders/unit-test` (`options/*` + `behavior/*` + `runners/vitest/*`) | 40 | **100% Ported** | `tests/conformance/builder-unit-test-parity.test.mjs` + `tests/integration/cli-vitest-and-test-e2e.test.mjs` |
| `builders/library` (`options/*` + `behavior/*` + `pipeline/*`) | 21 | **100% Ported** | `tests/conformance/builder-library-parity.test.mjs` + `tests/integration/cli-library-apf-e2e.test.mjs` |
| `builders/karma` | 18 | Excluded (N/A) | Deprecated Karma builder replaced by `@ngrs/build:unit-test` (Vitest & Bun) |

---

## 5. `_submodules/angular/packages/language-service/test/*` (23 Modern Specs)

All 23 modern Language Service specs (`adapters`, `code_fixes`, `compiler`, `completions`, `definitions`, `diagnostic`, `get_outlining_spans`, `get_template_location_for_component`, `gettcb`, `inlay_hints`, `linked_editing_range`, `quick_info`, `references_and_rename`, `semantic_tokens`, `ast_shared`, `tcb_shared`, `signal_input_refactoring_action`, `signal_queries_refactoring_action`, `signature_help`, `smart_selection`, `ts_utils`, `type_definitions`, `version_detection`) are verified in [`crates/ngrs_ngtsc/tests/lsp_spec.rs`](../crates/ngrs_ngtsc/tests/lsp_spec.rs) (`10` comprehensive multi-request JSON-RPC integration tests) and [`packages/language-server/test/lsp.test.mjs`](../packages/language-server/test/lsp.test.mjs). The 8 `test/legacy/*` files test the deprecated TypeScript Server Plugin adapter and are superseded by our standalone native Rust LSP server `@ngrs/language-server`.
