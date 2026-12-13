# `@ngrs/language-server`

[![npm version](https://img.shields.io/npm/v/@ngrs/language-server.svg)](https://www.npmjs.com/package/@ngrs/language-server)
[![license](https://img.shields.io/npm/l/@ngrs/language-server.svg)](https://github.com/truonglv95/ngrs/blob/main/LICENSE)
[![Docs](https://img.shields.io/badge/Docs-ngrs.dev-ff7a18)](https://ngrs.dev/packages/language-server)
[![Live Sandbox](https://img.shields.io/badge/WASM%20Sandbox-ngrs.dev%2Fsandbox-22c55e)](https://ngrs.dev/sandbox)

**100% Rust Angular Language Server (`ngrs-lsp`)** with **1:1 feature parity** with `@angular/language-service` — distributed via prebuilt N-API native binaries ([`@ngrs/compiler`](https://www.npmjs.com/package/@ngrs/compiler)) with zero Rust toolchain installation required.

- **Real-Time Incremental TCB Diagnostics**: Full TypeScript + Angular strict template diagnostics (`NG8001`–`NG8119`) and `@deprecated` tags across `.html`, inline `template: \`...\``, and `host` bindings.
- **Completions & Auto-Import**: Chained expressions (`user().profile?.city.`), signal invocations, `[input]` / `(output)` / `[(twoWay)]`, `@if` / `@for` / `@switch` / `@defer` / `@let`, and automatic Standalone `imports: [...]` + ES `import` insertion.
- **Navigation & Symbol-Exact Rename**: Hover types + JSDoc, Go to Definition, Go to Type Definition, Find References, Overloaded Signature Help, and cross-file AST rename (selectors, `@Input('alias')`, `@Pipe`, `#ref`, `@let`).
- **CodeFixes & Signal Refactorings**: All 5 Angular CodeFixes (`NG8001`/`8002`/`8004`, `NG8101`, `TS2339`/`2551`, `NG8008`, `NG8113`), `NG8109` signal invocation fix, and one-click `@Input` / `@ViewChild` / `@ContentChild` → Signal (`input()`, `viewChild()`, `contentChild()`) refactorings.
- **Editor UX**: Type-driven Inlay Hints, Semantic Tokens, Folding Ranges, Linked Tag Editing, `"Used as templateUrl in ..."` CodeLens, and `angular/getTcb` Typecheck Block viewer.

---

## Installation & CLI

```bash
npm install -D @ngrs/language-server
npx ngrs-lsp --stdio
```

---

## Editor Configuration

### VS Code / Cursor
Install the `ngrs-angular-vscode` `.vsix` from [GitHub Releases](https://github.com/truonglv95/ngrs/releases) — it automatically detects `node_modules/@ngrs/language-server` (including monorepo parent roots).

### Neovim (`nvim-lspconfig`)
```lua
vim.lsp.config('ngrs', {
  cmd = { 'npx', 'ngrs-lsp', '--stdio' },
  filetypes = { 'html', 'typescript' },
  root_markers = { 'angular.json', 'nx.json', 'tsconfig.json' },
})
vim.lsp.enable('ngrs')
```

### Zed (`settings.json`)
```json
{
  "lsp": {
    "ngrs": {
      "binary": { "path": "npx", "arguments": ["ngrs-lsp", "--stdio"] }
    }
  }
}
```

---

## Ecosystem

- [`@ngrs/build`](https://www.npmjs.com/package/@ngrs/build) — Drop-in `@angular/build` replacement (`ng add @ngrs/build`)
- [`@ngrs/lint`](https://www.npmjs.com/package/@ngrs/lint) — Native Rust Angular template & TypeScript linter
- [`@ngrs/bun`](https://www.npmjs.com/package/@ngrs/bun) — Native Bun bundler, parallel test runner & SSR adapter
- [`@ngrs/vite`](https://www.npmjs.com/package/@ngrs/vite) — Vite 8 (Rolldown) & Vitest plugins
- [`@ngrs/nx`](https://www.npmjs.com/package/@ngrs/nx) — First-class Nx monorepo plugin, executors & generators

Full documentation & benchmarks: [github.com/truonglv95/ngrs](https://github.com/truonglv95/ngrs)
