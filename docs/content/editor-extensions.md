---
title: Editor Extensions (LSP)
section: Integrations
order: 7
description: 100% Rust Angular Language Server (ngrs lsp) for VS Code, Cursor, Zed, and Neovim with live TCB diagnostics, completions, and signal refactorings.
---

# Editor Extensions & `ngrs lsp`

`ngrs` ships a **100% Rust Angular Language Server (`ngrs lsp`)** speaking LSP 3.17 over `stdio`, powered in-process by `ngrs_ngtsc` (`TemplateTypeChecker` + `SymbolBuilder` + `CompletionEngine` + `tsrs_checker`) with **1:1 feature parity** against `@angular/language-service` at a fraction of the memory footprint.

## Capabilities

- **Live Incremental TCB Diagnostics**: Real-time Angular template (`NG8001`–`NG8119`), TypeScript semantic, and `@deprecated` diagnostics across external `.html` templates, inline `template: \`...\``, and `host` bindings.
- **Deep Template Completions & Auto-Import**: Chained expressions (`order().customer?.address.`), `[input]` / `(output)` / `[(twoWay)]` bindings, `@if` / `@for` / `@switch` / `@defer` / `@let` blocks, and automatic standalone `imports: [...]` + ES `import` insertion.
- **Cross-File Go to Definition & Symbol-Exact Rename**: Jump seamlessly from `<app-card [title]="heading()">` in `.html` to the exact TypeScript class, `input()` signal, or method, and rename selectors, inputs, pipes, or methods safely across `.ts` and `.html`.
- **CodeFixes & Signal Refactorings**:
  - Auto-import missing standalone components, directives, and pipes (`NG8001` / `NG8002` / `NG8004`)
  - Fix banana-in-box typos `([value])` -> `[(value)]` (`NG8101`) and uninvoked signals (`NG8109`)
  - Remove unused standalone `imports` (`NG8113` single & `source.fixAll`)
  - Rewrite `@Input()`, `@ViewChild()`, `@ContentChild()` decorators into `input()`, `viewChild()`, `contentChild()` signals across both `.ts` and `.html`

## VS Code & Cursor

1. Install `@ngrs/language-server` (or `@ngrs/build`) in your workspace:

```bash
npm install -D @ngrs/language-server
```

2. Install the `ngrs-angular-vscode.vsix` extension from [GitHub Releases](https://github.com/truonglv95/ngrs/releases) (or build from `editors/vscode` in the repository). The extension automatically resolves `node_modules/@ngrs/language-server`, `node_modules/@ngrs/build`, or `ngrs` on `PATH` — no local Rust toolchain required.

## Neovim (`nvim-lspconfig` / Neovim 0.11+)

Add the `ngrs` server configuration to your `init.lua`:

```lua
vim.lsp.config('ngrs', {
  cmd = { 'npx', 'ngrs', 'lsp' },
  filetypes = { 'html', 'htmlangular', 'typescript' },
  root_markers = { 'angular.json', 'nx.json', 'tsconfig.json' },
})
vim.lsp.enable('ngrs')
```

## Zed (`settings.json`)

Configure Zed's `lsp` entry (or install the Zed extension under `editors/zed`):

```json
{
  "lsp": {
    "ngrs": {
      "binary": {
        "path": "npx",
        "arguments": ["ngrs", "lsp"]
      }
    }
  }
}
```
