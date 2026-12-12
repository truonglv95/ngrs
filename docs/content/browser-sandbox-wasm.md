---
title: Browser Sandbox & WASM
section: Integrations
order: 8
description: Run the full Rust Angular AOT compiler, Partial-Ivy linker, real npm tarballs, and virtual localhost server 100% inside the browser via WebAssembly.
---

# Browser Sandbox & `ngrs_wasm`

The live **[ngrs Sandbox](/sandbox)** compiles, links, serves, and hot-reloads multi-route Angular 21+ applications (including full `@angular/material` & `@angular/cdk` packages) **100% client-side in your browser** — with zero backend build containers.

## How It Works

The browser sandbox combines four WebAssembly and Web Platform layers:

| Layer | Role |
| :--- | :--- |
| **`ngrs_wasm` (`wasm32-unknown-unknown`)** | Compiles TypeScript + HTML templates + SCSS (`grass_compiler`) to pure Angular Ivy AOT ESM, links Partial-Ivy `node_modules` FESM2022 bundles, unpacks `.tgz` npm tarballs, and powers `.html` -> `.ts` template Go-to-Definition & completions |
| **Dockrs Rust/WASM Micro-Kernel** | Runs an isolated POSIX-like VFS, virtual shell, and HTTP server worker inside the browser |
| **Service Worker Virtual Localhost (`dockrs-sw.js`)** | Bridges `/__dockrs_preview__/3000/*` requests from the preview `<iframe>` directly to the in-browser container server with sub-50ms Component HMR |
| **Cloudflare R2 + Isolated Preview Subdomains** | Persists workspace snapshots (`Save R2`) and publishes standalone zero-JIT apps to isolated origin subdomains (`https://p-<id>.ngrs.dev`) |

## Key Sandbox Features

- **Real npm Tarball Hydration (`npm i` / `ng add`)**: Run `npm i @angular/material` or `ng add @angular/material` in the integrated terminal. The sandbox resolves recursive dependency trees from `registry.npmjs.org`, unpacks `.tgz` tarballs in Rust WASM, caches packages in IndexedDB, links Partial-Ivy declarations (`ɵɵngDeclare*`), and feeds authentic `.d.ts` typings into Monaco.
- **Save-Driven Component HMR (`Cmd/Ctrl + S`)**: Editing files marks tabs with an unsaved indicator; pressing `Cmd/Ctrl + S` compiles in ~15–40ms and patches live component metadata via `ɵɵreplaceMetadata` without losing signal state.
- **Angular HTML -> TypeScript Navigation & Live Template Diagnostics**: `Cmd/Ctrl + Click` (or `F12`) on component tags (`<app-card>`), bindings (`[data]="items()"`), or methods in `.html` jumps straight to the `.ts` declaration, while compiler diagnostics render inline red squiggles on `.html` and `.ts` models.
- **Starter Presets & Zero-Dep ZIP Export**: Switch between starter templates (*Minimal Signals*, *Router + Guard*, *Angular Material Dashboard*, or the *40-File Enterprise Benchmark*), reset local drafts, or download the entire workspace as a standard Angular CLI `.zip` project.

## Embedding `ngrs_wasm` Programmatically

You can embed the `ngrs_wasm` compiler directly in custom interactive tutorials, internal design-system playgrounds, or browser IDEs:

```ts
import initNgrsWasm, {
  compile_workspace,
  link_angular_js,
  resolve_angular_template_target,
} from '/wasm/ngrs_wasm.js';

await initNgrsWasm('/wasm/ngrs_wasm_bg.wasm');

const rawJson = compile_workspace(
  JSON.stringify({
    hmr: true,
    files: {
      '/src/main.ts': `import { bootstrapApplication } from '@angular/platform-browser'; ...`,
      '/src/app/app.component.ts': `...`,
      '/src/app/app.component.html': `<h1>Hello {{ title() }}</h1>`,
    },
  }),
);

const result = JSON.parse(rawJson);
// result.emittedFiles -> AOT Ivy ESM modules
// result.diagnostics  -> Structured TS + Angular template diagnostics
```
