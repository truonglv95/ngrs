---
title: Browser Sandbox & WASM
section: Integrations
order: 10
description: Complete architecture and ngrs_wasm WebAssembly SDK reference for compiling, linking, testing, and serving Angular 21+ apps 100% inside the browser.
---

# Browser Sandbox & `ngrs_wasm` SDK

The live **[ngrs Sandbox](/sandbox)** compiles, links, formats, unit-tests, serves, and hot-reloads multi-route Angular 21+ applications (including real `@angular/material` & `@angular/cdk` packages) **100% client-side in your browser** — with zero backend build servers.

## Four-Layer Browser Architecture

| Layer | Role |
| :--- | :--- |
| **`ngrs_wasm` (`wasm32-unknown-unknown`)** | Compiles TypeScript + HTML templates + SCSS (`grass_compiler`) to pure Angular Ivy AOT ESM, links Partial-Ivy `node_modules` FESM2022 bundles, formats `.html` control-flow templates, unpacks `.tgz` npm tarballs (`flate2 + tar`), and resolves `.html` -> `.ts` template targets & completions. |
| **Dockrs Rust/WASM Micro-Kernel** | Provides an isolated in-browser POSIX VFS, virtual shell, and `node:http` container server over `SharedArrayBuffer`. |
| **Service Worker Virtual Localhost (`dockrs-sw.js`)** | Bridges `/__dockrs_preview__/3000/*` HTTP requests from the preview `<iframe>` directly to the container server with sub-50ms Component HMR. |
| **Cloudflare R2 + Isolated Subdomains** | Persists shareable workspace snapshots (`Save R2` -> `/sandbox?id=<id>`) and deploys standalone zero-JIT apps to isolated subdomains (`https://ngrs-preview.anhtruonglavm2.workers.dev/p/<id>`). |

## Interactive IDE Features on `/sandbox`

- **Real npm Tarball Hydration (`npm i`, `npm uninstall`, `ng add`)**: Fetches recursive dependency trees from `registry.npmjs.org`, unpacks `.tgz` tarballs in Rust WASM, caches packages in IndexedDB, links Partial-Ivy declarations, and maps `package.json` `exports` / `types` into Monaco.
- **In-Browser Pure-AOT Unit Test Runner (`ngrs test` / `npm test`)**: Compiles `*.spec.ts` files with `ngrs_wasm` and executes `TestBed` (`@angular/core/testing`) + `describe` / `it` / `expect` inside an isolated browser sandbox in ~50–100 ms.
- **`TERMINAL`, `PROBLEMS` & Runtime `CONSOLE` Panels**: Live compiler & template diagnostics render red squiggles on `.html` / `.ts` / `.scss` models and populate the click-to-jump `PROBLEMS` tab, while runtime `console.*` logs and uncaught exceptions from the preview stream into the `CONSOLE` tab.
- **VS Code Shortcuts, ZIP Import/Export & Iframe Embed Mode**:
  - `Cmd/Ctrl + S` — Save to VFS & apply `ɵɵreplaceMetadata` Component HMR
  - `Cmd/Ctrl + P` — Quick Open workspace file switcher
  - `Shift + Alt + F` — Format `.html` templates via Rust `ngrs_ngtsc::fmt`
  - `Cmd/Ctrl + Click` / `F12` — Cross-file Go to Definition (`.html` -> `.ts` & `node_modules/**/*.d.ts`)
  - `?embed=1` — Compact chrome-free iframe embed mode (`<iframe src="https://ngrs.dev/sandbox?id=vohkecby&embed=1" ...>`)

---

## `ngrs_wasm` Exported Functions Reference

You can embed `ngrs_wasm` directly into custom tutorials, internal design-system playgrounds, or browser IDEs:

```ts
import initNgrsWasm, {
  compile_workspace,
  compile_playground,
  link_angular_js,
  format_angular_html,
  unpack_npm_tgz,
  resolve_angular_template_target,
  get_angular_template_completions,
  resolve_global_styles,
  get_builtin_angular_dts,
} from '/wasm/ngrs_wasm.js';

await initNgrsWasm('/wasm/ngrs_wasm_bg.wasm');
```

| WASM Function | Parameters | Return JSON / String |
| :--- | :--- | :--- |
| `compile_workspace(inputJson)` | `JSON.stringify({ hmr?: boolean, files: Record<string, string> })` | `{ emittedFiles: Record<string, string>, hmrUpdates: Record<string, string>, styles: Record<string, string>, diagnostics: WorkspaceDiagnostic[] }` |
| `compile_playground(inputJson)` | `JSON.stringify({ ts: string, html?: string, scss?: string })` | `{ js: string, css: string, diagnostics: Array<{ code, category, message }> }` |
| `link_angular_js(fileName, code)` | `fileName: string`, `code: string` (Partial-Ivy ESM) | `{ linked: boolean, code: string, diagnostics: string[] }` |
| `format_angular_html(source)` | Raw Angular `.html` template string | Formatted HTML string with normalized `@if` / `@for` / `@switch` indentation |
| `unpack_npm_tgz(pkgName, bytes)` | `pkgName: string`, `tgzBytes: Uint8Array` | `{ files: Record<string, string>, linkedCount: number, fileCount: number }` |
| `resolve_angular_template_target(filesJson, htmlPath, line, col)` | Workspace `filesJson`, `.html` path, 1-based cursor `line` & `col` | `{ path: string, line: number, col: number, lineText: string }` or `null` |
| `get_angular_template_completions(filesJson, htmlPath)` | Workspace `filesJson`, `.html` path | `{ members: Array<{ name, line, col, isMethod, detail }>, selectors: Array<{ selector, path, className }> }` |
| `resolve_global_styles(filesJson, nmJson, compiledJson)` | Workspace files, `/node_modules` CSS files, compiled SCSS map | Concatenated global CSS string honoring `angular.json` `styles` order |
| `get_builtin_angular_dts()` | *(none)* | JSON map of built-in `@angular/{core,common,router,forms,platform-browser}` `.d.ts` stubs |
